# Linux Wheel

**English** | [Bahasa Indonesia](README.id.md)

A lightweight, desktop-agnostic Linux radial controller inspired by **Windows 11 Wheel / Microsoft Surface Dial** — built for **GNOME Wayland**, **KDE Plasma**, **Hyprland**, **Sway**, and other Linux desktops/WMs, designed for rotary keyboard knobs such as the **Dareu Flex 75** (`Fn + Knob`) as well as any Linux `evdev` dial exposing `BTN_0` and `REL_DIAL`.

| Radial Overlay | Live Demo (GNOME Wayland) |
| :---: | :---: |
| ![Linux Wheel radial overlay](assets/screenshot.png) | ![Linux Wheel live demo](assets/demo.gif) |

*Switching tools on the radial wheel and adjusting Brightness & Volume with native GNOME OSD.*

---

## Features

- **Two Operation Modes (switchable in `config.toml`):**
  - **Mode 1 (`hybrid`, default — Windows 11 Surface Dial style):**
    - Hold knob → rotate → release to select a tool and close immediately.
    - Hold knob → release *without rotating* to keep the wheel open, rotate freely, then click once to confirm.
    - Short click while closed triggers the active tool's click action (e.g., Mute for Volume, Reset Zoom `Ctrl+0` for Zoom, Undo for Undo, Play/Pause for Custom).
  - **Mode 2 (`click` — Tap-to-Open / Tap-to-Confirm):**
    - Tap knob once to open the wheel immediately (no holding required) → rotate to highlight a tool → tap once more to switch and close.
- **Fully Configurable 6 Wheel Slots (Windows 11 Wheel Style):**
  Configure, reorder, or replace **any** of the 6 slots with built-in tools (**Volume**, **Scroll**, **Zoom**, **Undo**, **Brightness**) or multiple **Custom** shortcut tools — complete with customizable center display names (auto-fitted & wrapped so long names never overflow) and **4-tier icon customization** (24 built-in vector icons, emoji/text glyphs, multi-theme system symbolic icons across Adwaita/Breeze/Papirus/hicolor, or custom SVG/PNG files).
- **Native Settings App (`linux-wheel-settings`):**
  Built-in GTK4 / Libadwaita Settings UI with a live interactive radial wheel preview, per-slot dropdowns, shortcut recorder, visual icon picker, full 6-tool per-app profile manager, and instant apply.
- **Full 6-Tool Per-Application Profiles (`[[app_profiles]]`):**
  Automatically switch **all 6 wheel tools** (or override specific slots) based on either the focused app's `WM_CLASS` or browser tab title (e.g., **Figma** inside Firefox/Chrome), with per-profile active tool memory — supported on **GNOME**, **KDE Plasma 5 & 6**, **Hyprland**, **Sway / i3**, and **X11**.
- **Smooth 125 Hz Pinch-to-Zoom & Universal Controls:**
  Choose between native two-finger touchpad pinch-to-zoom (`method = "pinch"`), `Ctrl + Scroll` (`"scroll"`), or `Ctrl + +/-` (`"keys"`), plus universal `wpctl` (PipeWire volume) and `brightnessctl` (backlight) methods for minimal WMs.
- **Desktop-Native Overlays (Zero Focus Stealing & Fullscreen Support):**
  - **GNOME Wayland (GNOME Shell 45–51):** Native Cairo overlay inside GNOME Shell — appears near the cursor, always on top, zero focus stealing.
  - **KDE Plasma, Hyprland, Sway, Niri, Wayfire, Cosmic:** Pure-Rust Wayland Layer Shell binary (`linux-wheel-overlay`, ~3.6 MB, zero GTK/GJS/Electron dependencies) — click-through, always over fullscreen, zero focus stealing, with optional `--follow-cursor` on Hyprland.
- **Tiny, Zero-System-Dependency Rust Core:**
  - Pure Rust daemon (`evdev` + `/dev/uinput` + built-in Hyprland/Sway/X11 watchers + session D-Bus bridge), automatic device discovery & hotplug reconnection, active tool persistence, **live `config.toml` hot-reload**, and built-in `--sim` testing mode (works even without physical knob hardware).

---

## Desktop Support Matrix

| Desktop / Window Manager | Daemon (`evdev`/`uinput`) | Radial Wheel Overlay | Active Window (`app_profiles`) |
| :--- | :---: | :--- | :--- |
| **GNOME (Wayland 45–51)** | ✅ | GNOME Shell Extension | GNOME Shell Extension (Unix socket) |
| **KDE Plasma 5 & 6 (Wayland)** | ✅ | `linux-wheel-overlay` (`wlr-layer-shell`) | KDE KWin Script → Session D-Bus |
| **Hyprland** | ✅ | `linux-wheel-overlay` (`wlr-layer-shell` + `--follow-cursor`) | Built-in daemon watcher (`.socket2.sock`) |
| **Sway / i3** | ✅ | `linux-wheel-overlay` (`wlr-layer-shell`) | Built-in daemon watcher (`SWAYSOCK` / `I3SOCK`) |
| **Niri / Wayfire / Cosmic / wlroots** | ✅ | `linux-wheel-overlay` (`wlr-layer-shell`) | Session D-Bus (`dev.linuxwheel.Daemon`) |
| **XFCE / Cinnamon / MATE (X11)** | ✅ | `ui-preview/wheel-preview.js` (GTK4) | Built-in daemon watcher (`x11rb`) |

---

## Architecture

```text
Physical Rotary Knob (e.g. Dareu Flex 75: 260d:0042)
        │  evdev (/dev/input/event*, BTN_0 + REL_DIAL)
        ▼
┌────────────────────────────────────────────────────────┐
│  linux-wheel-daemon (Pure Rust, user-space)            │
│  • Auto-discovery & hotplug reconnect                  │
│  • State machine (hybrid / click / hold / toggle)      │
│  • Built-in Hyprland / Sway / X11 active-window watch  │
│  • Session D-Bus bridge (dev.linuxwheel.Daemon / KDE)  │
│  • Hot-reload ~/.config/linux-wheel/config.toml        │
└───────┬───────────────────────────────────────┬────────┘
        │ /dev/uinput (+ wpctl / brightnessctl) │ Unix Socket JSON
        │ (virtual keyboard, mouse & touchpad)  │ ($XDG_RUNTIME_DIR/linux-wheel.sock)
        ▼                                       ▼
  Linux Apps & Native DE OSD       ┌────────────────────────────────────┐
                                   │ GNOME: GNOME Shell Extension       │
                                   │ KDE / Hyprland / Sway / wlroots:   │
                                   │   linux-wheel-overlay (Pure Rust   │
                                   │   wlr-layer-shell, zero GTK/GJS)   │
                                   └────────────────────────────────────┘
```

---

## Requirements

- **OS / Desktop:** Linux Wayland or X11 (**GNOME 45–51**, **KDE Plasma 5 & 6**, **Hyprland**, **Sway**, **Niri**, **XFCE**, etc.)
- **Build tools:** Rust toolchain (`cargo`, `rustc`) — **no system `-devel` packages required**
- **Optional runtime tools:**
  - `gjs`, `gtk4`, `libadwaita` — only needed if you want to use the visual `linux-wheel-settings` GUI (not required for the daemon or `linux-wheel-overlay`)
  - `wpctl` / `brightnessctl` — optional for minimal WMs (Hyprland/Sway) if media/brightness keys are not bound
- **Permissions:** User must have read/write access to `/dev/input/event*` and `/dev/uinput` (typically by belonging to the `input` group)

### Checking / Granting Device Permissions

Verify you can access `/dev/uinput` and your dial device without `sudo`:

```bash
groups                  # should include 'input'
ls -l /dev/uinput       # should be readable/writable by your user or group 'input'
```

If your distribution does not grant `input` group access to `/dev/uinput` by default:

```bash
sudo usermod -aG input "$USER"
sudo cp udev/99-linux-wheel.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

*(Log out and back in after adding yourself to the `input` group.)*

---

## Installation

1. **Build and install into user space (`~/.local` & `~/.config`, no `sudo` needed):**
   `install.sh` automatically detects your desktop environment (GNOME, KDE Plasma, Hyprland, Sway, or other) and installs the matching integration:
   ```bash
   chmod +x install.sh
   ./install.sh
   ```

2. **Start and enable the background service(s):**
   - **On GNOME Wayland:**
     ```bash
     systemctl --user enable --now linux-wheel.service
     ```
     Then log out and log back in once, and enable the native extension:
     ```bash
     gnome-extensions enable linux-wheel@local
     ```
   - **On KDE Plasma, Hyprland, Sway, Niri, Wayfire, etc. (Wayland Layer Shell):**
     ```bash
     systemctl --user enable --now linux-wheel.service linux-wheel-overlay.service
     ```
     *(On KDE Plasma, `install.sh` also installs and enables the lightweight KWin active-window script automatically. On Hyprland, you can pass `--follow-cursor` to `linux-wheel-overlay` if you prefer cursor-centered positioning instead of screen center.)*

### Instant Visual Test & Hardware-Free Simulation

Want to test the overlay without a physical knob (or preview the pure-Rust renderer on GNOME)?

```bash
# Preview the pure-Rust overlay window on GNOME (or render a 2x HiDPI PNG):
linux-wheel-overlay --preview
linux-wheel-overlay --render-png /tmp/wheel.png --highlight 2

# Send simulated knob & app-switch events to the running daemon:
linux-wheel-daemon --sim open
linux-wheel-daemon --sim next
linux-wheel-daemon --sim app:firefox:Figma
linux-wheel-daemon --sim close
```

---

## Configuration

### Option A: Visual Settings App (Recommended)

Launch the native GTK4 / Libadwaita Settings window from the GNOME App Grid (**Linux Wheel Settings**) or terminal:

```bash
linux-wheel-settings
```

You can visually configure all 6 wheel slots, customize tool names and icons, record keyboard shortcuts, create full 6-tool per-app profiles (including starter presets for Figma, Firefox, and VS Code), and preview changes live — everything applies immediately.

### Option B: Edit `config.toml` Directly

Your user configuration lives at:

```text
~/.config/linux-wheel/config.toml
```

See [config/config.example.toml](config/config.example.toml) for the full documented template. **Changes are automatically reloaded within ~1 second while idle** — no manual service restart needed.

### Customizing Icons (4 Formats)

Every tool's `icon` field supports:
- **Built-in vector icons (24):** `"volume"`, `"scroll"`, `"zoom"`, `"undo"`, `"brightness"`, `"custom"`, `"tabs"`, `"layers"`, `"brush"`, `"media"`, `"skip"`, `"music"`, `"timeline"`, `"rotate"`, `"palette"`, `"sliders"`, `"crop"`, `"history"`, `"workspace"`, `"window"`, `"code"`, `"terminal"`, `"search"`, `"star"`
- **Emoji or short text:** `"text:🎨"`, `"text:Aa"`, `"text:±"`
- **System symbolic icon (Adwaita / Breeze / Papirus / hicolor):** `"symbolic:media-playback-start-symbolic"`
- **Custom SVG or PNG file:** `"file:figma.svg"` (keeps original colors) or `"mono:lucide-pen.svg"` (tints crisp white for dark wheel; resolves `~/.config/linux-wheel/icons/` automatically)

### Switching Between Mode 1 and Mode 2 & Adjusting Hold Delay

```toml
[behavior]
# Hold delay (ms) before the wheel pops up in Mode 1 (0 = instant, 120-180 = snappy, 250-350 = relaxed)
hold_threshold_ms = 180

# "hybrid" = Mode 1 (hold -> rotate -> release, or hold -> release -> rotate -> click)
# "click"  = Mode 2 (click once to open -> rotate -> click once to confirm & close)
# "hold"   = Strictly hold -> rotate -> release
# "toggle" = Hold to open -> release -> rotate -> click
menu_mode = "hybrid"
```

### Customizing the `Custom` Tool

```toml
[[tools]]
id = "custom"
label = "Media"
icon = "custom"
kind = "custom"
step_threshold = 300
cw_keys = ["NEXTSONG"]
ccw_keys = ["PREVIOUSSONG"]
click_keys = ["PLAYPAUSE"]
```

### Per-Application Profiles (All 6 Tools — GNOME, KDE Plasma, Hyprland, Sway & X11)

`app_match` checks **both** the window `WM_CLASS` and the active window/tab title — so web apps like **Figma** running inside Firefox or Chrome are detected automatically as you switch tabs! Each profile can override **all 6 wheel tools** (`[[app_profiles.tools]]`) or patch individual slots (`[[app_profiles.slot_overrides]]`).

```toml
[[app_profiles]]
name = "Figma"
app_match = "figma"

[[app_profiles.tools]]
id = "figma-zoom"
label = "Canvas Zoom"
icon = "zoom"
kind = "zoom"
method = "pinch"
step_threshold = 100

[[app_profiles.tools]]
id = "figma-layers"
label = "Layer Order"
icon = "layers"
kind = "custom"
step_threshold = 200
cw_keys = ["RIGHTBRACE"]        # Bring Forward
ccw_keys = ["LEFTBRACE"]        # Send Backward
click_keys = ["LEFTSHIFT", "1"] # Zoom to Fit
# ...add up to 6 slots (or configure them visually in `linux-wheel-settings`)!
```

### Using With Other Rotary Dials / Keyboards

By default, `[device]` filters for the **Dareu Flex 75** (`vendor_id = 0x260d`, `product_id = 0x0042`, `name_contains = "System Multi Axis"`). To use another dial (such as a Surface Dial or custom QMK/VIA encoder exposing `BTN_0` and `REL_DIAL`), either update those fields or comment them out to auto-match the first capable dial device, and tune `menu_step_threshold` / `step_threshold` based on your device's `evtest` values.

---

## Troubleshooting

- **Check daemon logs:**
  ```bash
  journalctl --user -u linux-wheel.service -f
  ```
- **Inspect raw knob events:**
  ```bash
  evtest
  ```
  Select your `System Multi Axis` / dial device and verify it emits `BTN_0` and `REL_DIAL`.
- **GNOME extension doesn't appear in `gnome-extensions list`:**
  Make sure you logged out and logged back in once after running `./install.sh`.

---

## Uninstallation

```bash
chmod +x uninstall.sh
./uninstall.sh
```

*(Your personal `~/.config/linux-wheel/config.toml` is preserved unless you delete it manually.)*

---

## Project Structure

```text
linux-wheel/
├── assets/                              # README screenshot and demo GIF
├── daemon/                              # Pure-Rust backend (evdev, uinput, Hyprland/Sway/X11 watchers, D-Bus, IPC)
├── overlay-wayland/                     # Pure-Rust Wayland Layer Shell overlay (KDE, Hyprland, Sway, Niri, etc.)
├── shared/wheelRenderer.js              # DE-neutral shared Cairo wheel renderer (GNOME, Settings, GTK preview)
├── gnome-extension/linux-wheel@local/   # Native GNOME Shell 45–51 radial wheel overlay & active-window reporter
├── kde-kwin/linux-wheel-watcher/        # Lightweight KDE Plasma 5 & 6 KWin active-window script (via D-Bus)
├── ui-settings/                         # Native GTK4 / Libadwaita Settings GUI & .desktop entry
├── ui-preview/wheel-preview.js          # Standalone GTK4/GJS preview overlay
├── config/config.example.toml           # Documented default configuration
├── systemd/                             # systemd user services (daemon + Wayland overlay)
├── udev/99-linux-wheel.rules            # Optional udev rule for /dev/uinput access
├── install.sh                           # Desktop-aware user-space build & install script
└── uninstall.sh                         # User-space uninstall script
```

---

## Acknowledgments & Inspiration

- [surface-dial-linux](https://github.com/daniel5151/surface-dial-linux) (`surface-dial-daemon`) — Inspiration for the Rust `evdev` + `uinput` daemon architecture and Surface Dial mode ergonomics.
- [Kando](https://github.com/kando-menu/kando) — Inspiration for radial pie-menu UX and native GNOME Shell Extension integration on Wayland.

## License

Licensed under the [MIT License](LICENSE).
