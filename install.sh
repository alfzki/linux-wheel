#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="$HOME/.local/bin"
APP_DIR="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor/scalable/apps"
EXT_DEST="$HOME/.local/share/gnome-shell/extensions/linux-wheel@local"
SERVICE_DIR="$HOME/.config/systemd/user"
CONFIG_FILE="$HOME/.config/linux-wheel/config.toml"

# Detect fresh install vs update
IS_UPDATE=false
if [[ -x "$BIN_DIR/linux-wheel-daemon" || -f "$SERVICE_DIR/linux-wheel.service" || -d "$EXT_DEST" ]]; then
  IS_UPDATE=true
fi

# Helper: compute checksum of installed GNOME extension files to detect UI changes
dir_checksum() {
  local dir="$1"
  if [[ ! -d "$dir" ]]; then
    echo "none"
    return
  fi
  (cd "$dir" && find . -maxdepth 1 -type f -print0 | sort -z | xargs -0 sha256sum 2>/dev/null | sha256sum | awk '{print $1}') || echo "none"
}

OLD_EXT_HASH="$(dir_checksum "$EXT_DEST")"

if $IS_UPDATE; then
  echo "Detected existing Linux Wheel installation -> running UPDATE mode."
else
  echo "No existing installation found -> running FRESH INSTALL mode."
fi
echo ""

echo "[1/5] Building linux-wheel-daemon (release)..."
cargo build --release --manifest-path "$ROOT_DIR/daemon/Cargo.toml"

echo "[2/5] Installing daemon, Settings app, desktop entry & icon..."
mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR"
install -m 755 "$ROOT_DIR/daemon/target/release/linux-wheel-daemon" "$BIN_DIR/linux-wheel-daemon"
install -m 755 "$ROOT_DIR/ui-settings/wheel-settings.js" "$BIN_DIR/linux-wheel-settings"

# Use absolute Exec= path so GNOME Shell always shows the app even if ~/.local/bin is not in systemd PATH
rm -f "$APP_DIR/linux-wheel-settings.desktop"
sed "s|^Exec=.*|Exec=$BIN_DIR/linux-wheel-settings|" \
  "$ROOT_DIR/ui-settings/dev.linuxwheel.Settings.desktop" \
  > "$APP_DIR/dev.linuxwheel.Settings.desktop"

cp "$ROOT_DIR/ui-settings/dev.linuxwheel.Settings.svg" "$ICON_DIR/dev.linuxwheel.Settings.svg"
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APP_DIR" 2>/dev/null || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
fi

echo "[3/5] Checking user configuration..."
mkdir -p "$HOME/.config/linux-wheel/icons"
if [[ ! -f "$CONFIG_FILE" ]]; then
  cp "$ROOT_DIR/config/config.example.toml" "$CONFIG_FILE"
  echo "      Created $CONFIG_FILE"
else
  echo "      Preserved existing $CONFIG_FILE"
fi

echo "[4/5] Installing GNOME Shell Extension..."
mkdir -p "$EXT_DEST"
cp "$ROOT_DIR/gnome-extension/linux-wheel@local/"* "$EXT_DEST/"
NEW_EXT_HASH="$(dir_checksum "$EXT_DEST")"
EXT_CHANGED=false
if [[ "$OLD_EXT_HASH" != "$NEW_EXT_HASH" ]]; then
  EXT_CHANGED=true
fi

echo "[5/5] Installing systemd user service..."
mkdir -p "$SERVICE_DIR"
cp "$ROOT_DIR/systemd/linux-wheel.service" "$SERVICE_DIR/linux-wheel.service"
systemctl --user daemon-reload

echo ""
if $IS_UPDATE; then
  if systemctl --user is-active --quiet linux-wheel.service 2>/dev/null; then
    echo "Restarting running linux-wheel.service..."
    systemctl --user restart linux-wheel.service
    echo "✓ Update complete! Daemon restarted and Settings app updated."
  else
    echo "✓ Update complete! Start the daemon with:"
    echo "  systemctl --user enable --now linux-wheel.service"
  fi
  if $EXT_CHANGED; then
    echo "Note: GNOME Shell Extension files were updated. Log out and log back in once to load the new overlay."
  else
    echo "✓ GNOME Shell Extension files unchanged — no log out needed."
  fi
else
  echo "✓ Fresh installation complete! Next steps:"
  echo "  1. Start the background daemon:"
  echo "     systemctl --user enable --now linux-wheel.service"
  echo "  2. Open the visual Settings app (Windows 11 Wheel style):"
  echo "     Search 'Linux Wheel Settings' in GNOME App Grid (or run: $BIN_DIR/linux-wheel-settings)"
  echo "  3. Instant visual preview (no log out needed):"
  echo "     gjs -m \"$ROOT_DIR/ui-preview/wheel-preview.js\""
  echo "  4. Enable the native GNOME Shell Extension (zero focus stealing, works over fullscreen):"
  echo "     Log out and log back in once, then run:"
  echo "     gnome-extensions enable linux-wheel@local"
fi
