#!/usr/bin/env bash
set -euo pipefail

echo "[1/4] Stopping and disabling systemd user services..."
if command -v systemctl >/dev/null 2>&1; then
  systemctl --user disable --now linux-wheel-overlay.service linux-wheel.service 2>/dev/null || true
fi
rm -f "$HOME/.config/systemd/user/linux-wheel.service"
rm -f "$HOME/.config/systemd/user/linux-wheel-overlay.service"
if command -v systemctl >/dev/null 2>&1; then
  systemctl --user daemon-reload 2>/dev/null || true
fi

echo "[2/4] Removing desktop integrations..."
if [[ -d "$HOME/.local/share/gnome-shell/extensions/linux-wheel@local" ]]; then
  if command -v gnome-extensions >/dev/null 2>&1; then
    gnome-extensions disable linux-wheel@local 2>/dev/null || true
  fi
  rm -rf "$HOME/.local/share/gnome-shell/extensions/linux-wheel@local"
fi
if [[ -d "$HOME/.local/share/kwin/scripts/linux-wheel-watcher" ]]; then
  if command -v kwriteconfig6 >/dev/null 2>&1; then
    kwriteconfig6 --file kwinrc --group Plugins --key linux-wheel-watcherEnabled false 2>/dev/null || true
    qdbus6 org.kde.KWin /KWin reconfigure 2>/dev/null || true
  elif command -v kwriteconfig5 >/dev/null 2>&1; then
    kwriteconfig5 --file kwinrc --group Plugins --key linux-wheel-watcherEnabled false 2>/dev/null || true
    qdbus org.kde.KWin /KWin reconfigure 2>/dev/null || true
  fi
  rm -rf "$HOME/.local/share/kwin/scripts/linux-wheel-watcher"
fi

echo "[3/4] Removing daemon, overlay, shared assets, Settings app, and desktop entry..."
rm -f "$HOME/.local/bin/linux-wheel-daemon"
rm -f "$HOME/.local/bin/linux-wheel-overlay"
rm -f "$HOME/.local/bin/linux-wheel-settings"
rm -rf "$HOME/.local/share/linux-wheel"
rm -f "$HOME/.local/share/applications/linux-wheel-settings.desktop"
rm -f "$HOME/.local/share/applications/dev.linuxwheel.Settings.desktop"
rm -f "$HOME/.local/share/icons/hicolor/scalable/apps/dev.linuxwheel.Settings.svg"

echo "[4/4] Cleaning up runtime state..."
rm -f "${XDG_RUNTIME_DIR:-/tmp}/linux-wheel.sock"
rm -rf "${XDG_STATE_HOME:-$HOME/.local/state}/linux-wheel"

echo ""
echo "Linux Wheel has been uninstalled."
echo "Note: Your personal config at ~/.config/linux-wheel/config.toml was kept."
echo "Remove it manually if you no longer need it: rm -rf ~/.config/linux-wheel"
