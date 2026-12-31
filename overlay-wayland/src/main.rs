mod ipc;
mod renderer;
mod wayland;

use ipc::{default_socket_path, demo_state, spawn_ipc_listener, UiState};
use renderer::WheelRenderer;
use std::env;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use wayland::{run_wayland_overlay, OverlayOptions};

static STOP_REQUESTED: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_signal(_sig: libc::c_int) {
    STOP_REQUESTED.store(true, Ordering::SeqCst);
}

fn main() {
    let mut preview_xdg = false;
    let mut follow_cursor = false;
    let mut forced_scale: Option<u32> = None;
    let mut render_png: Option<PathBuf> = None;
    let mut highlight_idx: usize = 0;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--preview" => preview_xdg = true,
            "--follow-cursor" => follow_cursor = true,
            "--scale" => {
                if let Some(val) = args.next() {
                    forced_scale = val.parse::<u32>().ok().map(|s| s.clamp(1, 4));
                }
            }
            "--render-png" => {
                if let Some(p) = args.next() {
                    render_png = Some(PathBuf::from(p));
                } else {
                    eprintln!("[error] --render-png requires an output file path");
                    std::process::exit(1);
                }
            }
            "--highlight" => {
                if let Some(val) = args.next() {
                    highlight_idx = val.parse::<usize>().unwrap_or(0);
                }
            }
            "-h" | "--help" => {
                println!("linux-wheel-overlay (Pure-Rust Wayland Layer Shell UI)");
                println!("Usage: linux-wheel-overlay [OPTIONS]");
                println!("  --follow-cursor        Position near cursor on Hyprland (via hyprctl cursorpos)");
                println!("  --preview              Use standard xdg-shell window (for testing on GNOME)");
                println!("  --scale <1-4>          Override HiDPI buffer scale factor");
                println!("  --render-png <PATH>    Render a demo wheel to PNG and exit (for visual checks)");
                println!("  --highlight <INDEX>    Highlighted slot index for --render-png (default: 0)");
                return;
            }
            other => {
                eprintln!("[error] Unknown option: {other}");
                std::process::exit(1);
            }
        }
    }

    if let Some(out_path) = render_png {
        let mut renderer = WheelRenderer::new();
        let state = demo_state(highlight_idx);
        let scale = forced_scale.unwrap_or(2);
        let pixmap = renderer.render(&state, scale);
        if let Err(err) = pixmap.save_png(&out_path) {
            eprintln!("[error] Failed to save {}: {err}", out_path.display());
            std::process::exit(1);
        }
        println!(
            "Rendered demo wheel ({}x{}) to {}",
            pixmap.width(),
            pixmap.height(),
            out_path.display()
        );
        return;
    }

    unsafe {
        libc::signal(libc::SIGINT, handle_signal as *const () as usize);
        libc::signal(libc::SIGTERM, handle_signal as *const () as usize);
    }

    let (wake_read_fd, wake_write_fd) = match create_nonblocking_pipe() {
        Ok(fds) => fds,
        Err(err) => {
            eprintln!("[fatal] Failed to create wakeup pipe: {err}");
            std::process::exit(1);
        }
    };

    let running = Arc::new(AtomicBool::new(true));
    let running_sig = Arc::clone(&running);
    std::thread::spawn(move || {
        while running_sig.load(Ordering::SeqCst) {
            if STOP_REQUESTED.load(Ordering::SeqCst) {
                running_sig.store(false, Ordering::SeqCst);
                let byte: [u8; 1] = [1];
                unsafe {
                    let _ = libc::write(wake_write_fd, byte.as_ptr() as *const libc::c_void, 1);
                }
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    });

    let shared_state = Arc::new(Mutex::new(UiState::default()));
    spawn_ipc_listener(default_socket_path(), Arc::clone(&shared_state), wake_write_fd);

    let options = OverlayOptions {
        preview_xdg,
        follow_cursor,
        forced_scale,
    };

    let res = run_wayland_overlay(shared_state, wake_read_fd, running, options);

    unsafe {
        libc::close(wake_read_fd);
        libc::close(wake_write_fd);
    }

    if let Err(err) = res {
        eprintln!("[overlay] {err}");
        std::process::exit(1);
    }
}

fn create_nonblocking_pipe() -> std::io::Result<(libc::c_int, libc::c_int)> {
    let mut fds = [0 as libc::c_int; 2];
    let ret = unsafe { libc::pipe(fds.as_mut_ptr()) };
    if ret != 0 {
        return Err(std::io::Error::last_os_error());
    }
    for &fd in &fds {
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFL);
            if flags >= 0 {
                libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
            }
        }
    }
    Ok((fds[0], fds[1]))
}
