mod actions;
mod config;
mod device;
mod ipc;
mod state;

use actions::ActionExecutor;
use config::{
    default_socket_path, load_or_create_config, load_saved_tool_index, resolve_config_path,
    save_active_tool, save_config_atomic, Config,
};
use device::{find_companion_watch_devices, find_dial_device};
use evdev::{InputEventKind, Key, RelativeAxisType};
use ipc::{build_ui_state, notify_daemon_reload, IncomingUiMessage, IpcServer};
use state::{ModeState, StateEffect, WheelStateMachine};
use std::env;
use std::fs;
use std::io::{self, Read};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

static RUNNING: AtomicBool = AtomicBool::new(true);

extern "C" fn handle_signal(_sig: libc::c_int) {
    RUNNING.store(false, Ordering::SeqCst);
}

fn main() {
    let mut config_arg: Option<PathBuf> = None;
    let mut dump_config_json = false;
    let mut write_config_json = false;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--config" || arg == "-c" {
            if let Some(p) = args.next() {
                config_arg = Some(PathBuf::from(p));
            }
        } else if arg == "--dump-config-json" {
            dump_config_json = true;
        } else if arg == "--write-config-json" {
            write_config_json = true;
        } else if arg == "--help" || arg == "-h" {
            println!("linux-wheel-daemon");
            println!("Usage: linux-wheel-daemon [OPTIONS]");
            println!("  -c, --config <PATH>      Path to config.toml");
            println!("      --dump-config-json   Print parsed config as JSON and exit");
            println!("      --write-config-json  Read config JSON from stdin, save TOML, and notify daemon");
            return;
        }
    }

    let config_path = resolve_config_path(config_arg.as_deref());

    if dump_config_json {
        let cfg = load_or_create_config(Some(&config_path));
        match serde_json::to_string_pretty(&cfg) {
            Ok(json) => println!("{json}"),
            Err(err) => {
                eprintln!("[error] Failed to serialize config: {err}");
                std::process::exit(1);
            }
        }
        return;
    }

    if write_config_json {
        let mut raw = String::new();
        if let Err(err) = io::stdin().read_to_string(&mut raw) {
            eprintln!("[error] Failed to read JSON from stdin: {err}");
            std::process::exit(1);
        }
        let mut cfg: Config = match serde_json::from_str(&raw) {
            Ok(c) => c,
            Err(err) => {
                eprintln!("[error] Invalid config JSON: {err}");
                std::process::exit(1);
            }
        };
        cfg.normalize();
        if let Err(err) = save_config_atomic(&config_path, &cfg) {
            eprintln!("[error] Failed to save {}: {err}", config_path.display());
            std::process::exit(1);
        }
        notify_daemon_reload(&default_socket_path());
        return;
    }

    unsafe {
        libc::signal(libc::SIGINT, handle_signal as *const () as usize);
        libc::signal(libc::SIGTERM, handle_signal as *const () as usize);
    }

    let cfg = load_or_create_config(Some(&config_path));
    let mut last_cfg_mtime = file_mtime(&config_path);
    let mut last_cfg_check = Instant::now();
    let initial_idx = if cfg.behavior.persist_active_tool {
        load_saved_tool_index(&cfg.tools)
    } else {
        0
    };

    let mut executor = match ActionExecutor::new() {
        Ok(ex) => ex,
        Err(err) => {
            eprintln!("[fatal] Failed to create /dev/uinput virtual devices: {err}");
            eprintln!("Make sure your user has write access to /dev/uinput (group 'input').");
            std::process::exit(1);
        }
    };

    let mut sm = WheelStateMachine::new(cfg, initial_idx);
    let socket_path = default_socket_path();
    let ipc_server = match IpcServer::start(socket_path.clone(), &build_ui_state(&sm)) {
        Ok(srv) => {
            eprintln!("[ipc] Listening on {}", socket_path.display());
            srv
        }
        Err(err) => {
            eprintln!(
                "[fatal] Failed to bind IPC socket {}: {err}",
                socket_path.display()
            );
            std::process::exit(1);
        }
    };

    eprintln!(
        "[daemon] Ready. Active tool: {} ({} tools loaded)",
        sm.config.tools[sm.active_index].label,
        sm.config.tools.len()
    );

    let mut waiting_logged = false;

    while RUNNING.load(Ordering::SeqCst) {
        drain_incoming_ui(&ipc_server, &mut sm, &config_path, &mut last_cfg_mtime);

        let Some(mut found) = find_dial_device(&sm.config.device) else {
            if !waiting_logged {
                eprintln!("[device] Waiting for dial device (260d:0042 / System Multi Axis)...");
                waiting_logged = true;
            }
            thread::sleep(Duration::from_millis(
                sm.config.device.reconnect_interval_ms.max(200),
            ));
            continue;
        };

        waiting_logged = false;
        eprintln!(
            "[device] Connected: {} ({})",
            found.device.name().unwrap_or("unknown"),
            found.path.display()
        );

        if sm.config.device.grab_device {
            if let Err(err) = found.device.grab() {
                eprintln!("[device] Warning: could not grab device exclusively: {err}");
            }
        }

        let id = found.device.input_id();
        let mut companions = find_companion_watch_devices(&found.path, id.vendor(), id.product());
        if !companions.is_empty() {
            eprintln!(
                "[device] Watching {} sibling interface(s) passively for Fn-release / Esc",
                companions.len()
            );
        }

        let fd = found.device.as_raw_fd();

        while RUNNING.load(Ordering::SeqCst) {
            drain_incoming_ui(&ipc_server, &mut sm, &config_path, &mut last_cfg_mtime);
            maybe_reload_config(
                &config_path,
                &mut last_cfg_mtime,
                &mut last_cfg_check,
                &mut sm,
                &ipc_server,
            );

            let timeout_ms: libc::c_int = if executor.is_pinch_active() {
                8
            } else if sm.needs_fast_tick() {
                10
            } else {
                150
            };

            let mut pfds = Vec::with_capacity(1 + companions.len());
            pfds.push(libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            });
            for comp in &companions {
                pfds.push(libc::pollfd {
                    fd: comp.device.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                });
            }

            let ret =
                unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, timeout_ms) };
            let now = Instant::now();

            if ret < 0 {
                let err = std::io::Error::last_os_error();
                if err.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                eprintln!("[device] poll error: {err}; reconnecting...");
                break;
            }

            if ret > 0 {
                let dial_revents = pfds[0].revents;
                if (dial_revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0 {
                    eprintln!("[device] Device disconnected; waiting to reconnect...");
                    break;
                }

                let mut all_effects = Vec::new();
                if (dial_revents & libc::POLLIN) != 0 {
                    match found.device.fetch_events() {
                        Ok(events) => {
                            for ev in events {
                                match ev.kind() {
                                    InputEventKind::Key(Key::BTN_0) => {
                                        if ev.value() == 1 {
                                            executor.end_pinch();
                                            all_effects.extend(sm.on_button_down(now));
                                        } else if ev.value() == 0 {
                                            all_effects.extend(sm.on_button_up(now));
                                        }
                                    }
                                    InputEventKind::RelAxis(RelativeAxisType::REL_DIAL) => {
                                        all_effects.extend(sm.on_dial(ev.value(), now));
                                    }
                                    _ => {}
                                }
                            }
                        }
                        Err(err) => {
                            eprintln!("[device] Read error ({err}); reconnecting...");
                            break;
                        }
                    }
                }

                // Passively drain sibling keyboard/media devices to catch early Fn-release or Esc
                let mut dead_companions = Vec::new();
                for (idx, comp) in companions.iter_mut().enumerate() {
                    let rev = pfds[idx + 1].revents;
                    if (rev & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0 {
                        dead_companions.push(idx);
                        continue;
                    }
                    if (rev & libc::POLLIN) != 0 {
                        match comp.device.fetch_events() {
                            Ok(events) => {
                                for ev in events {
                                    if ev.value() != 1 {
                                        continue;
                                    }
                                    if let InputEventKind::Key(key) = ev.kind() {
                                        match key {
                                            Key::KEY_VOLUMEUP
                                            | Key::KEY_VOLUMEDOWN
                                            | Key::KEY_MUTE => {
                                                all_effects.extend(sm.on_fn_released());
                                            }
                                            Key::KEY_ESC => {
                                                all_effects.extend(sm.on_cancel());
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                            }
                            Err(err) if err.kind() == io::ErrorKind::WouldBlock => {}
                            Err(_) => {
                                dead_companions.push(idx);
                            }
                        }
                    }
                }
                for idx in dead_companions.into_iter().rev() {
                    companions.remove(idx);
                }

                apply_effects(all_effects, &sm, &mut executor, &ipc_server);
            }

            let tick_effects = sm.tick(now);
            apply_effects(tick_effects, &sm, &mut executor, &ipc_server);
            executor.tick(now);
        }

        executor.end_pinch();

        if sm.config.device.grab_device {
            let _ = found.device.ungrab();
        }
    }

    eprintln!("[daemon] Shutting down cleanly.");
}

fn drain_incoming_ui(
    ipc_server: &IpcServer,
    sm: &mut WheelStateMachine,
    config_path: &Path,
    last_mtime: &mut Option<SystemTime>,
) {
    let mut changed = false;
    let mut want_reload = false;
    while let Ok(msg) = ipc_server.incoming_rx.try_recv() {
        match msg {
            IncomingUiMessage::ActiveApp { wm_class, title } => {
                if sm.set_active_app(wm_class, title) {
                    changed = true;
                }
            }
            IncomingUiMessage::Reload => {
                want_reload = true;
            }
        }
    }
    if want_reload {
        *last_mtime = file_mtime(config_path);
        eprintln!("[config] Instant reload requested via IPC");
        let new_cfg = load_or_create_config(Some(config_path));
        sm.reload_config(new_cfg);
        changed = true;
    }
    if changed {
        ipc_server.broadcast(&build_ui_state(sm));
    }
}

fn apply_effects(
    effects: Vec<StateEffect>,
    sm: &WheelStateMachine,
    executor: &mut ActionExecutor,
    ipc_server: &IpcServer,
) {
    let tools = sm.effective_tools();
    let mut need_broadcast = false;

    for eff in effects {
        match eff {
            StateEffect::BroadcastUi => {
                need_broadcast = true;
            }
            StateEffect::RunToolRotate {
                tool_index,
                clockwise,
            } => {
                if let Some(tool) = tools.get(tool_index) {
                    executor.perform_rotate(tool, clockwise);
                }
            }
            StateEffect::RunToolClick { tool_index } => {
                if let Some(tool) = tools.get(tool_index) {
                    executor.perform_click(tool);
                }
            }
            StateEffect::PersistTool(tool_id) => {
                save_active_tool(&tool_id);
            }
        }
    }

    if need_broadcast {
        ipc_server.broadcast(&build_ui_state(sm));
    }
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok()?.modified().ok()
}

fn maybe_reload_config(
    config_path: &Path,
    last_mtime: &mut Option<SystemTime>,
    last_check: &mut Instant,
    sm: &mut WheelStateMachine,
    ipc_server: &IpcServer,
) {
    if sm.mode != ModeState::Idle || last_check.elapsed() < Duration::from_secs(1) {
        return;
    }
    *last_check = Instant::now();
    let current = file_mtime(config_path);
    if current.is_some() && current != *last_mtime {
        *last_mtime = current;
        eprintln!(
            "[config] Change detected, reloading {}",
            config_path.display()
        );
        let new_cfg = load_or_create_config(Some(config_path));
        sm.reload_config(new_cfg);
        ipc_server.broadcast(&build_ui_state(sm));
    }
}
