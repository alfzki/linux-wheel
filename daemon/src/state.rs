use crate::config::{AppProfile, Config, MenuMode, ToolConfig};
use std::collections::HashMap;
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
        /// Whether the user moved the highlighted slot at all since the wheel opened.
        has_rotated: bool,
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
    /// Persist active tool index to disk (global default profile).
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
    /// Remembers last active tool index per profile key ("" = global default, otherwise app_match).
    profile_active_indices: HashMap<String, usize>,
}

impl WheelStateMachine {
    pub fn new(mut config: Config, initial_active_index: usize) -> Self {
        config.normalize();
        let len = config.tools.len().max(1);
        let idx = initial_active_index.min(len - 1);
        let mut profile_active_indices = HashMap::new();
        profile_active_indices.insert(String::new(), idx);
        Self {
            config,
            mode: ModeState::Idle,
            active_index: idx,
            highlighted_index: idx,
            tool_accum: 0,
            active_app: String::new(),
            active_title: String::new(),
            profile_active_indices,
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
            if p.app_match.trim().is_empty() {
                return false;
            }
            let needle = p.app_match.trim().to_lowercase();
            app_lc.contains(&needle) || title_lc.contains(&needle)
        })
    }

    pub fn active_profile_key(&self) -> String {
        self.matching_app_profile()
            .map(|p| p.app_match.trim().to_lowercase())
            .unwrap_or_default()
    }

    /// Returns the resolved tool list for the currently focused app (or global defaults).
    pub fn effective_tools(&self) -> Vec<ToolConfig> {
        match self.matching_app_profile() {
            Some(prof) => prof.resolve_tools(&self.config.tools),
            None => self.config.tools.clone(),
        }
    }

    pub fn set_active_app(&mut self, wm_class: String, title: String) -> bool {
        if self.active_app == wm_class && self.active_title == title {
            return false;
        }
        let prev_key = self.active_profile_key();
        self.profile_active_indices
            .insert(prev_key.clone(), self.active_index);

        self.active_app = wm_class;
        self.active_title = title;

        let new_key = self.active_profile_key();
        let new_len = self.effective_tools().len().max(1);

        if new_key != prev_key {
            let restored = self
                .profile_active_indices
                .get(&new_key)
                .copied()
                .unwrap_or(self.active_index);
            self.active_index = restored.min(new_len - 1);
            self.highlighted_index = self.active_index;
            self.tool_accum = 0;
        } else {
            self.active_index = self.active_index.min(new_len - 1);
            self.highlighted_index = self.highlighted_index.min(new_len - 1);
        }
        true
    }

    pub fn reload_config(&mut self, mut new_cfg: Config) {
        new_cfg.normalize();
        let prev_tools = self.effective_tools();
        let prev_id = prev_tools.get(self.active_index).map(|t| t.id.clone());

        self.config = new_cfg;
        let new_tools = self.effective_tools();
        let len = new_tools.len().max(1);
        let new_idx = prev_id
            .and_then(|id| new_tools.iter().position(|t| t.id == id))
            .unwrap_or(self.active_index.min(len - 1));

        self.active_index = new_idx;
        self.highlighted_index = new_idx;
        self.tool_accum = 0;
        self.mode = ModeState::Idle;

        let key = self.active_profile_key();
        self.profile_active_indices.insert(key, new_idx);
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
                has_rotated,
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
                            has_rotated,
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
                                has_rotated,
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
                let tools = self.effective_tools();
                let Some(tool) = tools.get(self.active_index) else {
                    return effects;
                };
                let step_threshold = tool.step_threshold.max(1);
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
                has_rotated,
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
                    has_rotated,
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

    /// Called when the sibling hardware keyboard emits a physical volume/mute event
    /// (proving the user released Fn while the wheel was still open or pending).
    /// Option 1 smart behavior: confirm if the user already rotated to a tool, otherwise cancel cleanly.
    pub fn on_fn_released(&mut self) -> Vec<StateEffect> {
        let mut effects = Vec::new();
        match self.mode {
            ModeState::Idle => {}
            ModeState::PressPending { .. } => {
                self.mode = ModeState::Idle;
                self.tool_accum = 0;
            }
            ModeState::WheelOpen { has_rotated, .. } => {
                if has_rotated {
                    self.confirm_highlighted(&mut effects);
                } else {
                    self.cancel_wheel(&mut effects);
                }
            }
        }
        effects
    }

    /// Called when Esc is pressed while the wheel is open: always cancel without changing tool.
    pub fn on_cancel(&mut self) -> Vec<StateEffect> {
        let mut effects = Vec::new();
        match self.mode {
            ModeState::Idle => {}
            ModeState::PressPending { .. } => {
                self.mode = ModeState::Idle;
                self.tool_accum = 0;
            }
            ModeState::WheelOpen { .. } => {
                self.cancel_wheel(&mut effects);
            }
        }
        effects
    }

    /// Simulated input handler (for testing overlays & profiles without physical knob hardware).
    pub fn on_simulate(
        &mut self,
        action: &str,
        delta: Option<i32>,
        now: Instant,
    ) -> Vec<StateEffect> {
        let mut effects = Vec::new();
        match action.trim().to_ascii_lowercase().as_str() {
            "open" => {
                self.open_wheel(now, false, 0);
                effects.push(StateEffect::BroadcastUi);
            }
            "close" | "confirm" => {
                if self.is_wheel_visible() {
                    self.confirm_highlighted(&mut effects);
                }
            }
            "cancel" => {
                effects.extend(self.on_cancel());
            }
            "next" => {
                let step = if self.is_wheel_visible() {
                    self.config.behavior.menu_step_threshold.max(1)
                } else {
                    self.effective_tools()
                        .get(self.active_index)
                        .map(|t| t.step_threshold.max(1))
                        .unwrap_or(200)
                };
                effects.extend(self.on_dial(step, now));
            }
            "prev" => {
                let step = if self.is_wheel_visible() {
                    self.config.behavior.menu_step_threshold.max(1)
                } else {
                    self.effective_tools()
                        .get(self.active_index)
                        .map(|t| t.step_threshold.max(1))
                        .unwrap_or(200)
                };
                effects.extend(self.on_dial(-step, now));
            }
            "click" => {
                if self.is_wheel_visible() {
                    self.confirm_highlighted(&mut effects);
                } else {
                    effects.push(StateEffect::RunToolClick {
                        tool_index: self.active_index,
                    });
                }
            }
            "rotate" => {
                if let Some(d) = delta {
                    effects.extend(self.on_dial(d, now));
                }
            }
            _ => {}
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
                held_from_open,
                has_rotated,
                last_activity,
                ..
            } => {
                let base_timeout = self.config.behavior.menu_idle_timeout_ms;
                if base_timeout > 0 {
                    // Also apply a failsafe timeout while held_from_open == true so the wheel can
                    // never get stuck forever if keyboard firmware drops BTN_0=0 on early Fn release.
                    let timeout = if held_from_open {
                        base_timeout.max(3000)
                    } else {
                        base_timeout
                    };
                    if now.duration_since(last_activity) >= Duration::from_millis(timeout) {
                        if has_rotated {
                            self.confirm_highlighted(&mut effects);
                        } else {
                            self.cancel_wheel(&mut effects);
                        }
                    }
                }
            }
        }
        effects
    }

    fn open_wheel(&mut self, now: Instant, held_from_open: bool, initial_accum: i32) {
        let len = self.effective_tools().len().max(1);
        self.active_index = self.active_index.min(len - 1);
        self.highlighted_index = self.active_index;
        self.tool_accum = 0;
        self.mode = ModeState::WheelOpen {
            held_from_open,
            rotated_while_held: false,
            has_rotated: false,
            menu_accum: initial_accum,
            last_activity: now,
        };
    }

    fn apply_menu_steps(&mut self, _effects: &mut Vec<StateEffect>) -> bool {
        let threshold = self.config.behavior.menu_step_threshold.max(1);
        let len = self.effective_tools().len();
        if len == 0 {
            return false;
        }

        let ModeState::WheelOpen {
            held_from_open,
            ref mut rotated_while_held,
            ref mut has_rotated,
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
        if moved {
            *has_rotated = true;
            if held_from_open {
                *rotated_while_held = true;
            }
        }
        moved
    }

    fn cancel_wheel(&mut self, effects: &mut Vec<StateEffect>) {
        self.highlighted_index = self.active_index;
        self.tool_accum = 0;
        self.mode = ModeState::Idle;
        effects.push(StateEffect::BroadcastUi);
    }

    fn confirm_highlighted(&mut self, effects: &mut Vec<StateEffect>) {
        let tools = self.effective_tools();
        let len = tools.len().max(1);
        self.active_index = self.highlighted_index.min(len - 1);
        self.tool_accum = 0;
        self.mode = ModeState::Idle;

        let profile_key = self.active_profile_key();
        self.profile_active_indices
            .insert(profile_key.clone(), self.active_index);

        if self.config.behavior.persist_active_tool && profile_key.is_empty() {
            if let Some(tool) = tools.get(self.active_index) {
                effects.push(StateEffect::PersistTool(tool.id.clone()));
            }
        }
        effects.push(StateEffect::BroadcastUi);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{SlotOverride, ToolKind};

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

        for i in 1..=4 {
            sm.on_dial(100, t0 + Duration::from_millis(300 + i * 20));
        }
        assert_eq!(sm.highlighted_index, 1);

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

        sm.on_button_up(t0 + Duration::from_millis(350));
        assert!(sm.is_wheel_visible());

        for i in 1..=8 {
            sm.on_dial(100, t0 + Duration::from_millis(400 + i * 15));
        }
        assert_eq!(sm.highlighted_index, 2);

        sm.on_button_down(t0 + Duration::from_millis(700));
        assert!(!sm.is_wheel_visible());
        assert_eq!(sm.active_index, 2);
    }

    #[test]
    fn rotate_while_idle_runs_active_tool_steps() {
        let mut sm = test_sm();
        let t0 = Instant::now();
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

        let eff = sm.on_button_down(t0);
        assert!(sm.is_wheel_visible());
        assert!(eff.iter().any(|e| matches!(e, StateEffect::BroadcastUi)));

        sm.on_button_up(t0 + Duration::from_millis(80));
        assert!(sm.is_wheel_visible());

        for i in 1..=12 {
            sm.on_dial(100, t0 + Duration::from_millis(100 + i * 15));
        }
        assert_eq!(sm.highlighted_index, 3);

        sm.on_button_down(t0 + Duration::from_millis(400));
        assert!(!sm.is_wheel_visible());
        assert_eq!(sm.active_index, 3);

        assert!(sm.on_button_up(t0 + Duration::from_millis(460)).is_empty());
        assert!(!sm.is_wheel_visible());
    }

    #[test]
    fn app_profile_legacy_matches_browser_tab_title() {
        let mut cfg = Config::default();
        cfg.app_profiles.push(AppProfile {
            name: Some("Figma".into()),
            app_match: "figma".into(),
            tools: vec![],
            slot_overrides: vec![],
            label: Some("Figma Layers".into()),
            icon: Some("layers".into()),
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
        let tools = sm.effective_tools();
        assert_eq!(tools[5].label, "Figma Layers");
        assert_eq!(tools[5].icon, "layers");
        assert_eq!(tools[5].step_threshold, 200);

        sm.set_active_app("firefox".into(), "GitHub — Mozilla Firefox".into());
        assert_eq!(sm.effective_tools()[5].label, "Custom");
    }

    #[test]
    fn app_profile_overrides_all_six_tools_and_remembers_per_profile_selection() {
        let mut cfg = Config::default();
        let mut figma_tools = cfg.tools.clone();
        figma_tools[0] = ToolConfig {
            id: "figma-zoom".into(),
            label: "Canvas Zoom".into(),
            icon: "zoom".into(),
            kind: ToolKind::Zoom,
            step_threshold: 100,
            invert: false,
            method: Some("pinch".into()),
            scroll_amount: 1,
            cw_keys: vec![],
            ccw_keys: vec![],
            click_keys: vec![],
        };
        figma_tools[3] = ToolConfig {
            id: "figma-layers".into(),
            label: "Layer Order".into(),
            icon: "layers".into(),
            kind: ToolKind::Custom,
            step_threshold: 200,
            invert: false,
            method: None,
            scroll_amount: 1,
            cw_keys: vec!["RIGHTBRACE".into()],
            ccw_keys: vec!["LEFTBRACE".into()],
            click_keys: vec!["LEFTSHIFT".into(), "1".into()],
        };
        figma_tools[5] = ToolConfig {
            id: "figma-font".into(),
            label: "Font Size".into(),
            icon: "text:Aa".into(),
            kind: ToolKind::Custom,
            step_threshold: 200,
            invert: false,
            method: None,
            scroll_amount: 1,
            cw_keys: vec!["LEFTCTRL".into(), "LEFTSHIFT".into(), "DOT".into()],
            ccw_keys: vec!["LEFTCTRL".into(), "LEFTSHIFT".into(), "COMMA".into()],
            click_keys: vec![],
        };

        cfg.app_profiles.push(AppProfile {
            name: Some("Figma".into()),
            app_match: "figma".into(),
            tools: figma_tools,
            slot_overrides: vec![],
            label: None,
            icon: None,
            step_threshold: None,
            cw_keys: vec![],
            ccw_keys: vec![],
            click_keys: vec![],
        });

        let mut sm = WheelStateMachine::new(cfg, 1); // Default starts on Scroll (slot 2)
        assert_eq!(sm.effective_tools()[0].label, "Volume");
        assert_eq!(sm.active_index, 1);

        // Switch to Figma tab
        sm.set_active_app("firefox".into(), "UI Kit – Figma — Mozilla Firefox".into());
        let tools = sm.effective_tools();
        assert_eq!(tools[0].label, "Canvas Zoom");
        assert_eq!(tools[3].label, "Layer Order");
        assert_eq!(tools[5].label, "Font Size");
        assert_eq!(tools[5].icon, "text:Aa");

        // Select Layer Order (index 3) inside Figma
        sm.highlighted_index = 3;
        let mut eff = Vec::new();
        sm.confirm_highlighted(&mut eff);
        assert_eq!(sm.active_index, 3);

        // Switch back to GitHub tab -> restores Scroll (index 1)
        sm.set_active_app("firefox".into(), "GitHub — Mozilla Firefox".into());
        assert_eq!(sm.active_index, 1);
        assert_eq!(sm.effective_tools()[0].label, "Volume");

        // Switch back to Figma -> restores Layer Order (index 3)
        sm.set_active_app("firefox".into(), "UI Kit – Figma — Mozilla Firefox".into());
        assert_eq!(sm.active_index, 3);
    }

    #[test]
    fn app_profile_slot_overrides_patches_specific_slots_only() {
        let mut cfg = Config::default();
        cfg.app_profiles.push(AppProfile {
            name: Some("Browser".into()),
            app_match: "firefox".into(),
            tools: vec![],
            slot_overrides: vec![SlotOverride {
                slot: 2,
                tool: ToolConfig {
                    id: "ff-tabs".into(),
                    label: "Switch Tabs".into(),
                    icon: "tabs".into(),
                    kind: ToolKind::Custom,
                    step_threshold: 250,
                    invert: false,
                    method: None,
                    scroll_amount: 1,
                    cw_keys: vec!["LEFTCTRL".into(), "TAB".into()],
                    ccw_keys: vec!["LEFTCTRL".into(), "LEFTSHIFT".into(), "TAB".into()],
                    click_keys: vec!["LEFTCTRL".into(), "W".into()],
                },
            }],
            label: None,
            icon: None,
            step_threshold: None,
            cw_keys: vec![],
            ccw_keys: vec![],
            click_keys: vec![],
        });

        let mut sm = WheelStateMachine::new(cfg, 0);
        sm.set_active_app("firefox".into(), "Home — Mozilla Firefox".into());
        let tools = sm.effective_tools();
        assert_eq!(tools[0].label, "Volume"); // untouched
        assert_eq!(tools[1].label, "Switch Tabs"); // overridden slot 2
        assert_eq!(tools[1].icon, "tabs");
        assert_eq!(tools[2].label, "Zoom"); // untouched
    }

    #[test]
    fn fn_released_confirms_if_rotated_and_cancels_if_not_rotated() {
        let mut cfg = Config::default();
        cfg.behavior.menu_mode = MenuMode::Click;
        let mut sm = WheelStateMachine::new(cfg, 0);
        let t0 = Instant::now();

        // Case A: Open wheel, DO NOT rotate, release Fn -> cancels & stays on slot 0
        sm.on_button_down(t0);
        sm.on_button_up(t0 + Duration::from_millis(50));
        assert!(sm.is_wheel_visible());
        let eff = sm.on_fn_released();
        assert!(!sm.is_wheel_visible());
        assert_eq!(sm.active_index, 0);
        assert!(eff.iter().any(|e| matches!(e, StateEffect::BroadcastUi)));
        assert!(!eff.iter().any(|e| matches!(e, StateEffect::PersistTool(_))));

        // Case B: Open wheel, rotate to Zoom (slot 2), release Fn -> confirms Zoom & closes
        let t1 = t0 + Duration::from_millis(200);
        sm.on_button_down(t1);
        sm.on_button_up(t1 + Duration::from_millis(50));
        for i in 1..=8 {
            sm.on_dial(100, t1 + Duration::from_millis(60 + i * 15));
        }
        assert_eq!(sm.highlighted_index, 2);
        let eff2 = sm.on_fn_released();
        assert!(!sm.is_wheel_visible());
        assert_eq!(sm.active_index, 2);
        assert!(eff2
            .iter()
            .any(|e| matches!(e, StateEffect::PersistTool(_))));
    }

    #[test]
    fn esc_always_cancels_even_after_rotating() {
        let mut cfg = Config::default();
        cfg.behavior.menu_mode = MenuMode::Click;
        let mut sm = WheelStateMachine::new(cfg, 0);
        let t0 = Instant::now();

        sm.on_button_down(t0);
        sm.on_button_up(t0 + Duration::from_millis(50));
        for i in 1..=8 {
            sm.on_dial(100, t0 + Duration::from_millis(60 + i * 15));
        }
        assert_eq!(sm.highlighted_index, 2);

        sm.on_cancel();
        assert!(!sm.is_wheel_visible());
        assert_eq!(sm.active_index, 0);
        assert_eq!(sm.highlighted_index, 0);
    }

    #[test]
    fn held_from_open_failsafe_timeout_prevents_stuck_wheel() {
        let mut sm = test_sm();
        let t0 = Instant::now();
        sm.on_button_down(t0);
        sm.tick(t0 + Duration::from_millis(200));
        assert!(sm.is_wheel_visible());

        // Simulate firmware dropping BTN_0=0 after user rotated to slot 1 and released Fn early
        for i in 1..=4 {
            sm.on_dial(100, t0 + Duration::from_millis(220 + i * 15));
        }
        assert_eq!(sm.highlighted_index, 1);

        // Failsafe timeout fires after 3000ms of inactivity even while held_from_open == true
        sm.tick(t0 + Duration::from_millis(3400));
        assert!(!sm.is_wheel_visible());
        assert_eq!(sm.active_index, 1);
    }

    #[test]
    fn simulation_commands_open_step_confirm_and_cancel() {
        let mut sm = test_sm();
        let t0 = Instant::now();

        let eff = sm.on_simulate("open", None, t0);
        assert!(sm.is_wheel_visible());
        assert!(eff.iter().any(|e| matches!(e, StateEffect::BroadcastUi)));

        sm.on_simulate("next", None, t0 + Duration::from_millis(50));
        sm.on_simulate("next", None, t0 + Duration::from_millis(100));
        assert_eq!(sm.highlighted_index, 2);

        sm.on_simulate("prev", None, t0 + Duration::from_millis(150));
        assert_eq!(sm.highlighted_index, 1);

        sm.on_simulate("close", None, t0 + Duration::from_millis(200));
        assert!(!sm.is_wheel_visible());
        assert_eq!(sm.active_index, 1);

        // Open again, move, then cancel -> stays on index 1
        sm.on_simulate("open", None, t0 + Duration::from_millis(250));
        sm.on_simulate("next", None, t0 + Duration::from_millis(300));
        assert_eq!(sm.highlighted_index, 2);
        sm.on_simulate("cancel", None, t0 + Duration::from_millis(350));
        assert!(!sm.is_wheel_visible());
        assert_eq!(sm.active_index, 1);
    }
}
