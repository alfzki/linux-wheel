use crate::ipc::IncomingUiMessage;
use std::sync::mpsc::Sender;
use std::thread;
use zbus::blocking::connection::Builder as ConnectionBuilder;
use zbus::interface;

pub const DBUS_SERVICE_NAME: &str = "dev.linuxwheel.Daemon";
pub const DBUS_OBJECT_PATH: &str = "/dev/linuxwheel/Daemon";

struct LinuxWheelDbus {
    tx: Sender<IncomingUiMessage>,
}

#[interface(name = "dev.linuxwheel.Daemon")]
impl LinuxWheelDbus {
    /// Called by desktop scripts (e.g. KDE Plasma KWin Script) when the focused window or title changes.
    fn report_active_app(&self, wm_class: &str, title: &str) {
        let _ = self.tx.send(IncomingUiMessage::ActiveApp {
            wm_class: wm_class.trim().to_string(),
            title: title.trim().to_string(),
        });
    }

    /// Triggers an immediate reload of config.toml.
    fn reload_config(&self) {
        let _ = self.tx.send(IncomingUiMessage::Reload);
    }

    /// Allows external tools/scripts to send a simulation action (open/next/prev/close/cancel/click).
    fn simulate(&self, action: &str) {
        let _ = self.tx.send(IncomingUiMessage::Simulate {
            action: action.trim().to_string(),
            delta: None,
        });
    }
}

/// Spawns a lightweight pure-Rust session D-Bus endpoint (`dev.linuxwheel.Daemon`)
/// so sandboxed desktop integrations like KDE KWin Scripts can report the active window.
/// Fails silently if no D-Bus session bus is available.
pub fn spawn_if_available(tx: Sender<IncomingUiMessage>) {
    thread::spawn(move || {
        let iface = LinuxWheelDbus { tx };
        let conn = match ConnectionBuilder::session()
            .and_then(|b| b.name(DBUS_SERVICE_NAME))
            .and_then(|b| b.serve_at(DBUS_OBJECT_PATH, iface))
            .and_then(|b| b.build())
        {
            Ok(c) => c,
            Err(err) => {
                eprintln!("[dbus] Session D-Bus bridge unavailable ({err}); continuing without it");
                return;
            }
        };

        eprintln!("[dbus] Serving {DBUS_SERVICE_NAME} at {DBUS_OBJECT_PATH}");
        // Keep the blocking connection object alive for the lifetime of the daemon.
        loop {
            thread::park();
            let _ = &conn;
        }
    });
}
