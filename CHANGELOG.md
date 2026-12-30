# Changelog

All notable changes to **Linux Wheel** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0] - 2026-12-31

### Added
- **Windows 11-Style Settings App (`linux-wheel-settings`)**: Native GTK4 / Libadwaita configurator with a live interactive radial wheel preview, per-slot dropdowns + full tool editor dialog, live keyboard shortcut recorder, 4-mode visual icon picker, full 6-tool per-app profile manager (with Figma, Firefox, and VS Code starter presets), custom SVG desktop icon, and GNOME App Grid launcher (`dev.linuxwheel.Settings.desktop`).
- **Full 6-Tool Customization & 6-Tool Per-App Profiles**: Configure, reorder, or replace any of the 6 slots (including multiple Custom tools, per-tool sensitivity, and per-tool direction invert) globally or per application via `[[app_profiles.tools]]` or partial `[[app_profiles.slot_overrides]]`, with automatic per-profile active tool memory.
- **4-Tier Icon Customization System**:
  - **24 built-in crisp Cairo vector icons** (`volume`, `scroll`, `zoom`, `undo`, `brightness`, `custom`, `tabs`, `layers`, `brush`, `media`, `skip`, `music`, `timeline`, `rotate`, `palette`, `sliders`, `crop`, `history`, `workspace`, `window`, `code`, `terminal`, `search`, `star`).
  - **Emoji / short text glyphs** (`text:🎨`, `text:Aa`, `text:±`).
  - **System Adwaita symbolic icons** (`symbolic:media-playback-start-symbolic`, searchable in Settings).
  - **Custom SVG & PNG files** (`file:` original colors or `mono:` auto-recolored crisp white, resolved from `~/.config/linux-wheel/icons/` or absolute paths).
- **Anti-Overflow Center Hub Labels**: Adaptive PangoCairo font sizing, 2-line word wrapping, ellipsis truncation, and circular clipping so long custom tool names never overflow the wheel hub.
- **Smooth 125 Hz Native Wayland Pinch-to-Zoom** (`method = "pinch"` for the Zoom tool) via a virtual multitouch `/dev/uinput` touchpad (`linux-wheel-touchpad`) with non-blocking eased interpolation.
- **Browser Tab Title Matching** for `[[app_profiles]]` (`notify::title` tracking in the GNOME Shell Extension), enabling automatic profile switching for web apps such as **Figma** inside Firefox/Chrome.
- **Early `Fn`-Release & `Esc` Auto-Close Handling**: Passively watches sibling USB keyboard/media interfaces (without grabbing) so releasing `Fn` while the wheel is open immediately closes it (confirming if rotated to a new tool, or canceling if unrotated), `Esc` always cancels, and a failsafe timeout prevents stuck overlays.
- **Smart Fresh-Install vs Update Detection** in `install.sh`: preserves user config, automatically restarts a running daemon on update, and reports whether GNOME Shell Extension files changed.
- Daemon CLI JSON config bridge (`--dump-config-json`, `--write-config-json`) and instant IPC reload (`{"type":"reload"}`).
- Cropped README screenshot and animated GNOME Wayland demo GIF (`assets/`).

### Changed
- Reduced default `hold_threshold_ms` from `280 ms` to `180 ms`, default `menu_idle_timeout_ms` from `4000 ms` to `2000 ms`, tightened fast poll tick to `10 ms` (`8 ms` while pinching), and sped up GNOME overlay fade animations (`70 ms`).
- Consolidated wheel & icon Cairo rendering into a shared `wheelRenderer.js` module used across the GNOME Shell Extension, GTK4 Preview, and Settings GUI.

## [0.1.0] - 2026-12-30

### Added
- Pure Rust `evdev` + `/dev/uinput` daemon (`linux-wheel-daemon`) with automatic dial device discovery (`BTN_0` + `REL_DIAL`), exclusive device grabbing, and hotplug/sleep reconnection.
- Two primary wheel interaction modes (`hybrid` Windows 11 Surface Dial style and `click` tap-to-open/tap-to-confirm), plus `hold` and `toggle` modes.
- Six built-in tools: **Volume**, **Scroll**, **Zoom**, **Undo**, **Brightness**, and **Custom** shortcuts, plus optional per-application profiles (`[[app_profiles]]`).
- Live configuration hot-reload for `~/.config/linux-wheel/config.toml` and active tool persistence across restarts.
- Native **GNOME Shell Extension** (GNOME 45–51) rendering a Windows 11-inspired Cairo radial wheel overlay near the cursor with zero focus stealing and active-window tracking.
- Standalone GTK4/GJS instant preview overlay (`ui-preview/wheel-preview.js`) for testing without logging out.
- User-space `install.sh`, `uninstall.sh`, `systemd` user service unit, optional `udev` rule, and GitHub Actions CI.
