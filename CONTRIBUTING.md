# Contributing to Linux Wheel

Contributions are welcome! Whether you are adding support for another rotary knob, improving the radial UI, or adding desktop integrations beyond GNOME, here is how to get started.

## Reporting Device Compatibility

If you want to add or calibrate another rotary dial / keyboard knob:

1. Run `evtest` on your dial input node (usually named `*System Multi Axis*`, `*Dial*`, or `*Consumer Control*`).
2. Share:
   - USB Vendor & Product ID (from `/proc/bus/input/devices`)
   - Exact `REL_DIAL` value per detent/tick (CW vs CCW)
   - Whether `REL_DIAL` events are emitted while `BTN_0` is held down

## Development Checks

Before opening a pull request, please verify:

```bash
# Rust formatting, linting, tests, and release build
cargo fmt --manifest-path daemon/Cargo.toml -- --check
cargo clippy --manifest-path daemon/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path daemon/Cargo.toml
cargo build --release --manifest-path daemon/Cargo.toml

# JavaScript syntax check (GNOME Extension & GTK4 preview)
node --check \
  gnome-extension/linux-wheel@local/extension.js \
  gnome-extension/linux-wheel@local/wheelOverlay.js \
  ui-preview/wheel-preview.js
```

## Testing the GNOME Shell Extension Without Logging Out

You can test extension changes safely inside a nested GNOME Shell window:

```bash
dbus-run-session -- gnome-shell --nested --wayland
```
