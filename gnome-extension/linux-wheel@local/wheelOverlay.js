import Clutter from 'gi://Clutter';
import St from 'gi://St';
import Cairo from 'gi://cairo';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import { WHEEL_SIZE, drawWheel } from './wheelRenderer.js';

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

        cr.setOperator(Cairo.Operator.CLEAR);
        cr.paint();
        cr.setOperator(Cairo.Operator.OVER);

        drawWheel(cr, w, h, this._state);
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
