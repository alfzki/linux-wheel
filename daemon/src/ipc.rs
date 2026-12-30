use crate::state::WheelStateMachine;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Debug, Clone, Serialize)]
pub struct UiToolItem {
    pub id: String,
    pub label: String,
    pub icon: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UiStateMessage {
    #[serde(rename = "type")]
    pub msg_type: &'static str,
    pub visible: bool,
    pub active_index: usize,
    pub highlighted_index: usize,
    pub active_app: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_profile: Option<String>,
    pub tools: Vec<UiToolItem>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IncomingUiMessage {
    ActiveApp {
        wm_class: String,
        #[serde(default)]
        title: String,
    },
    Reload,
    Simulate {
        action: String,
        #[serde(default)]
        delta: Option<i32>,
    },
}

pub fn build_ui_state(sm: &WheelStateMachine) -> UiStateMessage {
    let active_profile = sm
        .matching_app_profile()
        .map(|p| p.display_name().to_string());
    let tools = sm
        .effective_tools()
        .into_iter()
        .map(|t| UiToolItem {
            id: t.id,
            label: t.label,
            icon: t.icon,
        })
        .collect();

    UiStateMessage {
        msg_type: "state",
        visible: sm.is_wheel_visible(),
        active_index: sm.active_index,
        highlighted_index: sm.highlighted_index,
        active_app: sm.active_app.clone(),
        active_profile,
        tools,
    }
}

/// Send a single newline-delimited JSON command to a running daemon over its Unix socket.
pub fn send_ipc_json(socket_path: &Path, json_payload: &str) -> std::io::Result<()> {
    let mut stream = UnixStream::connect(socket_path)?;
    stream.write_all(json_payload.as_bytes())?;
    if !json_payload.ends_with('\n') {
        stream.write_all(b"\n")?;
    }
    stream.flush()
}

/// Best-effort ping to a running daemon to immediately reload config.toml.
pub fn notify_daemon_reload(socket_path: &Path) {
    let _ = send_ipc_json(socket_path, r#"{"type":"reload"}"#);
}

pub struct IpcServer {
    socket_path: PathBuf,
    clients: Arc<Mutex<Vec<UnixStream>>>,
    last_state_json: Arc<Mutex<String>>,
    incoming_tx: Sender<IncomingUiMessage>,
    pub incoming_rx: Receiver<IncomingUiMessage>,
}

impl IpcServer {
    pub fn start(socket_path: PathBuf, initial_state: &UiStateMessage) -> std::io::Result<Self> {
        if socket_path.exists() {
            let _ = fs::remove_file(&socket_path);
        }
        let listener = UnixListener::bind(&socket_path)?;

        let initial_json = format!("{}\n", serde_json::to_string(initial_state).unwrap());
        let clients: Arc<Mutex<Vec<UnixStream>>> = Arc::new(Mutex::new(Vec::new()));
        let last_state_json = Arc::new(Mutex::new(initial_json));
        let (incoming_tx, incoming_rx): (Sender<IncomingUiMessage>, Receiver<IncomingUiMessage>) =
            mpsc::channel();

        let clients_bg = Arc::clone(&clients);
        let last_state_bg = Arc::clone(&last_state_json);
        let incoming_tx_bg = incoming_tx.clone();

        thread::spawn(move || {
            for conn in listener.incoming() {
                match conn {
                    Ok(mut stream) => {
                        // Send latest state snapshot immediately upon connect
                        if let Ok(snapshot) = last_state_bg.lock() {
                            let _ = stream.write_all(snapshot.as_bytes());
                            let _ = stream.flush();
                        }

                        if let Ok(read_stream) = stream.try_clone() {
                            let tx = incoming_tx_bg.clone();
                            thread::spawn(move || {
                                let reader = BufReader::new(read_stream);
                                for line in reader.lines().map_while(Result::ok) {
                                    let trimmed = line.trim();
                                    if trimmed.is_empty() {
                                        continue;
                                    }
                                    if let Ok(msg) =
                                        serde_json::from_str::<IncomingUiMessage>(trimmed)
                                    {
                                        let _ = tx.send(msg);
                                    }
                                }
                            });
                        }

                        if let Ok(mut list) = clients_bg.lock() {
                            list.push(stream);
                        }
                    }
                    Err(err) => {
                        eprintln!("[ipc] accept error: {err}");
                    }
                }
            }
        });

        Ok(Self {
            socket_path,
            clients,
            last_state_json,
            incoming_tx,
            incoming_rx,
        })
    }

    pub fn incoming_sender(&self) -> Sender<IncomingUiMessage> {
        self.incoming_tx.clone()
    }

    pub fn broadcast(&self, state: &UiStateMessage) {
        let Ok(mut payload) = serde_json::to_string(state) else {
            return;
        };
        payload.push('\n');

        if let Ok(mut last) = self.last_state_json.lock() {
            *last = payload.clone();
        }

        if let Ok(mut list) = self.clients.lock() {
            list.retain_mut(|stream| {
                stream.write_all(payload.as_bytes()).is_ok() && stream.flush().is_ok()
            });
        }
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket_path);
    }
}
