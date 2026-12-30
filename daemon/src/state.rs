use crate::config::{AppProfile, Config, MenuMode, ToolConfig, ToolKind};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModeState {
    /// Normal mode: wheel is hidden; rotating runs the active tool.
    Idle,
    /// BTN_0 was just pressed; waiting to see if it becomes a Hold (open wheel) or short Click.
    PressPending {
        pressed_at: Instant,
        dial_accum: i32,
    },
    /// Radial wheel is visible on screen.
    WheelOpen {
        /// Whether BTN_0 is still physically held down from opening the wheel.
        held_from_open: bool,
        /// Whether the user actually moved the highlighted slot while holding BTN_0.
        rotated_while_held: bool,
        /// Accumulated dial units toward next menu slot step.
        menu_accum: i32,
        /// Last time any knob interaction occurred while the wheel was open.
        last_activity: Instant,
    },
}

#[derive(Debug, Clone)]
pub enum StateEffect {
    /// Broadcast updated wheel UI state.
    BroadcastUi,
    /// Execute a rotation step on the currently active tool.
    RunToolRotate { tool_index: usize, clockwise: bool },
    /// Execute a click action on the currently active tool.
    RunToolClick { tool_index: usize },
    /// Persist active tool index to disk.
    PersistTool(String),
}

pub struct WheelStateMachine {
    pub config: Config,
    pub mode: ModeState,
    pub active_index: usize,
    pub highlighted_index: usize,
    pub tool_accum: i32,
    pub active_app: String,
    pub active_title: String,
}

impl WheelStateMachine {
    pub fn new(config: Config, initial_active_index: usize) -> Self {
        let len = config.tools.len().max(1);
        let idx = initial_active_index.min(len - 1);
        Self {
            config,
            mode: ModeState::Idle,
            active_index: idx,
            highlighted_index: idx,
            tool_accum: 0,
            active_app: String::new(),
            active_title: String::new(),
        }
    }

    pub fn is_wheel_visible(&self) -> bool {
        matches!(self.mode, ModeState::WheelOpen { .. })
    }

    pub fn needs_fast_tick(&self) -> bool {
        matches!(
            self.mode,
            ModeState::PressPending { .. } | ModeState::WheelOpen { .. }
        )
    }

    pub fn matching_app_profile(&self) -> Option<&AppProfile> {
        if self.active_app.is_empty() && self.active_title.is_empty() {
            return None;
        }
        let app_lc = self.active_app.to_lowercase();
        let title_lc = self.active_title.to_lowercase();
        self.config.app_profiles.iter().find(|p| {
            if p.app_match.is_empty() {
                return false;
            }
            let needle = p.app_match.to_lowercase();
            app_lc.contains(&needle) || title_lc.contains(&needle)
        })
    }

    pub fn set_active_app(&mut self, wm_class: String, title: String) -> bool {
        if self.active_app == wm_class && self.active_title == title {
            return false;
        }
        self.active_app = wm_class;
        self.active_title = title;
        true
    }

    pub fn reload_config(&mut self, new_cfg: Config) {
        let prev_id = self
            .config
            .tools
            .get(self.active_index)
            .map(|t| t.id.clone());
        let len = new_cfg.tools.len().max(1);
        let new_idx = prev_id
            .and_then(|id| new_cfg.tools.iter().position(|t| t.id == id))
            .unwrap_or(self.active_index.min(len - 1));
        self.config = new_cfg;
        self.active_index = new_idx;
        self.highlighted_index = new_idx;
        self.tool_accum = 0;
        self.mode = ModeState::Idle;
    }

    pub fn on_button_down(&mut self, now: Instant) -> Vec<StateEffect> {
        let mut effects = Vec::new();
        match self.mode {
            ModeState::Idle => {
                if self.config.behavior.menu_mode == MenuMode::Click
                    || self.config.behavior.hold_threshold_ms == 0
                {
                    self.open_wheel(now, true, 0);
                    effects.push(StateEffect::BroadcastUi);
                } else {
                    self.mode = ModeState::PressPending {
                        pressed_at: now,
                        dial_accum: 0,
                    };
                }
            }
            ModeState::PressPending { .. } => {}
            ModeState::WheelOpen {
                held_from_open: false,
                ..
            } => {
                // Wheel was left open (Click/Toggle/Hybrid style): clicking confirms & closes!
                self.confirm_highlighted(&mut effects);
            }
            ModeState::WheelOpen {
                held_from_open: true,
                ..
            } => {}
        }
        effects
    }

    pub fn on_button_up(&mut self, now: Instant) -> Vec<StateEffect> {
        let mut effects = Vec::new();
        match self.mode {
            ModeState::Idle => {}
            ModeState::PressPending { .. } => {
                // Released before hold threshold -> short click!
                self.mode = ModeState::Idle;
                effects.push(StateEffect::RunToolClick {
                    tool_index: self.active_index,
                });
            }
            ModeState::WheelOpen {
                held_from_open,
                rotated_while_held,
                menu_accum,
                ..
            } => {
                if !held_from_open {
                    return effects;
                }
                match self.config.behavior.menu_mode {
                    MenuMode::Hold => {
                        self.confirm_highlighted(&mut effects);
                    }
                    MenuMode::Toggle | MenuMode::Click => {
                        // Stay open after first press so user can rotate freely, then click again to confirm
                        self.mode = ModeState::WheelOpen {
                            held_from_open: false,
                            rotated_while_held: false,
                            menu_accum: 0,
                            last_activity: now,
                        };
                    }
                    MenuMode::Hybrid => {
                        if rotated_while_held {
                            // User held, rotated to a tool, and released -> confirm immediately!
                            self.confirm_highlighted(&mut effects);
                        } else {
                            // User held until wheel opened and released without rotating -> stay open (Surface Dial style)!
                            self.mode = ModeState::WheelOpen {
                                held_from_open: false,
                                rotated_while_held: false,
                                menu_accum,
                                last_activity: now,
                            };
                        }
                    }
                }
            }
        }
        effects
    }

    pub fn on_dial(&mut self, delta: i32, now: Instant) -> Vec<StateEffect> {
        let mut effects = Vec::new();
        if delta == 0 {
            return effects;
        }

        match self.mode {
            ModeState::Idle => {
                let tool = &self.config.tools[self.active_index];
                let step_threshold = self.effective_tool_threshold(tool).max(1);
                // Reset accumulator on direction reversal for crisp feel
                if (self.tool_accum > 0 && delta < 0) || (self.tool_accum < 0 && delta > 0) {
                    self.tool_accum = 0;
                }
                self.tool_accum += delta;

                while self.tool_accum >= step_threshold {
                    self.tool_accum -= step_threshold;
                    effects.push(StateEffect::RunToolRotate {
                        tool_index: self.active_index,
                        clockwise: true,
                    });
                }
                while self.tool_accum <= -step_threshold {
                    self.tool_accum += step_threshold;
                    effects.push(StateEffect::RunToolRotate {
                        tool_index: self.active_index,
                        clockwise: false,
                    });
                }
            }
            ModeState::PressPending {
                pressed_at,
                mut dial_accum,
            } => {
                dial_accum += delta;
                let threshold = self.config.behavior.menu_step_threshold.max(1);
                if self.config.behavior.open_on_hold_rotate && dial_accum.abs() >= threshold {
                    // User intentionally rotated while holding button -> open wheel right away!
                    self.open_wheel(now, true, dial_accum);
                    self.apply_menu_steps(&mut effects);
                    effects.push(StateEffect::BroadcastUi);
                } else {
                    self.mode = ModeState::PressPending {
                        pressed_at,
                        dial_accum,
                    };
                }
            }
            ModeState::WheelOpen {
                held_from_open,
                rotated_while_held,
                mut menu_accum,
                ..
            } => {
                let effective_delta = if self.config.behavior.invert_menu_rotation {
                    -delta
                } else {
                    delta
                };
                if (menu_accum > 0 && effective_delta < 0)
                    || (menu_accum < 0 && effective_delta > 0)
                {
                    menu_accum = 0;
                }
                menu_accum += effective_delta;
                self.mode = ModeState::WheelOpen {
                    held_from_open,
                    rotated_while_held,
                    menu_accum,
                    last_activity: now,
                };
                if self.apply_menu_steps(&mut effects) {
                    effects.push(StateEffect::BroadcastUi);
                }
            }
        }
        effects
    }

    pub fn tick(&mut self, now: Instant) -> Vec<StateEffect> {
        let mut effects = Vec::new();
        match self.mode {
            ModeState::Idle => {}
            ModeState::PressPending { pressed_at, .. } => {
                let hold_dur = Duration::from_millis(self.config.behavior.hold_threshold_ms);
                if now.duration_since(pressed_at) >= hold_dur {
                    // Discard small accidental press wobble when opening
                    self.open_wheel(now, true, 0);
                    effects.push(StateEffect::BroadcastUi);
                }
            }
            ModeState::WheelOpen {
                held_from_open: false,
                last_activity,
                ..
            } => {
                let timeout = self.config.behavior.menu_idle_timeout_ms;
                if timeout > 0
                    && now.duration_since(last_activity) >= Duration::from_millis(timeout)
                {
                    // Auto-close wheel cleanly (confirming highlighted tool or keeping current)
                    self.confirm_highlighted(&mut effects);
                }
            }
            ModeState::WheelOpen {
                held_from_open: true,
                ..
            } => {}
        }
        effects
    }

    fn open_wheel(&mut self, now: Instant, held_from_open: bool, initial_accum: i32) {
        self.highlighted_index = self.active_index;
        self.tool_accum = 0;
        self.mode = ModeState::WheelOpen {
            held_from_open,
            rotated_while_held: false,
            menu_accum: initial_accum,
            last_activity: now,
        };
    }

    fn apply_menu_steps(&mut self, _effects: &mut Vec<StateEffect>) -> bool {
        let threshold = self.config.behavior.menu_step_threshold.max(1);
        let len = self.config.tools.len();
        if len == 0 {
            return false;
        }

        let ModeState::WheelOpen {
            held_from_open,
            ref mut rotated_while_held,
            ref mut menu_accum,
            ..
        } = self.mode
        else {
            return false;
        };

        let mut moved = false;
        while *menu_accum >= threshold {
            *menu_accum -= threshold;
            self.highlighted_index = (self.highlighted_index + 1) % len;
            moved = true;
        }
        while *menu_accum <= -threshold {
            *menu_accum += threshold;
            self.highlighted_index = (self.highlighted_index + len - 1) % len;
            moved = true;
        }
        if moved && held_from_open {
            *rotated_while_held = true;
        }
        moved
    }

    fn confirm_highlighted(&mut self, effects: &mut Vec<StateEffect>) {
        self.active_index = self.highlighted_index;
        self.tool_accum = 0;
        self.mode = ModeState::Idle;
        if self.config.behavior.persist_active_tool {
            if let Some(tool) = self.config.tools.get(self.active_index) {
                effects.push(StateEffect::PersistTool(tool.id.clone()));
            }
        }
        effects.push(StateEffect::BroadcastUi);
    }

    fn effective_tool_threshold(&self, tool: &ToolConfig) -> i32 {
        if tool.kind == ToolKind::Custom {
            if let Some(prof) = self.matching_app_profile() {
                if let Some(th) = prof.step_threshold {
                    return th;
                }
            }
        }
        tool.step_threshold
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_sm() -> WheelStateMachine {
        WheelStateMachine::new(Config::default(), 0)
    }

    #[test]
    fn short_click_runs_click_action_and_keeps_wheel_closed() {
        let mut sm = test_sm();
        let t0 = Instant::now();
        assert!(sm.on_button_down(t0).is_empty());
        let effects = sm.on_button_up(t0 + Duration::from_millis(120));
        assert!(!sm.is_wheel_visible());
        assert!(matches!(
            effects.as_slice(),
            [StateEffect::RunToolClick { tool_index: 0 }]
        ));
    }

    #[test]
    fn press_wobble_does_not_shift_highlighted_tool() {
        let mut sm = test_sm();
        let t0 = Instant::now();
        sm.on_button_down(t0);
        // Simulate accidental -100 wobble while pressing down (observed on Dareu Flex 75)
        sm.on_dial(-100, t0 + Duration::from_millis(50));
        let eff = sm.tick(t0 + Duration::from_millis(200));
        assert!(sm.is_wheel_visible());
        assert_eq!(sm.highlighted_index, 0);
        assert!(eff.iter().any(|e| matches!(e, StateEffect::BroadcastUi)));
    }

    #[test]
    fn hybrid_hold_rotate_release_confirms_and_closes() {
        let mut sm = test_sm();
        let t0 = Instant::now();
        sm.on_button_down(t0);
        sm.tick(t0 + Duration::from_millis(300));
        assert!(sm.is_wheel_visible());

        // Rotate +400 (1 menu step CW: Volume -> Scroll)
        for i in 1..=4 {
            sm.on_dial(100, t0 + Duration::from_millis(300 + i * 20));
        }
        assert_eq!(sm.highlighted_index, 1);

        // Release confirms Scroll and closes wheel
        sm.on_button_up(t0 + Duration::from_millis(500));
        assert!(!sm.is_wheel_visible());
        assert_eq!(sm.active_index, 1);
    }

    #[test]
    fn hybrid_hold_release_without_rotate_keeps_wheel_open_until_click() {
        let mut sm = test_sm();
        let t0 = Instant::now();
        sm.on_button_down(t0);
        sm.tick(t0 + Duration::from_millis(300));
        assert!(sm.is_wheel_visible());

        // Release without rotating -> stays open (Surface Dial style)
        sm.on_button_up(t0 + Duration::from_millis(350));
        assert!(sm.is_wheel_visible());

        // Rotate freely -> highlights Zoom (index 2)
        for i in 1..=8 {
            sm.on_dial(100, t0 + Duration::from_millis(400 + i * 15));
        }
        assert_eq!(sm.highlighted_index, 2);

        // Short click confirms Zoom and closes
        sm.on_button_down(t0 + Duration::from_millis(700));
        assert!(!sm.is_wheel_visible());
        assert_eq!(sm.active_index, 2);
    }

    #[test]
    fn rotate_while_idle_runs_active_tool_steps() {
        let mut sm = test_sm();
        let t0 = Instant::now();
        // Volume step_threshold is 200 -> 1 tick (+100) does nothing, 2nd tick (+100) triggers CW
        assert!(sm.on_dial(100, t0).is_empty());
        let eff = sm.on_dial(100, t0 + Duration::from_millis(20));
        assert!(matches!(
            eff.as_slice(),
            [StateEffect::RunToolRotate {
                tool_index: 0,
                clockwise: true
            }]
        ));
    }

    #[test]
    fn click_mode_press_rotate_press_selects_and_closes() {
        let mut cfg = Config::default();
        cfg.behavior.menu_mode = MenuMode::Click;
        let mut sm = WheelStateMachine::new(cfg, 0);
        let t0 = Instant::now();

        // 1st click down -> opens wheel immediately
        let eff = sm.on_button_down(t0);
        assert!(sm.is_wheel_visible());
        assert!(eff.iter().any(|e| matches!(e, StateEffect::BroadcastUi)));

        // 1st click up -> stays open
        sm.on_button_up(t0 + Duration::from_millis(80));
        assert!(sm.is_wheel_visible());

        // Rotate freely -> highlights Undo (index 3)
        for i in 1..=12 {
            sm.on_dial(100, t0 + Duration::from_millis(100 + i * 15));
        }
        assert_eq!(sm.highlighted_index, 3);

        // 2nd click down -> confirms Undo & closes wheel
        sm.on_button_down(t0 + Duration::from_millis(400));
        assert!(!sm.is_wheel_visible());
        assert_eq!(sm.active_index, 3);

        // 2nd click up -> ignored cleanly
        assert!(sm.on_button_up(t0 + Duration::from_millis(460)).is_empty());
        assert!(!sm.is_wheel_visible());
    }

    #[test]
    fn app_profile_matches_browser_tab_title_for_web_apps() {
        let mut cfg = Config::default();
        cfg.app_profiles.push(AppProfile {
            app_match: "figma".into(),
            label: Some("Figma".into()),
            step_threshold: Some(200),
            cw_keys: vec!["RIGHTBRACE".into()],
            ccw_keys: vec!["LEFTBRACE".into()],
            click_keys: vec!["LEFTSHIFT".into(), "1".into()],
        });
        let mut sm = WheelStateMachine::new(cfg, 0);
        sm.set_active_app(
            "firefox".into(),
            "Design System – Figma — Mozilla Firefox".into(),
        );
        let prof = sm.matching_app_profile().expect("should match Figma tab");
        assert_eq!(prof.label.as_deref(), Some("Figma"));

        // Switching to another tab clears the Figma profile
        sm.set_active_app("firefox".into(), "GitHub — Mozilla Firefox".into());
        assert!(sm.matching_app_profile().is_none());
    }
}
