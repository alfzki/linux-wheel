#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

echo "[1/4] Building linux-wheel-daemon (release)..."
cargo build --release --manifest-path "$ROOT_DIR/daemon/Cargo.toml"

echo "[2/4] Installing daemon binary to ~/.local/bin/linux-wheel-daemon..."
mkdir -p "$HOME/.local/bin"
install -m 755 "$ROOT_DIR/daemon/target/release/linux-wheel-daemon" "$HOME/.local/bin/linux-wheel-daemon"

echo "[3/4] Installing default config (if not present) to ~/.config/linux-wheel/config.toml..."
mkdir -p "$HOME/.config/linux-wheel"
if [[ ! -f "$HOME/.config/linux-wheel/config.toml" ]]; then
  cp "$ROOT_DIR/config/config.example.toml" "$HOME/.config/linux-wheel/config.toml"
  echo "      Created ~/.config/linux-wheel/config.toml"
else
  echo "      Kept existing ~/.config/linux-wheel/config.toml"
fi

echo "[4/4] Installing GNOME Shell Extension and systemd user service..."
EXT_DEST="$HOME/.local/share/gnome-shell/extensions/linux-wheel@local"
mkdir -p "$EXT_DEST"
cp "$ROOT_DIR/gnome-extension/linux-wheel@local/"* "$EXT_DEST/"

mkdir -p "$HOME/.config/systemd/user"
cp "$ROOT_DIR/systemd/linux-wheel.service" "$HOME/.config/systemd/user/linux-wheel.service"
systemctl --user daemon-reload

echo ""
echo "Installation complete! Next steps:"
echo "  1. Start the background daemon:"
echo "     systemctl --user enable --now linux-wheel.service"
echo "  2. Instant visual preview (no log out needed):"
echo "     gjs -m \"$ROOT_DIR/ui-preview/wheel-preview.js\""
echo "  3. Enable the native GNOME Shell Extension (zero focus stealing, works over fullscreen):"
echo "     Log out and log back in once, then run:"
echo "     gnome-extensions enable linux-wheel@local"
