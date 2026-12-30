#!/usr/bin/env bash
set -euo pipefail

echo "[1/4] Stopping and disabling systemd user service..."
systemctl --user disable --now linux-wheel.service 2>/dev/null || true
rm -f "$HOME/.config/systemd/user/linux-wheel.service"
systemctl --user daemon-reload 2>/dev/null || true

echo "[2/4] Disabling and removing GNOME Shell Extension..."
if command -v gnome-extensions >/dev/null 2>&1; then
  gnome-extensions disable linux-wheel@local 2>/dev/null || true
fi
rm -rf "$HOME/.local/share/gnome-shell/extensions/linux-wheel@local"

echo "[3/4] Removing daemon, Settings app, and desktop entry..."
rm -f "$HOME/.local/bin/linux-wheel-daemon"
rm -f "$HOME/.local/bin/linux-wheel-settings"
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
