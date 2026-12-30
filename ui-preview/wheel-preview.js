#!/usr/bin/env -S gjs -m
// Instant GTK4 preview overlay for testing Linux Wheel without logging out of GNOME.
// For daily use (zero focus stealing + fullscreen overlay + per-app detection),
// enable the native GNOME Shell Extension in gnome-extension/linux-wheel@local/.

import Gtk from 'gi://Gtk?version=4.0';
import Gdk from 'gi://Gdk?version=4.0';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import {
    WHEEL_SIZE,
    drawWheel,
} from '../gnome-extension/linux-wheel@local/wheelRenderer.js';

let currentState = {
    visible: false,
    active_index: 0,
    highlighted_index: 0,
    tools: [],
};

const app = new Gtk.Application({
    application_id: 'dev.linuxwheel.Preview',
    flags: Gio.ApplicationFlags.NON_UNIQUE,
});

app.connect('activate', () => {
    const css = new Gtk.CssProvider();
    css.load_from_string('window { background-color: transparent; box-shadow: none; }');
    Gtk.StyleContext.add_provider_for_display(
        Gdk.Display.get_default(),
        css,
        Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
    );

    const win = new Gtk.ApplicationWindow({
        application: app,
        title: 'Linux Wheel',
        decorated: false,
        resizable: false,
        default_width: WHEEL_SIZE,
        default_height: WHEEL_SIZE,
    });

    const area = new Gtk.DrawingArea({
        content_width: WHEEL_SIZE,
        content_height: WHEEL_SIZE,
    });
    area.set_draw_func((_widget, cr, w, h) => drawWheel(cr, w, h, currentState));
    win.set_child(area);

    // Keep app alive even while window is hidden
    app.hold();

    const socketPath = GLib.build_filenamev([
        GLib.get_user_runtime_dir() || '/tmp',
        'linux-wheel.sock',
    ]);

    let activeConn = null;
    let activeInput = null;
    let reconnectTimer = 0;

    function closeConn() {
        activeInput = null;
        if (activeConn) {
            try {
                activeConn.close(null);
            } catch (_e) {
                // ignore
            }
            activeConn = null;
        }
    }

    function scheduleReconnect() {
        if (reconnectTimer) return;
        reconnectTimer = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 1, () => {
            reconnectTimer = 0;
            connectLoop();
            return GLib.SOURCE_REMOVE;
        });
    }

    function connectLoop() {
        closeConn();
        if (!GLib.file_test(socketPath, GLib.FileTest.EXISTS)) {
            scheduleReconnect();
            return;
        }
        const client = new Gio.SocketClient();
        client.connect_async(Gio.UnixSocketAddress.new(socketPath), null, (src, res) => {
            try {
                activeConn = src.connect_finish(res);
                activeInput = new Gio.DataInputStream({
                    base_stream: activeConn.get_input_stream(),
                });
                print(`[preview] Connected to ${socketPath}`);

                function readLine() {
                    if (!activeInput) return;
                    activeInput.read_line_async(GLib.PRIORITY_DEFAULT, null, (s, r) => {
                        try {
                            const [line] = s.read_line_finish_utf8(r);
                            if (line === null) {
                                print('[preview] Daemon disconnected, waiting to reconnect...');
                                win.set_visible(false);
                                closeConn();
                                scheduleReconnect();
                                return;
                            }
                            const msg = JSON.parse(line.trim());
                            if (msg.type === 'state') {
                                const wasVisible = Boolean(currentState.visible);
                                currentState = msg;
                                const tool = msg.tools?.[msg.highlighted_index]?.label || '?';
                                if (msg.visible) {
                                    print(`[preview] Wheel OPEN -> ${tool}`);
                                    if (!wasVisible) {
                                        win.present();
                                    }
                                    area.queue_draw();
                                } else {
                                    const active = msg.tools?.[msg.active_index]?.label || '?';
                                    print(`[preview] Wheel CLOSED (active tool: ${active})`);
                                    if (wasVisible || win.get_visible()) {
                                        win.set_visible(false);
                                    }
                                }
                            }
                            readLine();
                        } catch (e) {
                            printerr(`[preview] IPC read error: ${e}`);
                            win.set_visible(false);
                            closeConn();
                            scheduleReconnect();
                        }
                    });
                }
                readLine();
            } catch (e) {
                printerr(`[preview] Connect error: ${e}`);
                closeConn();
                scheduleReconnect();
            }
        });
    }

    connectLoop();
});

app.run(null);
