use crate::config::{AppProfile, ToolConfig, ToolKind};
use evdev::uinput::{VirtualDevice, VirtualDeviceBuilder};
use evdev::{AttributeSet, EventType, InputEvent, Key, RelativeAxisType};
use std::io;
use std::process::Command;
use std::thread;
use std::time::Duration;

pub struct ActionExecutor {
    kbd: VirtualDevice,
    mouse: VirtualDevice,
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

        // Give udev / Mutter a brief moment to attach to the new virtual devices.
        thread::sleep(Duration::from_millis(120));

        Ok(Self { kbd, mouse })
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
                if method == "keys" {
                    let key = if dir_cw {
                        Key::KEY_EQUAL
                    } else {
                        Key::KEY_MINUS
                    };
                    self.tap_chord(&[Key::KEY_LEFTCTRL, key]);
                } else {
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
