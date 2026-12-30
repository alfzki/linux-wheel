use crate::ipc::IncomingUiMessage;
use std::env;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

const SWAY_IPC_MAGIC: &[u8; 6] = b"i3-ipc";
const SWAY_IPC_SUBSCRIBE: u32 = 2;
const SWAY_IPC_EVENT_WINDOW: u32 = 0x8000_0003;

/// Spawns a desktop-native active-window watcher when running under compositors
/// that expose a direct IPC socket (Hyprland, Sway / i3).
///
/// Under GNOME Shell or KDE Plasma, active-window updates arrive externally from
/// the desktop extension/script via `linux-wheel.sock`, so no extra thread is kept alive.
pub fn spawn_if_supported(tx: Sender<IncomingUiMessage>) {
    if let Some(sig) = non_empty_env("HYPRLAND_INSTANCE_SIGNATURE") {
        let sock_path = hyprland_event_socket_path(&sig);
        eprintln!(
            "[window-watcher] Hyprland detected; watching {}",
            sock_path.display()
        );
        thread::spawn(move || run_hyprland_watcher(sig, tx));
        return;
    }

    if let Some(sock) = non_empty_env("SWAYSOCK").or_else(|| non_empty_env("I3SOCK")) {
        eprintln!("[window-watcher] Sway/i3 detected; watching {sock}");
        thread::spawn(move || run_sway_watcher(PathBuf::from(sock), tx));
        return;
    }

    // GNOME, KDE, or other DE: active-window updates come over linux-wheel.sock.
}

fn non_empty_env(key: &str) -> Option<String> {
    env::var(key).ok().filter(|v| !v.trim().is_empty())
}

fn hyprland_socket_dir(signature: &str) -> PathBuf {
    if let Some(runtime) = non_empty_env("XDG_RUNTIME_DIR") {
        let candidate = PathBuf::from(&runtime).join("hypr").join(signature);
        if candidate.exists() {
            return candidate;
        }
    }
    PathBuf::from("/tmp").join("hypr").join(signature)
}

fn hyprland_event_socket_path(signature: &str) -> PathBuf {
    hyprland_socket_dir(signature).join(".socket2.sock")
}

fn hyprland_command_socket_path(signature: &str) -> PathBuf {
    hyprland_socket_dir(signature).join(".socket.sock")
}

fn run_hyprland_watcher(signature: String, tx: Sender<IncomingUiMessage>) {
    loop {
        if let Some((wm_class, title)) = query_hyprland_initial_window(&signature) {
            let _ = tx.send(IncomingUiMessage::ActiveApp { wm_class, title });
        }

        let sock_path = hyprland_event_socket_path(&signature);
        match UnixStream::connect(&sock_path) {
            Ok(stream) => {
                let reader = BufReader::new(stream);
                for line in reader.lines().map_while(Result::ok) {
                    if let Some((wm_class, title)) = parse_hyprland_event_line(&line) {
                        if tx
                            .send(IncomingUiMessage::ActiveApp { wm_class, title })
                            .is_err()
                        {
                            return;
                        }
                    }
                }
            }
            Err(_) => {
                // Compositor may still be starting or reloading; retry gently.
            }
        }
        thread::sleep(Duration::from_secs(2));
    }
}

fn query_hyprland_initial_window(signature: &str) -> Option<(String, String)> {
    let mut stream = UnixStream::connect(hyprland_command_socket_path(signature)).ok()?;
    stream.write_all(b"j/activewindow").ok()?;
    stream.flush().ok()?;
    let mut body = String::new();
    stream.read_to_string(&mut body).ok()?;
    parse_hyprland_activewindow_json(&body)
}

/// Parses a Hyprland `.socket2.sock` event line.
/// Format: `activewindow>><WINDOWCLASS>,<WINDOWTITLE>`
pub fn parse_hyprland_event_line(line: &str) -> Option<(String, String)> {
    let rest = line.trim_end_matches(['\r', '\n']).strip_prefix("activewindow>>")?;
    let (wm_class, title) = match rest.split_once(',') {
        Some((cls, ttl)) => (cls.trim().to_string(), ttl.trim().to_string()),
        None => (rest.trim().to_string(), String::new()),
    };
    Some((wm_class, title))
}

/// Parses Hyprland `j/activewindow` JSON response.
pub fn parse_hyprland_activewindow_json(raw: &str) -> Option<(String, String)> {
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    let wm_class = val
        .get("class")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let title = val
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if wm_class.is_empty() && title.is_empty() {
        return None;
    }
    Some((wm_class, title))
}

fn run_sway_watcher(sock_path: PathBuf, tx: Sender<IncomingUiMessage>) {
    loop {
        if let Ok(mut stream) = UnixStream::connect(&sock_path) {
            let sub_frame = encode_sway_ipc_frame(SWAY_IPC_SUBSCRIBE, br#"["window"]"#);
            if stream.write_all(&sub_frame).is_ok() && stream.flush().is_ok() {
                // Read subscription ACK frame first
                if read_sway_ipc_frame(&mut stream).is_ok() {
                    while let Ok((msg_type, payload)) = read_sway_ipc_frame(&mut stream) {
                        if msg_type == SWAY_IPC_EVENT_WINDOW {
                            if let Ok(text) = std::str::from_utf8(&payload) {
                                if let Some((wm_class, title)) = parse_sway_window_event(text) {
                                    if tx
                                        .send(IncomingUiMessage::ActiveApp { wm_class, title })
                                        .is_err()
                                    {
                                        return;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        thread::sleep(Duration::from_secs(2));
    }
}

pub fn encode_sway_ipc_frame(msg_type: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(14 + payload.len());
    out.extend_from_slice(SWAY_IPC_MAGIC);
    out.extend_from_slice(&(payload.len() as u32).to_ne_bytes());
    out.extend_from_slice(&msg_type.to_ne_bytes());
    out.extend_from_slice(payload);
    out
}

pub fn read_sway_ipc_frame<R: Read>(reader: &mut R) -> std::io::Result<(u32, Vec<u8>)> {
    let mut header = [0u8; 14];
    reader.read_exact(&mut header)?;
    if &header[0..6] != SWAY_IPC_MAGIC {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid i3-ipc magic header",
        ));
    }
    let len = u32::from_ne_bytes([header[6], header[7], header[8], header[9]]) as usize;
    let msg_type = u32::from_ne_bytes([header[10], header[11], header[12], header[13]]);
    // Guard against bogus huge frames
    if len > 4 * 1024 * 1024 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "i3-ipc payload too large",
        ));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload)?;
    Ok((msg_type, payload))
}

/// Parses a Sway / i3 window event JSON payload (`change`: `"focus"` or `"title"`).
pub fn parse_sway_window_event(raw: &str) -> Option<(String, String)> {
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    let change = val.get("change").and_then(|v| v.as_str())?;
    if change != "focus" && change != "title" {
        return None;
    }

    let container = val.get("container")?;
    // Ignore title updates for unfocused background windows
    if change == "title" && container.get("focused").and_then(|v| v.as_bool()) == Some(false) {
        return None;
    }

    let wm_class = container
        .get("app_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            container
                .get("window_properties")
                .and_then(|wp| wp.get("class"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or("")
        .trim()
        .to_string();

    let title = container
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    Some((wm_class, title))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn hyprland_event_parses_class_and_title_with_commas() {
        let line = "activewindow>>firefox,Design System, v2 – Figma — Mozilla Firefox\n";
        let parsed = parse_hyprland_event_line(line);
        assert_eq!(
            parsed,
            Some((
                "firefox".to_string(),
                "Design System, v2 – Figma — Mozilla Firefox".to_string()
            ))
        );
    }

    #[test]
    fn hyprland_event_handles_empty_desktop_and_ignores_others() {
        assert_eq!(
            parse_hyprland_event_line("activewindow>>,\n"),
            Some((String::new(), String::new()))
        );
        assert_eq!(parse_hyprland_event_line("workspace>>2\n"), None);
        assert_eq!(parse_hyprland_event_line("activewindowv2>>55a1bc\n"), None);
    }

    #[test]
    fn hyprland_initial_json_parses_correctly() {
        let json = r#"{"class":"org.inkscape.Inkscape","title":"logo.svg - Inkscape"}"#;
        assert_eq!(
            parse_hyprland_activewindow_json(json),
            Some((
                "org.inkscape.Inkscape".to_string(),
                "logo.svg - Inkscape".to_string()
            ))
        );
        assert_eq!(parse_hyprland_activewindow_json("{}"), None);
    }

    #[test]
    fn sway_event_parses_wayland_app_id_and_xwayland_class() {
        let wayland_ev = r#"{
            "change": "focus",
            "container": {
                "focused": true,
                "app_id": "firefox",
                "name": "UI Kit – Figma — Mozilla Firefox"
            }
        }"#;
        assert_eq!(
            parse_sway_window_event(wayland_ev),
            Some((
                "firefox".to_string(),
                "UI Kit – Figma — Mozilla Firefox".to_string()
            ))
        );

        let xwayland_ev = r#"{
            "change": "title",
            "container": {
                "focused": true,
                "app_id": null,
                "window_properties": { "class": "Blender" },
                "name": "scene.blend - Blender"
            }
        }"#;
        assert_eq!(
            parse_sway_window_event(xwayland_ev),
            Some(("Blender".to_string(), "scene.blend - Blender".to_string()))
        );
    }

    #[test]
    fn sway_event_ignores_unfocused_title_and_close_changes() {
        let unfocused = r#"{
            "change": "title",
            "container": { "focused": false, "app_id": "firefox", "name": "Background Tab" }
        }"#;
        assert_eq!(parse_sway_window_event(unfocused), None);

        let closed = r#"{
            "change": "close",
            "container": { "focused": true, "app_id": "firefox", "name": "Closed" }
        }"#;
        assert_eq!(parse_sway_window_event(closed), None);
    }

    #[test]
    fn sway_ipc_frame_roundtrip() {
        let payload = br#"["window"]"#;
        let frame = encode_sway_ipc_frame(SWAY_IPC_SUBSCRIBE, payload);
        let mut cursor = Cursor::new(frame);
        let (msg_type, decoded) = read_sway_ipc_frame(&mut cursor).unwrap();
        assert_eq!(msg_type, SWAY_IPC_SUBSCRIBE);
        assert_eq!(decoded, payload);
    }
}
