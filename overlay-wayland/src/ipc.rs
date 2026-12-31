use serde::Deserialize;
use std::env;
use std::io::{BufRead, BufReader};
use std::os::unix::io::RawFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Deserialize)]
pub struct UiToolItem {
    #[allow(dead_code)]
    pub id: String,
    pub label: String,
    pub icon: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct UiState {
    #[serde(default)]
    pub visible: bool,
    #[serde(default)]
    #[allow(dead_code)]
    pub active_index: usize,
    #[serde(default)]
    pub highlighted_index: usize,
    #[serde(default)]
    #[allow(dead_code)]
    pub active_app: String,
    #[serde(default)]
    #[allow(dead_code)]
    pub active_profile: Option<String>,
    #[serde(default)]
    pub tools: Vec<UiToolItem>,
}

#[derive(Debug, Deserialize)]
struct IncomingMessage {
    #[serde(rename = "type")]
    msg_type: String,
    #[serde(default)]
    visible: bool,
    #[serde(default)]
    active_index: usize,
    #[serde(default)]
    highlighted_index: usize,
    #[serde(default)]
    active_app: String,
    #[serde(default)]
    active_profile: Option<String>,
    #[serde(default)]
    tools: Vec<UiToolItem>,
}

pub fn default_socket_path() -> PathBuf {
    if let Ok(runtime) = env::var("XDG_RUNTIME_DIR") {
        if !runtime.is_empty() {
            return PathBuf::from(runtime).join("linux-wheel.sock");
        }
    }
    PathBuf::from("/tmp/linux-wheel.sock")
}

/// Sample state used by `--render-png` to preview the wheel without a running daemon.
pub fn demo_state(highlighted_index: usize) -> UiState {
    UiState {
        visible: true,
        active_index: highlighted_index,
        highlighted_index,
        active_app: String::new(),
        active_profile: None,
        tools: vec![
            UiToolItem {
                id: "volume".into(),
                label: "Volume".into(),
                icon: "volume".into(),
            },
            UiToolItem {
                id: "scroll".into(),
                label: "Scroll".into(),
                icon: "scroll".into(),
            },
            UiToolItem {
                id: "zoom".into(),
                label: "Zoom".into(),
                icon: "zoom".into(),
            },
            UiToolItem {
                id: "undo".into(),
                label: "Undo".into(),
                icon: "undo".into(),
            },
            UiToolItem {
                id: "brightness".into(),
                label: "Brightness".into(),
                icon: "brightness".into(),
            },
            UiToolItem {
                id: "custom".into(),
                label: "Tabs".into(),
                icon: "tabs".into(),
            },
        ],
    }
}

/// Spawns a background thread that connects to `linux-wheel.sock` (with auto-reconnect),
/// updates `shared_state`, and writes a wakeup byte to `wake_write_fd`.
pub fn spawn_ipc_listener(
    socket_path: PathBuf,
    shared_state: Arc<Mutex<UiState>>,
    wake_write_fd: RawFd,
) {
    thread::spawn(move || {
        let mut connected_once = false;
        loop {
            match UnixStream::connect(&socket_path) {
                Ok(stream) => {
                    if !connected_once {
                        eprintln!("[overlay] Connected to {}", socket_path.display());
                        connected_once = true;
                    }
                    let reader = BufReader::new(stream);
                    for line in reader.lines().map_while(Result::ok) {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        if let Ok(msg) = serde_json::from_str::<IncomingMessage>(trimmed) {
                            if msg.msg_type == "state" {
                                if let Ok(mut guard) = shared_state.lock() {
                                    *guard = UiState {
                                        visible: msg.visible,
                                        active_index: msg.active_index,
                                        highlighted_index: msg.highlighted_index,
                                        active_app: msg.active_app,
                                        active_profile: msg.active_profile,
                                        tools: msg.tools,
                                    };
                                }
                                notify_pipe(wake_write_fd);
                            }
                        }
                    }

                    // Daemon disconnected -> hide overlay cleanly
                    if let Ok(mut guard) = shared_state.lock() {
                        if guard.visible {
                            guard.visible = false;
                            notify_pipe(wake_write_fd);
                        }
                    }
                }
                Err(_) => {
                    // Daemon not yet ready; retry gently
                }
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
}

fn notify_pipe(fd: RawFd) {
    let byte: [u8; 1] = [1];
    unsafe {
        let _ = libc::write(fd, byte.as_ptr() as *const libc::c_void, 1);
    }
}

/// Optional Hyprland cursor positioning (inspired by Kando's Hyprland backend).
/// Queries `hyprctl cursorpos` and returns `(x, y)` relative to the active monitor if available.
pub fn query_hyprland_cursor_local() -> Option<(i32, i32, i32, i32)> {
    if env::var("HYPRLAND_INSTANCE_SIGNATURE")
        .ok()
        .filter(|s| !s.is_empty())
        .is_none()
    {
        return None;
    }

    let pos_out = Command::new("hyprctl").arg("cursorpos").output().ok()?;
    if !pos_out.status.success() {
        return None;
    }
    let pos_str = String::from_utf8_lossy(&pos_out.stdout);
    let (cx, cy) = parse_hyprctl_cursorpos(&pos_str)?;

    // Query monitors JSON so we convert global coordinates into monitor-local coordinates
    let mon_out = Command::new("hyprctl")
        .args(["monitors", "-j"])
        .output()
        .ok()?;
    if mon_out.status.success() {
        let mon_str = String::from_utf8_lossy(&mon_out.stdout);
        if let Some((lx, ly, mw, mh)) = map_cursor_to_monitor_local(cx, cy, &mon_str) {
            return Some((lx, ly, mw, mh));
        }
    }

    Some((cx, cy, 1920, 1080))
}

pub fn parse_hyprctl_cursorpos(raw: &str) -> Option<(i32, i32)> {
    let (xs, ys) = raw.trim().split_once(',')?;
    let x = xs.trim().parse::<i32>().ok()?;
    let y = ys.trim().parse::<i32>().ok()?;
    Some((x, y))
}

pub fn map_cursor_to_monitor_local(
    cx: i32,
    cy: i32,
    monitors_json: &str,
) -> Option<(i32, i32, i32, i32)> {
    let mons: serde_json::Value = serde_json::from_str(monitors_json).ok()?;
    let arr = mons.as_array()?;
    for mon in arr {
        let mx = mon.get("x")?.as_i64()? as i32;
        let my = mon.get("y")?.as_i64()? as i32;
        let raw_w = mon.get("width")?.as_f64()?;
        let raw_h = mon.get("height")?.as_f64()?;
        let scale = mon
            .get("scale")
            .and_then(|v| v.as_f64())
            .filter(|&s| s > 0.0)
            .unwrap_or(1.0);
        let lw = (raw_w / scale).round() as i32;
        let lh = (raw_h / scale).round() as i32;
        if cx >= mx && cx < mx + lw && cy >= my && cy < my + lh {
            return Some((cx - mx, cy - my, lw, lh));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hyprctl_cursorpos_output() {
        assert_eq!(parse_hyprctl_cursorpos("960, 540\n"), Some((960, 540)));
        assert_eq!(parse_hyprctl_cursorpos("-120,300"), Some((-120, 300)));
        assert_eq!(parse_hyprctl_cursorpos("invalid"), None);
    }

    #[test]
    fn maps_global_cursor_to_scaled_monitor_local_coords() {
        let json = r#"[
            {"x": 0, "y": 0, "width": 3840, "height": 2160, "scale": 2.0},
            {"x": 1920, "y": 0, "width": 2560, "height": 1440, "scale": 1.0}
        ]"#;
        assert_eq!(
            map_cursor_to_monitor_local(2100, 400, json),
            Some((180, 400, 2560, 1440))
        );
        assert_eq!(
            map_cursor_to_monitor_local(500, 300, json),
            Some((500, 300, 1920, 1080))
        );
    }
}
