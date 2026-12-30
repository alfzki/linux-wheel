#!/usr/bin/env gjs -m
// Instant GTK4 preview overlay for testing Linux Wheel without logging out of GNOME.
// For daily use (zero focus stealing + fullscreen overlay + per-app detection),
// enable the native GNOME Shell Extension in gnome-extension/linux-wheel@local/.

import Gtk from 'gi://Gtk?version=4.0';
import Gdk from 'gi://Gdk?version=4.0';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Cairo from 'gi://cairo';

const WHEEL_SIZE = 280;
const OUTER_RADIUS = 122;
const INNER_RADIUS = 56;
const ICON_RADIUS = 88;
const ACCENT_LINE_WIDTH = 5.5;
const START_ANGLE = Math.PI;

let currentState = {
    visible: false,
    active_index: 0,
    highlighted_index: 0,
    tools: [],
};

function drawToolIcon(cr, iconName, cx, cy, isHighlighted) {
    cr.save();
    cr.translate(cx, cy);
    cr.setLineCap(Cairo.LineCap.ROUND);
    cr.setLineJoin(Cairo.LineJoin.ROUND);
    cr.setSourceRGBA(1.0, 1.0, 1.0, isHighlighted ? 1.0 : 0.78);
    cr.setLineWidth(1.9);

    switch (iconName) {
        case 'volume':
            cr.moveTo(-10, -4);
            cr.lineTo(-5, -4);
            cr.lineTo(1, -9);
            cr.lineTo(1, 9);
            cr.lineTo(-5, 4);
            cr.lineTo(-10, 4);
            cr.closePath();
            cr.stroke();
            cr.newSubPath();
            cr.arc(2.5, 0, 4.5, -0.7, 0.7);
            cr.stroke();
            cr.newSubPath();
            cr.arc(2.5, 0, 8.5, -0.75, 0.75);
            cr.stroke();
            break;
        case 'scroll':
            cr.moveTo(-6, -3);
            cr.lineTo(0, -9);
            cr.lineTo(6, -3);
            cr.stroke();
            cr.moveTo(-6, 3);
            cr.lineTo(0, 9);
            cr.lineTo(6, 3);
            cr.stroke();
            break;
        case 'zoom':
            cr.arc(-2, -2, 7.5, 0, Math.PI * 2);
            cr.stroke();
            cr.moveTo(3.5, 3.5);
            cr.lineTo(9.5, 9.5);
            cr.stroke();
            cr.moveTo(-5, -2);
            cr.lineTo(1, -2);
            cr.moveTo(-2, -5);
            cr.lineTo(-2, 1);
            cr.stroke();
            break;
        case 'undo':
            cr.arc(1, 2, 7.5, -Math.PI * 0.85, Math.PI * 0.45);
            cr.stroke();
            cr.moveTo(-8.5, -5.5);
            cr.lineTo(-6.5, -1.0);
            cr.lineTo(-2.0, -3.0);
            cr.stroke();
            break;
        case 'brightness':
            cr.arc(0, 0, 4.8, 0, Math.PI * 2);
            cr.stroke();
            for (let i = 0; i < 8; i++) {
                const a = (i * Math.PI) / 4;
                cr.moveTo(Math.cos(a) * 7.8, Math.sin(a) * 7.8);
                cr.lineTo(Math.cos(a) * 10.5, Math.sin(a) * 10.5);
            }
            cr.stroke();
            break;
        case 'custom':
            cr.rectangle(-9, -6.5, 18, 13);
            cr.stroke();
            cr.setLineWidth(1.6);
            for (const x of [-5, -1, 3, 6]) {
                cr.moveTo(x - 0.5, -2.5);
                cr.lineTo(x + 0.5, -2.5);
            }
            cr.moveTo(-4, 2.5);
            cr.lineTo(4, 2.5);
            cr.stroke();
            break;
        default:
            cr.arc(0, 0, 6, 0, Math.PI * 2);
            cr.stroke();
            break;
    }
    cr.restore();
}

function drawWheel(cr, width, height) {
    const cx = width / 2;
    const cy = height / 2;
    const tools = currentState.tools || [];
    const count = tools.length;
    if (count === 0) return;

    const slice = (Math.PI * 2) / count;
    const highlighted = Math.max(0, Math.min(count - 1, currentState.highlighted_index || 0));

    cr.save();
    cr.arc(cx, cy + 3, OUTER_RADIUS + 6, 0, Math.PI * 2);
    cr.setSourceRGBA(0, 0, 0, 0.30);
    cr.fill();
    cr.restore();

    cr.save();
    cr.arc(cx, cy, OUTER_RADIUS, 0, Math.PI * 2);
    cr.setSourceRGBA(0.06, 0.06, 0.07, 0.94);
    cr.fill();
    cr.arc(cx, cy, OUTER_RADIUS - 0.5, 0, Math.PI * 2);
    cr.setSourceRGBA(1, 1, 1, 0.09);
    cr.setLineWidth(1.0);
    cr.stroke();
    cr.restore();

    const hlCenter = START_ANGLE + highlighted * slice;
    const a0 = hlCenter - slice / 2;
    const a1 = hlCenter + slice / 2;

    cr.save();
    cr.arc(cx, cy, OUTER_RADIUS - 2, a0, a1);
    cr.arcNegative(cx, cy, INNER_RADIUS + 2, a1, a0);
    cr.closePath();
    cr.setSourceRGBA(0.30, 0.76, 1.0, 0.14);
    cr.fill();
    cr.restore();

    cr.save();
    cr.arc(cx, cy, OUTER_RADIUS - ACCENT_LINE_WIDTH / 2 - 1, a0 + 0.05, a1 - 0.05);
    cr.setSourceRGBA(0.30, 0.76, 1.0, 0.98);
    cr.setLineWidth(ACCENT_LINE_WIDTH);
    cr.setLineCap(Cairo.LineCap.ROUND);
    cr.stroke();
    cr.restore();

    for (let i = 0; i < count; i++) {
        const angle = START_ANGLE + i * slice;
        drawToolIcon(
            cr,
            tools[i].icon,
            cx + Math.cos(angle) * ICON_RADIUS,
            cy + Math.sin(angle) * ICON_RADIUS,
            i === highlighted
        );
    }

    cr.save();
    cr.arc(cx, cy, INNER_RADIUS, 0, Math.PI * 2);
    cr.setSourceRGBA(0.16, 0.16, 0.18, 0.98);
    cr.fill();
    cr.arc(cx, cy, INNER_RADIUS, 0, Math.PI * 2);
    cr.setSourceRGBA(1, 1, 1, 0.08);
    cr.setLineWidth(1.0);
    cr.stroke();
    cr.restore();

    const label = tools[highlighted].label || '';
    cr.save();
    cr.selectFontFace('Cantarell', Cairo.FontSlant.NORMAL, Cairo.FontWeight.NORMAL);
    cr.setFontSize(label.length > 9 ? 14 : 16);
    cr.setSourceRGBA(1, 1, 1, 0.96);
    const ext = cr.textExtents(label);
    const xBearing = ext.xBearing ?? ext.x_bearing ?? 0;
    const yBearing = ext.yBearing ?? ext.y_bearing ?? 0;
    cr.moveTo(cx - (ext.width / 2 + xBearing), cy - (ext.height / 2 + yBearing));
    cr.showText(label);
    cr.restore();
}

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
    area.set_draw_func((_widget, cr, w, h) => drawWheel(cr, w, h));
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
