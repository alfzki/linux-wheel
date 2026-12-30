use crate::config::{AppProfile, ToolConfig, ToolKind};
use evdev::uinput::{VirtualDevice, VirtualDeviceBuilder};
use evdev::{
    AbsInfo, AbsoluteAxisType, AttributeSet, EventType, InputEvent, Key, PropType,
    RelativeAxisType, UinputAbsSetup,
};
use std::io;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

const TP_WIDTH: i32 = 5600; // 140mm @ 40 units/mm
const TP_HEIGHT: i32 = 4000; // 100mm @ 40 units/mm
const TP_CENTER_X: i32 = TP_WIDTH / 2;
const TP_CENTER_Y: i32 = TP_HEIGHT / 2;
const TP_MIN_SEP: i32 = 260;
const TP_MAX_SEP: i32 = 2540;
const PINCH_FRAME_MS: u64 = 8; // ~125 Hz smooth gesture updates
const PINCH_IDLE_RELEASE_MS: u64 = 320;

pub struct ActionExecutor {
    kbd: VirtualDevice,
    mouse: VirtualDevice,
    touchpad: VirtualDevice,
    pinch_active: bool,
    pinch_sep: i32,
    pinch_target_sep: i32,
    pinch_tracking_id: i32,
    pinch_started_at: Option<Instant>,
    last_pinch_input: Option<Instant>,
    last_pinch_emit: Option<Instant>,
}

impl ActionExecutor {
    pub fn new() -> io::Result<Self> {
        let mut keys = AttributeSet::<Key>::new();
        // Register standard keyboard, media, and brightness keys so udev/libinput classifies this as a full keyboard.
        for code in 1..=248u16 {
            keys.insert(Key::new(code));
        }

        let kbd = VirtualDeviceBuilder::new()?
            .name("linux-wheel-keyboard")
            .with_keys(&keys)?
            .build()?;

        let mut mouse_btns = AttributeSet::<Key>::new();
        mouse_btns.insert(Key::BTN_LEFT);
        mouse_btns.insert(Key::BTN_RIGHT);
        mouse_btns.insert(Key::BTN_MIDDLE);

        let mut rel_axes = AttributeSet::<RelativeAxisType>::new();
        rel_axes.insert(RelativeAxisType::REL_X);
        rel_axes.insert(RelativeAxisType::REL_Y);
        rel_axes.insert(RelativeAxisType::REL_WHEEL);
        rel_axes.insert(RelativeAxisType::REL_WHEEL_HI_RES);

        let mouse = VirtualDeviceBuilder::new()?
            .name("linux-wheel-mouse")
            .with_keys(&mouse_btns)?
            .with_relative_axes(&rel_axes)?
            .build()?;

        // Virtual multitouch touchpad (100mm x 70mm @ 40 units/mm) for native Wayland/libinput pinch-to-zoom gestures.
        let mut tp_props = AttributeSet::<PropType>::new();
        tp_props.insert(PropType::POINTER);
        tp_props.insert(PropType::BUTTONPAD);

        let mut tp_keys = AttributeSet::<Key>::new();
        tp_keys.insert(Key::BTN_LEFT);
        tp_keys.insert(Key::BTN_TOUCH);
        tp_keys.insert(Key::BTN_TOOL_FINGER);
        tp_keys.insert(Key::BTN_TOOL_DOUBLETAP);

        let touchpad = VirtualDeviceBuilder::new()?
            .name("linux-wheel-touchpad")
            .with_properties(&tp_props)?
            .with_keys(&tp_keys)?
            .with_absolute_axis(&UinputAbsSetup::new(
                AbsoluteAxisType::ABS_X,
                AbsInfo::new(0, 0, TP_WIDTH, 0, 0, 40),
            ))?
            .with_absolute_axis(&UinputAbsSetup::new(
                AbsoluteAxisType::ABS_Y,
                AbsInfo::new(0, 0, TP_HEIGHT, 0, 0, 40),
            ))?
            .with_absolute_axis(&UinputAbsSetup::new(
                AbsoluteAxisType::ABS_MT_SLOT,
                AbsInfo::new(0, 0, 1, 0, 0, 0),
            ))?
            .with_absolute_axis(&UinputAbsSetup::new(
                AbsoluteAxisType::ABS_MT_TRACKING_ID,
                AbsInfo::new(0, 0, 65535, 0, 0, 0),
            ))?
            .with_absolute_axis(&UinputAbsSetup::new(
                AbsoluteAxisType::ABS_MT_POSITION_X,
                AbsInfo::new(0, 0, TP_WIDTH, 0, 0, 40),
            ))?
            .with_absolute_axis(&UinputAbsSetup::new(
                AbsoluteAxisType::ABS_MT_POSITION_Y,
                AbsInfo::new(0, 0, TP_HEIGHT, 0, 0, 40),
            ))?
            .build()?;

        // Give udev / Mutter a brief moment to attach to the new virtual devices.
        thread::sleep(Duration::from_millis(120));

        Ok(Self {
            kbd,
            mouse,
            touchpad,
            pinch_active: false,
            pinch_sep: 700,
            pinch_target_sep: 700,
            pinch_tracking_id: 1,
            pinch_started_at: None,
            last_pinch_input: None,
            last_pinch_emit: None,
        })
    }

    pub fn is_pinch_active(&self) -> bool {
        self.pinch_active
    }

    /// Non-blocking ~125 Hz smooth pinch interpolator called from the main poll loop.
    pub fn tick(&mut self, now: Instant) {
        if !self.pinch_active {
            return;
        }

        // Wait a short beat after finger touch-down so libinput gets distinct timestamps.
        if let Some(started) = self.pinch_started_at {
            if now.duration_since(started) < Duration::from_millis(10) {
                return;
            }
        }

        if let Some(last_emit) = self.last_pinch_emit {
            if now.duration_since(last_emit) < Duration::from_millis(PINCH_FRAME_MS) {
                return;
            }
        }

        let diff = self.pinch_target_sep - self.pinch_sep;
        if diff != 0 {
            let step = if diff.abs() <= 6 {
                diff
            } else {
                let eased = (diff as f32 * 0.28).round() as i32;
                if eased == 0 {
                    diff.signum() * 3
                } else {
                    eased
                }
            };
            let next_sep = (self.pinch_sep + step).clamp(TP_MIN_SEP, TP_MAX_SEP);
            self.emit_pinch_positions(next_sep);
            self.pinch_sep = next_sep;
            self.last_pinch_emit = Some(now);
        } else if let Some(last_in) = self.last_pinch_input {
            if now.duration_since(last_in) >= Duration::from_millis(PINCH_IDLE_RELEASE_MS) {
                self.end_pinch();
            }
        }
    }

    pub fn end_pinch(&mut self) {
        if !self.pinch_active {
            return;
        }
        let _ = self.touchpad.emit(&[
            InputEvent::new(EventType::ABSOLUTE, AbsoluteAxisType::ABS_MT_SLOT.0, 0),
            InputEvent::new(
                EventType::ABSOLUTE,
                AbsoluteAxisType::ABS_MT_TRACKING_ID.0,
                -1,
            ),
            InputEvent::new(EventType::ABSOLUTE, AbsoluteAxisType::ABS_MT_SLOT.0, 1),
            InputEvent::new(
                EventType::ABSOLUTE,
                AbsoluteAxisType::ABS_MT_TRACKING_ID.0,
                -1,
            ),
            InputEvent::new(EventType::KEY, Key::BTN_TOUCH.code(), 0),
            InputEvent::new(EventType::KEY, Key::BTN_TOOL_DOUBLETAP.code(), 0),
        ]);
        self.pinch_active = false;
        self.pinch_started_at = None;
        self.last_pinch_input = None;
        self.last_pinch_emit = None;
    }

    pub fn perform_rotate(
        &mut self,
        tool: &ToolConfig,
        clockwise: bool,
        app_profile: Option<&AppProfile>,
    ) {
        let dir_cw = if tool.invert { !clockwise } else { clockwise };

        match tool.kind {
            ToolKind::Volume => {
                let method = tool.method.as_deref().unwrap_or("uinput");
                if method == "wpctl" {
                    let arg = if dir_cw { "5%+" } else { "5%-" };
                    let _ = Command::new("wpctl")
                        .args(["set-volume", "@DEFAULT_AUDIO_SINK@", arg])
                        .status();
                } else {
                    let key = if dir_cw {
                        Key::KEY_VOLUMEUP
                    } else {
                        Key::KEY_VOLUMEDOWN
                    };
                    self.tap_chord(&[key]);
                }
            }
            ToolKind::Scroll => {
                // In Linux/Windows: CW scrolls down (negative REL_WHEEL), CCW scrolls up (positive REL_WHEEL).
                let amount = tool.scroll_amount.max(1);
                let delta = if dir_cw { -amount } else { amount };
                self.emit_scroll(delta);
            }
            ToolKind::Zoom => {
                let method = tool.method.as_deref().unwrap_or("scroll");
                if method == "pinch" {
                    self.pinch_zoom(dir_cw, tool.scroll_amount.max(1));
                } else if method == "keys" {
                    self.end_pinch();
                    let key = if dir_cw {
                        Key::KEY_EQUAL
                    } else {
                        Key::KEY_MINUS
                    };
                    self.tap_chord(&[Key::KEY_LEFTCTRL, key]);
                } else {
                    self.end_pinch();
                    // Ctrl + Scroll: CW = zoom in (scroll up = +1), CCW = zoom out (scroll down = -1)
                    let amount = tool.scroll_amount.max(1);
                    let delta = if dir_cw { amount } else { -amount };
                    self.ctrl_scroll(delta);
                }
            }
            ToolKind::Undo => {
                // CCW = Undo (Ctrl+Z), CW = Redo (Ctrl+Shift+Z)
                if dir_cw {
                    self.tap_chord(&[Key::KEY_LEFTCTRL, Key::KEY_LEFTSHIFT, Key::KEY_Z]);
                } else {
                    self.tap_chord(&[Key::KEY_LEFTCTRL, Key::KEY_Z]);
                }
            }
            ToolKind::Brightness => {
                let method = tool.method.as_deref().unwrap_or("uinput");
                if method == "dbus" {
                    let fn_name = if dir_cw { "StepUp" } else { "StepDown" };
                    let _ = Command::new("gdbus")
                        .args([
                            "call",
                            "--session",
                            "--dest",
                            "org.gnome.SettingsDaemon.Power",
                            "--object-path",
                            "/org/gnome/SettingsDaemon/Power",
                            "--method",
                            &format!("org.gnome.SettingsDaemon.Power.Screen.{fn_name}"),
                        ])
                        .status();
                } else {
                    let key = if dir_cw {
                        Key::KEY_BRIGHTNESSUP
                    } else {
                        Key::KEY_BRIGHTNESSDOWN
                    };
                    self.tap_chord(&[key]);
                }
            }
            ToolKind::Custom => {
                let key_names = if let Some(prof) = app_profile {
                    if dir_cw && !prof.cw_keys.is_empty() {
                        &prof.cw_keys
                    } else if !dir_cw && !prof.ccw_keys.is_empty() {
                        &prof.ccw_keys
                    } else if dir_cw {
                        &tool.cw_keys
                    } else {
                        &tool.ccw_keys
                    }
                } else if dir_cw {
                    &tool.cw_keys
                } else {
                    &tool.ccw_keys
                };

                let keys = parse_key_list(key_names);
                if !keys.is_empty() {
                    self.tap_chord(&keys);
                }
            }
        }
    }

    pub fn perform_click(&mut self, tool: &ToolConfig, app_profile: Option<&AppProfile>) {
        self.end_pinch();
        // Explicit click override takes precedence
        if tool.kind == ToolKind::Custom {
            let names = app_profile
                .filter(|p| !p.click_keys.is_empty())
                .map(|p| &p.click_keys)
                .unwrap_or(&tool.click_keys);
            let keys = parse_key_list(names);
            if !keys.is_empty() {
                self.tap_chord(&keys);
            }
            return;
        }

        if !tool.click_keys.is_empty() {
            let keys = parse_key_list(&tool.click_keys);
            if !keys.is_empty() {
                self.tap_chord(&keys);
            }
            return;
        }

        match tool.kind {
            ToolKind::Volume => {
                let method = tool.method.as_deref().unwrap_or("uinput");
                if method == "wpctl" {
                    let _ = Command::new("wpctl")
                        .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
                        .status();
                } else {
                    self.tap_chord(&[Key::KEY_MUTE]);
                }
            }
            ToolKind::Zoom => {
                // Reset zoom (Ctrl + 0)
                self.tap_chord(&[Key::KEY_LEFTCTRL, Key::KEY_0]);
            }
            ToolKind::Undo => {
                // Single undo click
                self.tap_chord(&[Key::KEY_LEFTCTRL, Key::KEY_Z]);
            }
            ToolKind::Scroll | ToolKind::Brightness | ToolKind::Custom => {}
        }
    }

    fn emit_scroll(&mut self, ticks: i32) {
        let hi_res = ticks * 120;
        let _ = self.mouse.emit(&[
            InputEvent::new(EventType::RELATIVE, RelativeAxisType::REL_WHEEL.0, ticks),
            InputEvent::new(
                EventType::RELATIVE,
                RelativeAxisType::REL_WHEEL_HI_RES.0,
                hi_res,
            ),
        ]);
    }

    fn ctrl_scroll(&mut self, ticks: i32) {
        let _ = self
            .kbd
            .emit(&[InputEvent::new(EventType::KEY, Key::KEY_LEFTCTRL.code(), 1)]);
        thread::sleep(Duration::from_millis(6));
        self.emit_scroll(ticks);
        thread::sleep(Duration::from_millis(8));
        let _ = self
            .kbd
            .emit(&[InputEvent::new(EventType::KEY, Key::KEY_LEFTCTRL.code(), 0)]);
    }

    fn pinch_zoom(&mut self, zoom_in: bool, strength: i32) {
        let now = Instant::now();
        let step = (strength * 75).clamp(35, 260);
        let delta = if zoom_in { step } else { -step };

        // If already pinching and next target would hit touchpad bounds, lift & re-center seamlessly.
        if self.pinch_active {
            let next = self.pinch_target_sep + delta;
            if !(TP_MIN_SEP..=TP_MAX_SEP).contains(&next) {
                self.end_pinch();
                thread::sleep(Duration::from_millis(10));
            }
        }

        if !self.pinch_active {
            let initial_sep = if zoom_in { 700 } else { 2100 };
            self.begin_pinch(initial_sep, now);
            // Include extra initial displacement so libinput crosses its ~2.4mm pinch threshold smoothly.
            let prime_delta = if zoom_in { step + 95 } else { -(step + 95) };
            self.pinch_target_sep = (self.pinch_sep + prime_delta).clamp(TP_MIN_SEP, TP_MAX_SEP);
        } else {
            self.pinch_target_sep = (self.pinch_target_sep + delta).clamp(TP_MIN_SEP, TP_MAX_SEP);
        }
        self.last_pinch_input = Some(now);
    }

    fn begin_pinch(&mut self, initial_sep: i32, now: Instant) {
        self.pinch_sep = initial_sep.clamp(TP_MIN_SEP, TP_MAX_SEP);
        self.pinch_target_sep = self.pinch_sep;
        let id0 = self.pinch_tracking_id;
        let id1 = self.pinch_tracking_id + 1;
        self.pinch_tracking_id = if self.pinch_tracking_id >= 60000 {
            1
        } else {
            self.pinch_tracking_id + 2
        };

        let x0 = TP_CENTER_X - self.pinch_sep;
        let x1 = TP_CENTER_X + self.pinch_sep;

        let _ = self.touchpad.emit(&[
            InputEvent::new(EventType::ABSOLUTE, AbsoluteAxisType::ABS_MT_SLOT.0, 0),
            InputEvent::new(
                EventType::ABSOLUTE,
                AbsoluteAxisType::ABS_MT_TRACKING_ID.0,
                id0,
            ),
            InputEvent::new(
                EventType::ABSOLUTE,
                AbsoluteAxisType::ABS_MT_POSITION_X.0,
                x0,
            ),
            InputEvent::new(
                EventType::ABSOLUTE,
                AbsoluteAxisType::ABS_MT_POSITION_Y.0,
                TP_CENTER_Y,
            ),
            InputEvent::new(EventType::ABSOLUTE, AbsoluteAxisType::ABS_MT_SLOT.0, 1),
            InputEvent::new(
                EventType::ABSOLUTE,
                AbsoluteAxisType::ABS_MT_TRACKING_ID.0,
                id1,
            ),
            InputEvent::new(
                EventType::ABSOLUTE,
                AbsoluteAxisType::ABS_MT_POSITION_X.0,
                x1,
            ),
            InputEvent::new(
                EventType::ABSOLUTE,
                AbsoluteAxisType::ABS_MT_POSITION_Y.0,
                TP_CENTER_Y,
            ),
            InputEvent::new(EventType::ABSOLUTE, AbsoluteAxisType::ABS_X.0, x0),
            InputEvent::new(EventType::ABSOLUTE, AbsoluteAxisType::ABS_Y.0, TP_CENTER_Y),
            InputEvent::new(EventType::KEY, Key::BTN_TOUCH.code(), 1),
            InputEvent::new(EventType::KEY, Key::BTN_TOOL_DOUBLETAP.code(), 1),
        ]);
        self.pinch_active = true;
        self.pinch_started_at = Some(now);
        self.last_pinch_emit = None;
    }

    fn emit_pinch_positions(&mut self, sep: i32) {
        let x0 = TP_CENTER_X - sep;
        let x1 = TP_CENTER_X + sep;
        let _ = self.touchpad.emit(&[
            InputEvent::new(EventType::ABSOLUTE, AbsoluteAxisType::ABS_MT_SLOT.0, 0),
            InputEvent::new(
                EventType::ABSOLUTE,
                AbsoluteAxisType::ABS_MT_POSITION_X.0,
                x0,
            ),
            InputEvent::new(EventType::ABSOLUTE, AbsoluteAxisType::ABS_MT_SLOT.0, 1),
            InputEvent::new(
                EventType::ABSOLUTE,
                AbsoluteAxisType::ABS_MT_POSITION_X.0,
                x1,
            ),
            InputEvent::new(EventType::ABSOLUTE, AbsoluteAxisType::ABS_X.0, x0),
        ]);
    }

    fn tap_chord(&mut self, keys: &[Key]) {
        for &k in keys {
            let _ = self
                .kbd
                .emit(&[InputEvent::new(EventType::KEY, k.code(), 1)]);
            thread::sleep(Duration::from_millis(4));
        }
        thread::sleep(Duration::from_millis(8));
        for &k in keys.iter().rev() {
            let _ = self
                .kbd
                .emit(&[InputEvent::new(EventType::KEY, k.code(), 0)]);
            thread::sleep(Duration::from_millis(4));
        }
    }
}

pub fn parse_key_list(names: &[String]) -> Vec<Key> {
    names
        .iter()
        .filter_map(|name| parse_key_name(name))
        .collect()
}

pub fn parse_key_name(raw: &str) -> Option<Key> {
    let norm = raw.trim().to_ascii_uppercase();
    let norm = norm.strip_prefix("KEY_").unwrap_or(&norm);

    let key = match norm {
        "CTRL" | "CONTROL" | "LCTRL" | "LEFTCTRL" => Key::KEY_LEFTCTRL,
        "RCTRL" | "RIGHTCTRL" => Key::KEY_RIGHTCTRL,
        "SHIFT" | "LSHIFT" | "LEFTSHIFT" => Key::KEY_LEFTSHIFT,
        "RSHIFT" | "RIGHTSHIFT" => Key::KEY_RIGHTSHIFT,
        "ALT" | "LALT" | "LEFTALT" => Key::KEY_LEFTALT,
        "RALT" | "RIGHTALT" => Key::KEY_RIGHTALT,
        "SUPER" | "META" | "WIN" | "LEFTMETA" => Key::KEY_LEFTMETA,
        "RIGHTMETA" => Key::KEY_RIGHTMETA,

        "TAB" => Key::KEY_TAB,
        "ENTER" | "RETURN" => Key::KEY_ENTER,
        "ESC" | "ESCAPE" => Key::KEY_ESC,
        "SPACE" => Key::KEY_SPACE,
        "BACKSPACE" => Key::KEY_BACKSPACE,
        "DELETE" | "DEL" => Key::KEY_DELETE,
        "INSERT" => Key::KEY_INSERT,
        "HOME" => Key::KEY_HOME,
        "END" => Key::KEY_END,
        "PAGEUP" | "PGUP" => Key::KEY_PAGEUP,
        "PAGEDOWN" | "PGDN" => Key::KEY_PAGEDOWN,
        "UP" => Key::KEY_UP,
        "DOWN" => Key::KEY_DOWN,
        "LEFT" => Key::KEY_LEFT,
        "RIGHT" => Key::KEY_RIGHT,

        "MINUS" | "-" => Key::KEY_MINUS,
        "EQUAL" | "PLUS" | "=" | "+" => Key::KEY_EQUAL,
        "LEFTBRACE" | "[" => Key::KEY_LEFTBRACE,
        "RIGHTBRACE" | "]" => Key::KEY_RIGHTBRACE,
        "COMMA" | "," => Key::KEY_COMMA,
        "DOT" | "PERIOD" | "." => Key::KEY_DOT,
        "SLASH" | "/" => Key::KEY_SLASH,
        "BACKSLASH" | "\\" => Key::KEY_BACKSLASH,
        "SEMICOLON" | ";" => Key::KEY_SEMICOLON,
        "GRAVE" | "`" => Key::KEY_GRAVE,

        "0" => Key::KEY_0,
        "1" => Key::KEY_1,
        "2" => Key::KEY_2,
        "3" => Key::KEY_3,
        "4" => Key::KEY_4,
        "5" => Key::KEY_5,
        "6" => Key::KEY_6,
        "7" => Key::KEY_7,
        "8" => Key::KEY_8,
        "9" => Key::KEY_9,

        "A" => Key::KEY_A,
        "B" => Key::KEY_B,
        "C" => Key::KEY_C,
        "D" => Key::KEY_D,
        "E" => Key::KEY_E,
        "F" => Key::KEY_F,
        "G" => Key::KEY_G,
        "H" => Key::KEY_H,
        "I" => Key::KEY_I,
        "J" => Key::KEY_J,
        "K" => Key::KEY_K,
        "L" => Key::KEY_L,
        "M" => Key::KEY_M,
        "N" => Key::KEY_N,
        "O" => Key::KEY_O,
        "P" => Key::KEY_P,
        "Q" => Key::KEY_Q,
        "R" => Key::KEY_R,
        "S" => Key::KEY_S,
        "T" => Key::KEY_T,
        "U" => Key::KEY_U,
        "V" => Key::KEY_V,
        "W" => Key::KEY_W,
        "X" => Key::KEY_X,
        "Y" => Key::KEY_Y,
        "Z" => Key::KEY_Z,

        "F1" => Key::KEY_F1,
        "F2" => Key::KEY_F2,
        "F3" => Key::KEY_F3,
        "F4" => Key::KEY_F4,
        "F5" => Key::KEY_F5,
        "F6" => Key::KEY_F6,
        "F7" => Key::KEY_F7,
        "F8" => Key::KEY_F8,
        "F9" => Key::KEY_F9,
        "F10" => Key::KEY_F10,
        "F11" => Key::KEY_F11,
        "F12" => Key::KEY_F12,

        "VOLUMEUP" => Key::KEY_VOLUMEUP,
        "VOLUMEDOWN" => Key::KEY_VOLUMEDOWN,
        "MUTE" => Key::KEY_MUTE,
        "PLAYPAUSE" => Key::KEY_PLAYPAUSE,
        "NEXTSONG" => Key::KEY_NEXTSONG,
        "PREVIOUSSONG" => Key::KEY_PREVIOUSSONG,
        "STOPCD" => Key::KEY_STOPCD,
        "BRIGHTNESSUP" => Key::KEY_BRIGHTNESSUP,
        "BRIGHTNESSDOWN" => Key::KEY_BRIGHTNESSDOWN,
        _ => {
            eprintln!("[actions] Unknown key name in config: '{raw}'");
            return None;
        }
    };
    Some(key)
}
