#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="$HOME/.local/bin"
DATA_DIR="$HOME/.local/share/linux-wheel"
APP_DIR="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor/scalable/apps"
EXT_DEST="$HOME/.local/share/gnome-shell/extensions/linux-wheel@local"
KWIN_DEST="$HOME/.local/share/kwin/scripts/linux-wheel-watcher"
SERVICE_DIR="$HOME/.config/systemd/user"
CONFIG_FILE="$HOME/.config/linux-wheel/config.toml"

FORCE_GNOME=""
FORCE_KDE=""
for arg in "$@"; do
  case "$arg" in
    --gnome) FORCE_GNOME="yes" ;;
    --no-gnome) FORCE_GNOME="no" ;;
    --kde) FORCE_KDE="yes" ;;
    --no-kde) FORCE_KDE="no" ;;
    -h|--help)
      echo "Usage: ./install.sh [--gnome | --no-gnome] [--kde | --no-kde]"
      echo "  --gnome     Force installing the GNOME Shell Extension"
      echo "  --no-gnome  Skip installing the GNOME Shell Extension"
      echo "  --kde       Force installing the KDE Plasma KWin active-window script"
      echo "  --no-kde    Skip installing the KDE Plasma KWin active-window script"
      exit 0
      ;;
  esac
done

detect_desktop() {
  local cur="${XDG_CURRENT_DESKTOP:-}:${DESKTOP_SESSION:-}"
  local lc="${cur,,}"
  if [[ "$lc" == *"gnome"* ]]; then
    echo "gnome"
  elif [[ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" || "$lc" == *"hyprland"* ]]; then
    echo "hyprland"
  elif [[ -n "${SWAYSOCK:-}" || "$lc" == *"sway"* ]]; then
    echo "sway"
  elif [[ "$lc" == *"kde"* || "$lc" == *"plasma"* ]]; then
    echo "kde"
  else
    echo "other"
  fi
}

DESKTOP="$(detect_desktop)"
INSTALL_GNOME_EXT=false
if [[ "$FORCE_GNOME" == "yes" ]]; then
  INSTALL_GNOME_EXT=true
elif [[ "$FORCE_GNOME" == "no" ]]; then
  INSTALL_GNOME_EXT=false
elif [[ "$DESKTOP" == "gnome" || -d "$EXT_DEST" ]]; then
  INSTALL_GNOME_EXT=true
fi

INSTALL_KDE_SCRIPT=false
if [[ "$FORCE_KDE" == "yes" ]]; then
  INSTALL_KDE_SCRIPT=true
elif [[ "$FORCE_KDE" == "no" ]]; then
  INSTALL_KDE_SCRIPT=false
elif [[ "$DESKTOP" == "kde" || -d "$KWIN_DEST" ]]; then
  INSTALL_KDE_SCRIPT=true
fi

# Detect fresh install vs update
IS_UPDATE=false
if [[ -x "$BIN_DIR/linux-wheel-daemon" || -f "$SERVICE_DIR/linux-wheel.service" || -d "$EXT_DEST" || -d "$KWIN_DEST" ]]; then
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
  echo "Detected existing Linux Wheel installation (desktop: $DESKTOP) -> running UPDATE mode."
else
  echo "No existing installation found (desktop: $DESKTOP) -> running FRESH INSTALL mode."
fi
echo ""

echo "[1/5] Building linux-wheel-daemon and linux-wheel-overlay (release)..."
cargo build --release --manifest-path "$ROOT_DIR/daemon/Cargo.toml"
cargo build --release --manifest-path "$ROOT_DIR/overlay-wayland/Cargo.toml"

echo "[2/5] Installing daemon, Wayland overlay, shared renderer, Settings app & icon..."
mkdir -p "$BIN_DIR" "$DATA_DIR" "$APP_DIR" "$ICON_DIR"
install -m 755 "$ROOT_DIR/daemon/target/release/linux-wheel-daemon" "$BIN_DIR/linux-wheel-daemon"
install -m 755 "$ROOT_DIR/overlay-wayland/target/release/linux-wheel-overlay" "$BIN_DIR/linux-wheel-overlay"
install -m 755 "$ROOT_DIR/ui-settings/wheel-settings.js" "$BIN_DIR/linux-wheel-settings"
cp "$ROOT_DIR/shared/wheelRenderer.js" "$DATA_DIR/wheelRenderer.js"

# Use absolute Exec= path so application launchers work even if ~/.local/bin is not in systemd PATH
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

EXT_CHANGED=false
if $INSTALL_GNOME_EXT; then
  echo "[4/5] Installing GNOME Shell Extension..."
  mkdir -p "$EXT_DEST"
  cp "$ROOT_DIR/gnome-extension/linux-wheel@local/"* "$EXT_DEST/"
  cp "$ROOT_DIR/shared/wheelRenderer.js" "$EXT_DEST/wheelRenderer.js"
  NEW_EXT_HASH="$(dir_checksum "$EXT_DEST")"
  if [[ "$OLD_EXT_HASH" != "$NEW_EXT_HASH" ]]; then
    EXT_CHANGED=true
  fi
fi
if $INSTALL_KDE_SCRIPT; then
  echo "[4/5] Installing KDE Plasma KWin active-window script..."
  mkdir -p "$KWIN_DEST/contents/code"
  cp "$ROOT_DIR/kde-kwin/linux-wheel-watcher/metadata.json" "$KWIN_DEST/metadata.json"
  cp "$ROOT_DIR/kde-kwin/linux-wheel-watcher/contents/code/main.js" "$KWIN_DEST/contents/code/main.js"
  if command -v kwriteconfig6 >/dev/null 2>&1; then
    kwriteconfig6 --file kwinrc --group Plugins --key linux-wheel-watcherEnabled true 2>/dev/null || true
    qdbus6 org.kde.KWin /KWin reconfigure 2>/dev/null || true
  elif command -v kwriteconfig5 >/dev/null 2>&1; then
    kwriteconfig5 --file kwinrc --group Plugins --key linux-wheel-watcherEnabled true 2>/dev/null || true
    qdbus org.kde.KWin /KWin reconfigure 2>/dev/null || true
  fi
fi
if ! $INSTALL_GNOME_EXT && ! $INSTALL_KDE_SCRIPT; then
  echo "[4/5] Skipping GNOME/KDE desktop plugin (detected desktop: $DESKTOP; built-in watcher active)."
fi

echo "[5/5] Installing systemd user services..."
mkdir -p "$SERVICE_DIR"
cp "$ROOT_DIR/systemd/linux-wheel.service" "$SERVICE_DIR/linux-wheel.service"
cp "$ROOT_DIR/systemd/linux-wheel-overlay.service" "$SERVICE_DIR/linux-wheel-overlay.service"
if command -v systemctl >/dev/null 2>&1; then
  systemctl --user daemon-reload 2>/dev/null || true
fi

HAS_GJS=false
if command -v gjs >/dev/null 2>&1; then
  HAS_GJS=true
fi

echo ""
if $IS_UPDATE; then
  if command -v systemctl >/dev/null 2>&1 && systemctl --user is-active --quiet linux-wheel.service 2>/dev/null; then
    echo "Restarting running linux-wheel.service..."
    systemctl --user restart linux-wheel.service
  fi
  if command -v systemctl >/dev/null 2>&1 && systemctl --user is-active --quiet linux-wheel-overlay.service 2>/dev/null; then
    echo "Restarting running linux-wheel-overlay.service..."
    systemctl --user restart linux-wheel-overlay.service
  fi
  echo "✓ Update complete!"
  if $INSTALL_GNOME_EXT; then
    if $EXT_CHANGED; then
      echo "Note: GNOME Shell Extension files were updated. Log out and log back in once to load the new overlay."
    else
      echo "✓ GNOME Shell Extension files unchanged — no log out needed."
    fi
  fi
else
  echo "✓ Fresh installation complete! Next steps:"
  if $INSTALL_GNOME_EXT; then
    echo "  1. Start the background daemon:"
    echo "     systemctl --user enable --now linux-wheel.service"
    echo "  2. Enable the native GNOME Shell Extension (zero focus stealing, works over fullscreen):"
    echo "     Log out and log back in once, then run:"
    echo "     gnome-extensions enable linux-wheel@local"
    echo "  3. Open the visual Settings app:"
    echo "     Search 'Linux Wheel Settings' in your app launcher (or run: $BIN_DIR/linux-wheel-settings)"
  else
    echo "  1. Start the daemon & pure-Rust Wayland Layer Shell overlay (KDE, Hyprland, Sway, Niri, etc.):"
    echo "     systemctl --user enable --now linux-wheel.service linux-wheel-overlay.service"
    echo "  2. Test immediately without physical knob hardware:"
    echo "     linux-wheel-daemon --sim open && linux-wheel-daemon --sim next"
    if $HAS_GJS; then
      echo "  3. Open the visual Settings app:"
      echo "     Search 'Linux Wheel Settings' in your app launcher (or run: $BIN_DIR/linux-wheel-settings)"
    else
      echo "  3. Edit settings directly at: $CONFIG_FILE"
      echo "     (Optional: install gjs + gtk4 + libadwaita to use the visual linux-wheel-settings GUI)"
    fi
  fi
fi
