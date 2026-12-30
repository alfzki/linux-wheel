# Changelog

All notable changes to **Linux Wheel** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Native Wayland **two-finger touchpad pinch-to-zoom** (`method = "pinch"` for the Zoom tool) via a virtual multitouch `/dev/uinput` touchpad (`linux-wheel-touchpad`) with continuous smooth pinch sessions and automatic finger release.
- Active window & browser tab **title matching** for `[[app_profiles]]` (`notify::title` tracking in the GNOME Shell Extension), enabling automatic detection of web apps such as **Figma** inside Firefox/Chrome.

### Changed
- Reduced default `hold_threshold_ms` from `280 ms` to `180 ms`, tightened fast poll tick to `10 ms`, and sped up GNOME overlay fade animations (`70 ms`).

## [0.1.0] - 2026-12-30

### Added
- Pure Rust `evdev` + `/dev/uinput` daemon (`linux-wheel-daemon`) with automatic dial device discovery (`BTN_0` + `REL_DIAL`), exclusive device grabbing, and hotplug/sleep reconnection.
- Two primary wheel interaction modes (`hybrid` Windows 11 Surface Dial style and `click` tap-to-open/tap-to-confirm), plus `hold` and `toggle` modes.
- Six built-in tools: **Volume**, **Scroll**, **Zoom**, **Undo**, **Brightness**, and **Custom** shortcuts, plus optional per-application profiles (`[[app_profiles]]`).
- Live configuration hot-reload for `~/.config/linux-wheel/config.toml` and active tool persistence across restarts.
- Native **GNOME Shell Extension** (GNOME 45–51) rendering a Windows 11-inspired Cairo radial wheel overlay near the cursor with zero focus stealing and active-window tracking.
- Standalone GTK4/GJS instant preview overlay (`ui-preview/wheel-preview.js`) for testing without logging out.
- User-space `install.sh`, `uninstall.sh`, `systemd` user service unit, optional `udev` rule, and GitHub Actions CI.
