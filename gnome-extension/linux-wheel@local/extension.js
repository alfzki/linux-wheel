import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import { Extension } from 'resource:///org/gnome/shell/extensions/extension.js';
import { WheelOverlay } from './wheelOverlay.js';

export default class LinuxWheelExtension extends Extension {
    enable() {
        this._overlay = new WheelOverlay();
        this._cancellable = new Gio.Cancellable();
        this._connection = null;
        this._dataInput = null;
        this._outputStream = null;
        this._reconnectSourceId = 0;
        this._destroyed = false;
        this._trackedWindow = null;
        this._titleSignalId = 0;

        this._focusSignalId = global.display.connect('notify::focus-window', () => {
            this._trackFocusWindow();
            this._sendActiveApp();
        });
        this._trackFocusWindow();

        this._connectToDaemon();
    }

    disable() {
        this._destroyed = true;

        this._untrackFocusWindow();
        if (this._focusSignalId) {
            global.display.disconnect(this._focusSignalId);
            this._focusSignalId = 0;
        }
        if (this._reconnectSourceId) {
            GLib.source_remove(this._reconnectSourceId);
            this._reconnectSourceId = 0;
        }
        if (this._cancellable) {
            this._cancellable.cancel();
            this._cancellable = null;
        }
        this._closeConnection();

        if (this._overlay) {
            this._overlay.destroy();
            this._overlay = null;
        }
    }

    _socketPath() {
        const runtimeDir = GLib.get_user_runtime_dir() || '/tmp';
        return GLib.build_filenamev([runtimeDir, 'linux-wheel.sock']);
    }

    _closeConnection() {
        this._dataInput = null;
        this._outputStream = null;
        if (this._connection) {
            try {
                this._connection.close(null);
            } catch (_e) {
                // ignore
            }
            this._connection = null;
        }
    }

    _scheduleReconnect() {
        if (this._destroyed || this._reconnectSourceId) {
            return;
        }
        this._reconnectSourceId = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 2, () => {
            this._reconnectSourceId = 0;
            if (!this._destroyed) {
                this._connectToDaemon();
            }
            return GLib.SOURCE_REMOVE;
        });
    }

    _connectToDaemon() {
        if (this._destroyed) {
            return;
        }
        const path = this._socketPath();
        if (!GLib.file_test(path, GLib.FileTest.EXISTS)) {
            this._scheduleReconnect();
            return;
        }

        const addr = Gio.UnixSocketAddress.new(path);
        const client = new Gio.SocketClient();
        client.connect_async(addr, this._cancellable, (src, res) => {
            if (this._destroyed) {
                return;
            }
            try {
                this._connection = src.connect_finish(res);
                this._dataInput = new Gio.DataInputStream({
                    base_stream: this._connection.get_input_stream(),
                });
                this._outputStream = this._connection.get_output_stream();
                this._sendActiveApp();
                this._readNextLine();
            } catch (_e) {
                this._closeConnection();
                this._scheduleReconnect();
            }
        });
    }

    _readNextLine() {
        if (this._destroyed || !this._dataInput) {
            return;
        }
        this._dataInput.read_line_async(
            GLib.PRIORITY_DEFAULT,
            this._cancellable,
            (stream, res) => {
                if (this._destroyed) {
                    return;
                }
                try {
                    const [line] = stream.read_line_finish_utf8(res);
                    if (line === null) {
                        // Daemon disconnected cleanly
                        this._closeConnection();
                        if (this._overlay) {
                            this._overlay.updateState({ visible: false, tools: [] });
                        }
                        this._scheduleReconnect();
                        return;
                    }
                    this._handleMessage(line);
                    this._readNextLine();
                } catch (e) {
                    if (!e.matches?.(Gio.IOErrorEnum, Gio.IOErrorEnum.CANCELLED)) {
                        console.error(`[linux-wheel] IPC read error: ${e}`);
                    }
                    this._closeConnection();
                    if (this._overlay) {
                        this._overlay.updateState({ visible: false, tools: [] });
                    }
                    this._scheduleReconnect();
                }
            }
        );
    }

    _handleMessage(line) {
        const trimmed = line.trim();
        if (!trimmed) {
            return;
        }
        try {
            const msg = JSON.parse(trimmed);
            if (msg.type === 'state' && this._overlay) {
                this._overlay.updateState(msg);
            }
        } catch (_e) {
            // ignore malformed JSON
        }
    }

    _trackFocusWindow() {
        this._untrackFocusWindow();
        const win = global.display.focus_window;
        if (!win) {
            return;
        }
        this._trackedWindow = win;
        this._titleSignalId = win.connect('notify::title', () => {
            this._sendActiveApp();
        });
    }

    _untrackFocusWindow() {
        if (this._trackedWindow && this._titleSignalId) {
            try {
                this._trackedWindow.disconnect(this._titleSignalId);
            } catch (_e) {
                // window may already be disposed
            }
        }
        this._trackedWindow = null;
        this._titleSignalId = 0;
    }

    _sendActiveApp() {
        if (!this._outputStream || this._destroyed) {
            return;
        }
        const win = global.display.focus_window;
        const wmClass = win ? (win.get_wm_class() || '') : '';
        const title = win ? (win.get_title() || '') : '';
        const payload = `${JSON.stringify({ type: 'active_app', wm_class: wmClass, title })}\n`;
        try {
            const bytes = new GLib.Bytes(new TextEncoder().encode(payload));
            this._outputStream.write_bytes_async(bytes, GLib.PRIORITY_DEFAULT, this._cancellable, (s, r) => {
                try {
                    s.write_bytes_finish(r);
                } catch (_e) {
                    // ignore
                }
            });
        } catch (_e) {
            // ignore
        }
    }
}
