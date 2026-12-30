# Linux Wheel

**English** | [Bahasa Indonesia](README.id.md)

A lightweight Linux desktop radial controller inspired by **Windows 11 Wheel / Microsoft Surface Dial** — built for **GNOME Wayland** and rotary keyboard knobs such as the **Dareu Flex 75** (`Fn + Knob`), as well as any Linux `evdev` dial exposing `BTN_0` and `REL_DIAL`.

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
- **6 Built-in Tools:**
  1. **Volume** — System volume up/down + click to mute (`uinput` media keys with native GNOME OSD, or `wpctl`)
  2. **Scroll** — High-resolution vertical scrolling (`REL_WHEEL` + `REL_WHEEL_HI_RES`)
  3. **Zoom** — Smooth two-finger touchpad pinch-to-zoom (`method = "pinch"`), `Ctrl + Scroll` (`"scroll"`), or `Ctrl + +/-` (`"keys"`), plus click to reset zoom (`Ctrl + 0`)
  4. **Undo** — `Ctrl + Z` (CCW) / `Ctrl + Shift + Z` (CW)
  5. **Brightness** — Screen brightness up/down (`uinput` brightness keys with native GNOME OSD, or GNOME SettingsDaemon D-Bus)
  6. **Custom** — Any configurable keyboard shortcut chord (`cw_keys`, `ccw_keys`, `click_keys`) plus optional **per-application profiles** (`[[app_profiles]]`)
- **Native GNOME Wayland Overlay (GNOME Shell 45–51):**
  - Rendered directly inside GNOME Shell with Cairo — **zero focus stealing**, always on top (including fullscreen apps), appears near the cursor, and reports the active window class to the daemon for per-app profiles.
- **Tiny, Zero-System-Dependency Daemon:**
  - Pure Rust backend (`evdev` + `/dev/uinput`), ~1.6 MB RAM, automatic device discovery & hotplug reconnection, active tool persistence, and **live `config.toml` hot-reload**.

---

## Architecture

```text
Physical Rotary Knob (e.g. Dareu Flex 75: 260d:0042)
        │  evdev (/dev/input/event*, BTN_0 + REL_DIAL)
        ▼
┌──────────────────────────────────────────┐
│  linux-wheel-daemon (Rust, user-space)   │
│  • Auto-discovery & hotplug reconnect    │
│  • State machine (hybrid / click / hold) │
│  • Hot-reload ~/.config/linux-wheel/     │
└───────┬──────────────────────────┬───────┘
        │ /dev/uinput              │ Unix Socket JSON
        │ (virtual kbd & mouse)    │ ($XDG_RUNTIME_DIR/linux-wheel.sock)
        ▼                          ▼
  Wayland Apps & GNOME OSD    GNOME Shell Extension (Cairo Radial UI)
                              + Optional GTK4/GJS instant preview
```

---

## Requirements

- **OS / Desktop:** Linux with **GNOME Shell 45–51** on Wayland (tested on Fedora Workstation GNOME 51)
- **Build tools:** Rust toolchain (`cargo`, `rustc`) — no system `-devel` packages required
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
   ```bash
   chmod +x install.sh
   ./install.sh
   ```

2. **Start and enable the background daemon:**
   ```bash
   systemctl --user enable --now linux-wheel.service
   ```

3. **Enable the native GNOME Shell Extension:**
   - On GNOME Wayland, log out and log back in once so GNOME Shell discovers the newly installed extension.
   - Then enable it:
     ```bash
     gnome-extensions enable linux-wheel@local
     ```

### Instant Visual Test (Before Logging Out)

Want to test the radial wheel immediately without logging out of your GNOME session? Run the included GTK4/GJS preview window:

```bash
gjs -m ui-preview/wheel-preview.js
```

*(Stop the preview with `Ctrl+C` once you enable the native GNOME Shell Extension.)*

---

## Configuration

Your user configuration lives at:

```text
~/.config/linux-wheel/config.toml
```

See [config/config.example.toml](config/config.example.toml) for the full documented template. **Changes are automatically reloaded within ~1 second while idle** — no manual service restart needed.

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

### Per-Application Profiles (requires GNOME Shell Extension)

`app_match` checks **both** the window `WM_CLASS` and the active window/tab title — so web apps like **Figma** running inside Firefox or Chrome are detected automatically as you switch tabs!

```toml
[[app_profiles]]
app_match = "figma"
label = "Figma"
step_threshold = 200
cw_keys = ["RIGHTBRACE"]     # Bring Forward
ccw_keys = ["LEFTBRACE"]     # Send Backward
click_keys = ["LEFTSHIFT", "1"] # Zoom to Fit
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
├── assets/                             # README screenshot and demo GIF
├── daemon/                             # Rust backend (evdev, uinput, state machine, IPC)
├── gnome-extension/linux-wheel@local/  # Native GNOME Shell 45–51 radial wheel overlay
├── ui-preview/wheel-preview.js         # Standalone GTK4/GJS preview overlay
├── config/config.example.toml          # Documented default configuration
├── systemd/linux-wheel.service         # systemd user service unit
├── udev/99-linux-wheel.rules           # Optional udev rule for /dev/uinput access
├── install.sh                          # User-space build & install script
└── uninstall.sh                        # User-space uninstall script
```

---

## Acknowledgments & Inspiration

- [surface-dial-linux](https://github.com/daniel5151/surface-dial-linux) (`surface-dial-daemon`) — Inspiration for the Rust `evdev` + `uinput` daemon architecture and Surface Dial mode ergonomics.
- [Kando](https://github.com/kando-menu/kando) — Inspiration for radial pie-menu UX and native GNOME Shell Extension integration on Wayland.

## License

Licensed under the [MIT License](LICENSE).
