import Clutter from 'gi://Clutter';
import St from 'gi://St';
import Cairo from 'gi://cairo';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const WHEEL_SIZE = 280;
const OUTER_RADIUS = 122;
const INNER_RADIUS = 56;
const ICON_RADIUS = 88;
const ACCENT_LINE_WIDTH = 5.5;
const START_ANGLE = Math.PI; // 9 o'clock (matches Windows 11 Wheel screenshot)

function drawToolIcon(cr, iconName, cx, cy, isHighlighted) {
    cr.save();
    cr.translate(cx, cy);
    cr.setLineCap(Cairo.LineCap.ROUND);
    cr.setLineJoin(Cairo.LineJoin.ROUND);

    const alpha = isHighlighted ? 1.0 : 0.78;
    cr.setSourceRGBA(1.0, 1.0, 1.0, alpha);
    cr.setLineWidth(1.9);

    switch (iconName) {
        case 'volume': {
            // Speaker body
            cr.moveTo(-10, -4);
            cr.lineTo(-5, -4);
            cr.lineTo(1, -9);
            cr.lineTo(1, 9);
            cr.lineTo(-5, 4);
            cr.lineTo(-10, 4);
            cr.closePath();
            cr.stroke();
            // Sound waves
            cr.newSubPath();
            cr.arc(2.5, 0, 4.5, -0.7, 0.7);
            cr.stroke();
            cr.newSubPath();
            cr.arc(2.5, 0, 8.5, -0.75, 0.75);
            cr.stroke();
            break;
        }
        case 'scroll': {
            // Up chevron
            cr.moveTo(-6, -3);
            cr.lineTo(0, -9);
            cr.lineTo(6, -3);
            cr.stroke();
            // Down chevron
            cr.moveTo(-6, 3);
            cr.lineTo(0, 9);
            cr.lineTo(6, 3);
            cr.stroke();
            break;
        }
        case 'zoom': {
            // Magnifying glass circle
            cr.arc(-2, -2, 7.5, 0, Math.PI * 2);
            cr.stroke();
            // Handle
            cr.moveTo(3.5, 3.5);
            cr.lineTo(9.5, 9.5);
            cr.stroke();
            // Plus sign inside lens
            cr.moveTo(-5, -2);
            cr.lineTo(1, -2);
            cr.moveTo(-2, -5);
            cr.lineTo(-2, 1);
            cr.stroke();
            break;
        }
        case 'undo': {
            // Curved undo arrow
            cr.arc(1, 2, 7.5, -Math.PI * 0.85, Math.PI * 0.45);
            cr.stroke();
            // Arrowhead pointing left-up
            cr.moveTo(-8.5, -5.5);
            cr.lineTo(-6.5, -1.0);
            cr.lineTo(-2.0, -3.0);
            cr.stroke();
            break;
        }
        case 'brightness': {
            // Sun center
            cr.arc(0, 0, 4.8, 0, Math.PI * 2);
            cr.stroke();
            // 8 rays
            for (let i = 0; i < 8; i++) {
                const a = (i * Math.PI) / 4;
                cr.moveTo(Math.cos(a) * 7.8, Math.sin(a) * 7.8);
                cr.lineTo(Math.cos(a) * 10.5, Math.sin(a) * 10.5);
            }
            cr.stroke();
            break;
        }
        case 'custom': {
            // Keyboard rectangle
            const w = 18;
            const h = 13;
            cr.rectangle(-w / 2, -h / 2, w, h);
            cr.stroke();
            // Key dots
            cr.setLineWidth(1.6);
            for (const x of [-5, -1, 3, 6]) {
                cr.moveTo(x - 0.5, -2.5);
                cr.lineTo(x + 0.5, -2.5);
            }
            // Spacebar
            cr.moveTo(-4, 2.5);
            cr.lineTo(4, 2.5);
            cr.stroke();
            break;
        }
        default: {
            cr.arc(0, 0, 6, 0, Math.PI * 2);
            cr.stroke();
            break;
        }
    }

    cr.restore();
}

export class WheelOverlay {
    constructor() {
        this._state = {
            visible: false,
            active_index: 0,
            highlighted_index: 0,
            active_app: '',
            tools: [],
        };

        this._actor = new St.DrawingArea({
            width: WHEEL_SIZE,
            height: WHEEL_SIZE,
            reactive: false,
            visible: false,
            opacity: 0,
            style_class: 'linux-wheel-overlay',
        });

        this._repaintId = this._actor.connect('repaint', (area) => this._onRepaint(area));
        Main.uiGroup.add_child(this._actor);
    }

    updateState(state) {
        const wasVisible = this._state.visible;
        this._state = state;

        if (state.visible) {
            if (!wasVisible) {
                this._positionNearPointer();
                this._actor.visible = true;
                this._actor.remove_all_transitions();
                this._actor.opacity = 0;
                this._actor.set_pivot_point(0.5, 0.5);
                this._actor.scale_x = 0.92;
                this._actor.scale_y = 0.92;
                this._actor.ease({
                    opacity: 255,
                    scale_x: 1.0,
                    scale_y: 1.0,
                    duration: 70,
                    mode: Clutter.AnimationMode.EASE_OUT_QUAD,
                });
            }
            this._actor.queue_repaint();
        } else if (wasVisible) {
            this._actor.remove_all_transitions();
            this._actor.ease({
                opacity: 0,
                scale_x: 0.94,
                scale_y: 0.94,
                duration: 70,
                mode: Clutter.AnimationMode.EASE_IN_QUAD,
                onComplete: () => {
                    if (!this._state.visible) {
                        this._actor.visible = false;
                    }
                },
            });
        }
    }

    _positionNearPointer() {
        const [px, py] = global.get_pointer();
        const monitor = Main.layoutManager.currentMonitor || Main.layoutManager.primaryMonitor;
        if (!monitor) {
            return;
        }
        const margin = 20;
        let x = Math.round(px - WHEEL_SIZE / 2);
        let y = Math.round(py - WHEEL_SIZE / 2);

        const minX = monitor.x + margin;
        const maxX = monitor.x + monitor.width - WHEEL_SIZE - margin;
        const minY = monitor.y + margin;
        const maxY = monitor.y + monitor.height - WHEEL_SIZE - margin;

        x = Math.max(minX, Math.min(maxX, x));
        y = Math.max(minY, Math.min(maxY, y));
        this._actor.set_position(x, y);
    }

    _onRepaint(area) {
        const cr = area.get_context();
        const [w, h] = area.get_surface_size();
        const cx = w / 2;
        const cy = h / 2;

        cr.setOperator(Cairo.Operator.CLEAR);
        cr.paint();
        cr.setOperator(Cairo.Operator.OVER);

        const tools = this._state.tools || [];
        const count = tools.length;
        if (count === 0) {
            cr.$dispose();
            return;
        }

        const slice = (Math.PI * 2) / count;
        const highlighted = Math.max(0, Math.min(count - 1, this._state.highlighted_index || 0));

        // Soft drop shadow halo
        cr.save();
        cr.arc(cx, cy + 3, OUTER_RADIUS + 6, 0, Math.PI * 2);
        cr.setSourceRGBA(0, 0, 0, 0.32);
        cr.fill();
        cr.restore();

        // Main outer wheel disc (Windows 11 dark style)
        cr.save();
        cr.arc(cx, cy, OUTER_RADIUS, 0, Math.PI * 2);
        cr.setSourceRGBA(0.06, 0.06, 0.07, 0.94);
        cr.fill();

        // Subtle outer border
        cr.arc(cx, cy, OUTER_RADIUS - 0.5, 0, Math.PI * 2);
        cr.setSourceRGBA(1.0, 1.0, 1.0, 0.09);
        cr.setLineWidth(1.0);
        cr.stroke();
        cr.restore();

        // Highlighted wedge fill + bright blue outer arc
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

        // Signature Windows 11 blue selection arc on outer rim
        cr.save();
        cr.arc(cx, cy, OUTER_RADIUS - ACCENT_LINE_WIDTH / 2 - 1, a0 + 0.05, a1 - 0.05);
        cr.setSourceRGBA(0.30, 0.76, 1.0, 0.98);
        cr.setLineWidth(ACCENT_LINE_WIDTH);
        cr.setLineCap(Cairo.LineCap.ROUND);
        cr.stroke();
        cr.restore();

        // Draw tool icons around the ring
        for (let i = 0; i < count; i++) {
            const angle = START_ANGLE + i * slice;
            const ix = cx + Math.cos(angle) * ICON_RADIUS;
            const iy = cy + Math.sin(angle) * ICON_RADIUS;
            drawToolIcon(cr, tools[i].icon, ix, iy, i === highlighted);
        }

        // Inner hub circle
        cr.save();
        cr.arc(cx, cy, INNER_RADIUS, 0, Math.PI * 2);
        cr.setSourceRGBA(0.16, 0.16, 0.18, 0.98);
        cr.fill();

        cr.arc(cx, cy, INNER_RADIUS, 0, Math.PI * 2);
        cr.setSourceRGBA(1.0, 1.0, 1.0, 0.08);
        cr.setLineWidth(1.0);
        cr.stroke();
        cr.restore();

        // Center label text
        const label = tools[highlighted].label || '';
        cr.save();
        cr.selectFontFace('Cantarell', Cairo.FontSlant.NORMAL, Cairo.FontWeight.NORMAL);
        cr.setFontSize(label.length > 9 ? 14 : 16);
        cr.setSourceRGBA(1.0, 1.0, 1.0, 0.96);
        const ext = cr.textExtents(label);
        const xBearing = ext.xBearing ?? ext.x_bearing ?? 0;
        const yBearing = ext.yBearing ?? ext.y_bearing ?? 0;
        cr.moveTo(cx - (ext.width / 2 + xBearing), cy - (ext.height / 2 + yBearing));
        cr.showText(label);
        cr.restore();

        cr.$dispose();
    }

    destroy() {
        if (this._repaintId) {
            this._actor.disconnect(this._repaintId);
            this._repaintId = 0;
        }
        if (this._actor) {
            this._actor.remove_all_transitions();
            this._actor.destroy();
            this._actor = null;
        }
    }
}
