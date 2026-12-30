use serde::{Deserialize, Serialize};
use std::fs;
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
    /// Menu confirmation behavior: "hybrid" (default), "hold", or "toggle".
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

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ToolConfig {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub kind: ToolKind,
    /// Accumulated REL_DIAL units needed to trigger 1 action step.
    #[serde(default = "default_tool_step")]
    pub step_threshold: i32,
    /// Invert CW/CCW direction for this tool.
    #[serde(default)]
    pub invert: bool,
    /// Optional method override (e.g. zoom: "scroll" | "keys", volume: "uinput" | "wpctl", brightness: "uinput" | "dbus")
    #[serde(default)]
    pub method: Option<String>,
    /// Scroll amount for scroll/zoom scroll mode (default 1 tick = 120 hi-res units)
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

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AppProfile {
    /// Substring match (case-insensitive) against active window WM_CLASS or app ID
    pub app_match: String,
    /// Label shown on the Custom tool slot when this app is focused
    pub label: Option<String>,
    pub step_threshold: Option<i32>,
    #[serde(default)]
    pub cw_keys: Vec<String>,
    #[serde(default)]
    pub ccw_keys: Vec<String>,
    #[serde(default)]
    pub click_keys: Vec<String>,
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
            menu_idle_timeout_ms: 4000,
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
                    step_threshold: 200,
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
                        cfg.tools = Config::default().tools;
                    }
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
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(serialized) = toml::to_string_pretty(&cfg) {
        if fs::write(&path, serialized).is_ok() {
            eprintln!("[config] Created default config at {}", path.display());
        }
    }
    cfg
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
