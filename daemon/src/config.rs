use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    pub device: DeviceConfig,
    pub behavior: BehaviorConfig,
    pub tools: Vec<ToolConfig>,
    #[serde(default)]
    pub app_profiles: Vec<AppProfile>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct DeviceConfig {
    /// USB Vendor ID (Dareu Flex 75 = 0x260d)
    pub vendor_id: Option<u16>,
    /// USB Product ID (Dareu Flex 75 = 0x0042)
    pub product_id: Option<u16>,
    /// Substring match on evdev device name
    pub name_contains: Option<String>,
    /// Grab the input device exclusively so desktop doesn't treat raw BTN_0 as stray clicks
    pub grab_device: bool,
    /// Interval in ms when waiting for device reconnect
    pub reconnect_interval_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MenuMode {
    /// Mode 1 (Surface Dial): Hold to open; if rotated while held, release selects & closes; if released without rotating, stays open until click.
    Hybrid,
    /// Hold to open, rotate while holding, release to confirm & close.
    Hold,
    /// Hold to open, release, rotate freely, short click to confirm & close.
    Toggle,
    /// Mode 2 (Click-Toggle): Single click opens wheel immediately, rotate freely to highlight, single click confirms & closes.
    Click,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct BehaviorConfig {
    /// How long BTN_0 must be held (ms) before opening the radial wheel.
    /// Set to 0 to open immediately on press.
    pub hold_threshold_ms: u64,
    /// Accumulated REL_DIAL units needed to move 1 slot in the radial menu.
    /// Dareu Flex 75 emits ±100 per raw event; 400 avoids accidental press wobble.
    pub menu_step_threshold: i32,
    /// If true, rotating while holding BTN_0 (past menu_step_threshold) opens the wheel immediately even before hold_threshold_ms.
    pub open_on_hold_rotate: bool,
    /// Menu confirmation behavior: "hybrid" (default), "click", "hold", or "toggle".
    pub menu_mode: MenuMode,
    /// Auto-close wheel after this many ms of inactivity when left open without BTN_0 held (0 = disabled).
    pub menu_idle_timeout_ms: u64,
    /// Invert menu rotation direction.
    pub invert_menu_rotation: bool,
    /// Remember last active tool across restarts.
    pub persist_active_tool: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolKind {
    Volume,
    Scroll,
    Zoom,
    Undo,
    Brightness,
    Custom,
}

impl ToolKind {
    pub fn default_label(self) -> &'static str {
        match self {
            ToolKind::Volume => "Volume",
            ToolKind::Scroll => "Scroll",
            ToolKind::Zoom => "Zoom",
            ToolKind::Undo => "Undo",
            ToolKind::Brightness => "Brightness",
            ToolKind::Custom => "Custom",
        }
    }

    pub fn default_icon(self) -> &'static str {
        match self {
            ToolKind::Volume => "volume",
            ToolKind::Scroll => "scroll",
            ToolKind::Zoom => "zoom",
            ToolKind::Undo => "undo",
            ToolKind::Brightness => "brightness",
            ToolKind::Custom => "custom",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ToolConfig {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub icon: String,
    pub kind: ToolKind,
    /// Accumulated REL_DIAL units needed to trigger 1 action step.
    #[serde(default = "default_tool_step")]
    pub step_threshold: i32,
    /// Invert CW/CCW direction for this tool.
    #[serde(default)]
    pub invert: bool,
    /// Optional method override (e.g. zoom: "pinch" | "scroll" | "keys", volume: "uinput" | "wpctl", brightness: "uinput" | "dbus")
    #[serde(default)]
    pub method: Option<String>,
    /// Scroll amount for scroll/zoom mode (default 1 tick = 120 hi-res units, or pinch speed multiplier)
    #[serde(default = "default_scroll_amount")]
    pub scroll_amount: i32,
    /// Key chord for clockwise rotation (for kind = "custom")
    #[serde(default)]
    pub cw_keys: Vec<String>,
    /// Key chord for counter-clockwise rotation (for kind = "custom")
    #[serde(default)]
    pub ccw_keys: Vec<String>,
    /// Key chord for short click (for kind = "custom", or override for other tools)
    #[serde(default)]
    pub click_keys: Vec<String>,
}

impl ToolConfig {
    pub fn normalize(&mut self, slot_num: usize) {
        if self.id.trim().is_empty() {
            self.id = format!("{}-{}", self.kind.default_icon(), slot_num);
        }
        if self.label.trim().is_empty() {
            self.label = self.kind.default_label().to_string();
        }
        if self.icon.trim().is_empty() {
            self.icon = self.kind.default_icon().to_string();
        }
        if self.step_threshold < 1 {
            self.step_threshold = default_tool_step();
        }
        if self.scroll_amount < 1 {
            self.scroll_amount = 1;
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SlotOverride {
    /// 1-based slot number (1 = Tool 1, ..., 6 = Tool 6)
    pub slot: usize,
    #[serde(flatten)]
    pub tool: ToolConfig,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AppProfile {
    /// Optional human-readable profile name (e.g. "Figma", "Blender")
    #[serde(default)]
    pub name: Option<String>,
    /// Substring match (case-insensitive) against active window WM_CLASS or window/tab title
    pub app_match: String,
    /// Full wheel tool set for this app (overrides all slots when non-empty)
    #[serde(default)]
    pub tools: Vec<ToolConfig>,
    /// Optional per-slot overrides (1-based slot number) applied on top of default tools
    #[serde(default)]
    pub slot_overrides: Vec<SlotOverride>,

    // --- Legacy single-slot Custom tool overrides (kept for backward compatibility) ---
    /// Label shown on the Custom tool slot when this app is focused
    #[serde(default)]
    pub label: Option<String>,
    /// Optional icon override for the legacy Custom tool slot
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub step_threshold: Option<i32>,
    #[serde(default)]
    pub cw_keys: Vec<String>,
    #[serde(default)]
    pub ccw_keys: Vec<String>,
    #[serde(default)]
    pub click_keys: Vec<String>,
}

impl AppProfile {
    pub fn display_name(&self) -> &str {
        self.name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.app_match)
    }

    pub fn normalize(&mut self) {
        for (i, tool) in self.tools.iter_mut().enumerate() {
            tool.normalize(i + 1);
        }
        for ov in &mut self.slot_overrides {
            ov.tool.normalize(ov.slot.max(1));
        }
    }

    /// Resolve the full list of tools active while this app profile is matched.
    pub fn resolve_tools(&self, base_tools: &[ToolConfig]) -> Vec<ToolConfig> {
        // 1. Full 6-tool (or N-tool) app profile override
        if !self.tools.is_empty() {
            let mut out = self.tools.clone();
            for (i, t) in out.iter_mut().enumerate() {
                t.normalize(i + 1);
            }
            return out;
        }

        // 2. Patch default tools with per-slot overrides
        let mut resolved = base_tools.to_vec();
        for ov in &self.slot_overrides {
            if ov.slot >= 1 && ov.slot <= resolved.len() {
                let mut patched = ov.tool.clone();
                patched.normalize(ov.slot);
                resolved[ov.slot - 1] = patched;
            }
        }

        // 3. Backward-compatible single-slot Custom tool override
        let has_legacy = self.label.is_some()
            || self.icon.is_some()
            || self.step_threshold.is_some()
            || !self.cw_keys.is_empty()
            || !self.ccw_keys.is_empty()
            || !self.click_keys.is_empty();

        if has_legacy {
            if let Some(custom_tool) = resolved.iter_mut().find(|t| t.kind == ToolKind::Custom) {
                if let Some(ref lbl) = self.label {
                    if !lbl.trim().is_empty() {
                        custom_tool.label = lbl.clone();
                    }
                }
                if let Some(ref ic) = self.icon {
                    if !ic.trim().is_empty() {
                        custom_tool.icon = ic.clone();
                    }
                }
                if let Some(th) = self.step_threshold {
                    if th >= 1 {
                        custom_tool.step_threshold = th;
                    }
                }
                if !self.cw_keys.is_empty() {
                    custom_tool.cw_keys = self.cw_keys.clone();
                }
                if !self.ccw_keys.is_empty() {
                    custom_tool.ccw_keys = self.ccw_keys.clone();
                }
                if !self.click_keys.is_empty() {
                    custom_tool.click_keys = self.click_keys.clone();
                }
            }
        }

        resolved
    }
}

impl Config {
    pub fn normalize(&mut self) {
        if self.tools.is_empty() {
            self.tools = Config::default().tools;
        }
        for (i, tool) in self.tools.iter_mut().enumerate() {
            tool.normalize(i + 1);
        }
        for prof in &mut self.app_profiles {
            prof.normalize();
        }
    }
}

fn default_tool_step() -> i32 {
    200
}

fn default_scroll_amount() -> i32 {
    1
}

impl Default for DeviceConfig {
    fn default() -> Self {
        Self {
            vendor_id: Some(0x260d),
            product_id: Some(0x0042),
            name_contains: Some("System Multi Axis".to_string()),
            grab_device: true,
            reconnect_interval_ms: 1000,
        }
    }
}

impl Default for BehaviorConfig {
    fn default() -> Self {
        Self {
            hold_threshold_ms: 180,
            menu_step_threshold: 400,
            open_on_hold_rotate: true,
            menu_mode: MenuMode::Hybrid,
            menu_idle_timeout_ms: 2000,
            invert_menu_rotation: false,
            persist_active_tool: true,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            device: DeviceConfig::default(),
            behavior: BehaviorConfig::default(),
            tools: vec![
                ToolConfig {
                    id: "volume".into(),
                    label: "Volume".into(),
                    icon: "volume".into(),
                    kind: ToolKind::Volume,
                    step_threshold: 200,
                    invert: false,
                    method: Some("uinput".into()),
                    scroll_amount: 1,
                    cw_keys: vec![],
                    ccw_keys: vec![],
                    click_keys: vec![],
                },
                ToolConfig {
                    id: "scroll".into(),
                    label: "Scroll".into(),
                    icon: "scroll".into(),
                    kind: ToolKind::Scroll,
                    step_threshold: 100,
                    invert: false,
                    method: None,
                    scroll_amount: 1,
                    cw_keys: vec![],
                    ccw_keys: vec![],
                    click_keys: vec![],
                },
                ToolConfig {
                    id: "zoom".into(),
                    label: "Zoom".into(),
                    icon: "zoom".into(),
                    kind: ToolKind::Zoom,
                    step_threshold: 100,
                    invert: false,
                    method: Some("scroll".into()),
                    scroll_amount: 1,
                    cw_keys: vec![],
                    ccw_keys: vec![],
                    click_keys: vec![],
                },
                ToolConfig {
                    id: "undo".into(),
                    label: "Undo".into(),
                    icon: "undo".into(),
                    kind: ToolKind::Undo,
                    step_threshold: 300,
                    invert: false,
                    method: None,
                    scroll_amount: 1,
                    cw_keys: vec![],
                    ccw_keys: vec![],
                    click_keys: vec![],
                },
                ToolConfig {
                    id: "brightness".into(),
                    label: "Brightness".into(),
                    icon: "brightness".into(),
                    kind: ToolKind::Brightness,
                    step_threshold: 200,
                    invert: false,
                    method: Some("uinput".into()),
                    scroll_amount: 1,
                    cw_keys: vec![],
                    ccw_keys: vec![],
                    click_keys: vec![],
                },
                ToolConfig {
                    id: "custom".into(),
                    label: "Custom".into(),
                    icon: "custom".into(),
                    kind: ToolKind::Custom,
                    step_threshold: 300,
                    invert: false,
                    method: None,
                    scroll_amount: 1,
                    cw_keys: vec!["LEFTCTRL".into(), "TAB".into()],
                    ccw_keys: vec!["LEFTCTRL".into(), "LEFTSHIFT".into(), "TAB".into()],
                    click_keys: vec!["PLAYPAUSE".into()],
                },
            ],
            app_profiles: vec![],
        }
    }
}

pub fn default_config_path() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("linux-wheel").join("config.toml");
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join(".config")
        .join("linux-wheel")
        .join("config.toml")
}

pub fn default_state_path() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_STATE_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("linux-wheel").join("state.json");
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join(".local")
        .join("state")
        .join("linux-wheel")
        .join("state.json")
}

pub fn default_socket_path() -> PathBuf {
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
        if !runtime.is_empty() {
            return PathBuf::from(runtime).join("linux-wheel.sock");
        }
    }
    PathBuf::from("/tmp/linux-wheel.sock")
}

pub fn resolve_config_path(explicit_path: Option<&Path>) -> PathBuf {
    explicit_path
        .map(PathBuf::from)
        .unwrap_or_else(default_config_path)
}

pub fn load_or_create_config(explicit_path: Option<&Path>) -> Config {
    let path = resolve_config_path(explicit_path);

    if path.exists() {
        match fs::read_to_string(&path) {
            Ok(raw) => match toml::from_str::<Config>(&raw) {
                Ok(mut cfg) => {
                    if cfg.tools.is_empty() {
                        eprintln!("[config] Warning: no tools defined, falling back to defaults");
                    }
                    cfg.normalize();
                    eprintln!("[config] Loaded {}", path.display());
                    return cfg;
                }
                Err(err) => {
                    eprintln!(
                        "[config] Failed to parse {}: {err}; using built-in defaults",
                        path.display()
                    );
                    return Config::default();
                }
            },
            Err(err) => {
                eprintln!(
                    "[config] Could not read {}: {err}; using built-in defaults",
                    path.display()
                );
                return Config::default();
            }
        }
    }

    let cfg = Config::default();
    if let Err(err) = save_config_atomic(&path, &cfg) {
        eprintln!(
            "[config] Could not create default config at {}: {err}",
            path.display()
        );
    } else {
        eprintln!("[config] Created default config at {}", path.display());
    }
    cfg
}

pub fn save_config_atomic(path: &Path, cfg: &Config) -> io::Result<()> {
    let mut normalized = cfg.clone();
    normalized.normalize();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let body = toml::to_string_pretty(&normalized)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    let content = format!(
        "# Linux Wheel Configuration\n# Edited automatically by linux-wheel-settings or manually.\n# Changes are reloaded automatically by linux-wheel-daemon.\n\n{body}"
    );
    let tmp_path = path.with_extension("toml.tmp");
    fs::write(&tmp_path, content)?;
    fs::rename(&tmp_path, path)?;
    Ok(())
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedState {
    active_tool_id: String,
}

pub fn load_saved_tool_index(tools: &[ToolConfig]) -> usize {
    let path = default_state_path();
    let Ok(raw) = fs::read_to_string(path) else {
        return 0;
    };
    let Ok(st) = serde_json::from_str::<PersistedState>(&raw) else {
        return 0;
    };
    tools
        .iter()
        .position(|t| t.id == st.active_tool_id)
        .unwrap_or(0)
}

pub fn save_active_tool(tool_id: &str) {
    let path = default_state_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let st = PersistedState {
        active_tool_id: tool_id.to_string(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&st) {
        let _ = fs::write(path, json);
    }
}
