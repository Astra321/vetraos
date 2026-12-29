#!/usr/bin/env bash
# VetraOS J.A.R.V.I.S. — One-Command Live Setup & Upgrade Script
# Installs EdgeTTS + faster-whisper + PipeWire Mic Auto-Fix + Win+J shortcut + Rust AI Studio & Taskbar update!
set -euo pipefail

REPO_DIR="${1:-$HOME/Projects/VetraOS}"
if [ ! -d "$REPO_DIR/os/mkosi.extra" ]; then
  SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
  REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
fi

echo "═══════════════════════════════════════════════════════════════"
echo "  VetraOS J.A.R.V.I.S. · Neural Voice + All-Models Installer"
echo "═══════════════════════════════════════════════════════════════"

echo "[1/5] Installing audio & speech playback helpers (mpv, ffmpeg, espeak-ng, python3-venv)..."
sudo apt-get update -qq || true
sudo apt-get install -y --no-install-recommends \
  mpv ffmpeg python3-venv python3-pip pipewire-audio pulseaudio-utils alsa-utils espeak-ng || true

echo "[2/5] Creating isolated Jarvis Python environment (/opt/vetra-jarvis/venv)..."
sudo mkdir -p /opt/vetra-jarvis /usr/share/vibeos/jarvis
sudo python3 -m venv /opt/vetra-jarvis/venv
sudo /opt/vetra-jarvis/venv/bin/pip install --upgrade --quiet pip
sudo /opt/vetra-jarvis/venv/bin/pip install --quiet edge-tts faster-whisper

echo "[3/5] Installing Vetra Jarvis engine, CLI, desktop launcher & Win+J shortcut..."
sudo cp "$REPO_DIR/os/mkosi.extra/usr/share/vibeos/jarvis/jarvis_engine.py" /usr/share/vibeos/jarvis/jarvis_engine.py
sudo cp "$REPO_DIR/os/mkosi.extra/usr/local/bin/vetra-jarvis" /usr/local/bin/vetra-jarvis
sudo cp "$REPO_DIR/os/mkosi.extra/usr/share/applications/vetra-jarvis.desktop" /usr/share/applications/vetra-jarvis.desktop
sudo chmod +x /usr/local/bin/vetra-jarvis /usr/share/vibeos/jarvis/jarvis_engine.py

# Wire Win+J and Win+Shift+J into active user's labwc config if not already present
LABWC_RC="$HOME/.config/labwc/rc.xml"
if [ -f "$LABWC_RC" ] && ! grep -q 'vetra-jarvis' "$LABWC_RC"; then
  python3 - "$LABWC_RC" <<'PY'
import sys
p = sys.argv[1]
s = open(p, encoding="utf-8").read()
anchor = 'command="/usr/local/bin/vetra-ai-studio"/>\n    </keybind>'
inject = anchor + '''
    <keybind key="W-j">
      <action name="Execute" command="alacritty --title 'Vetra J.A.R.V.I.S.' -e /usr/local/bin/vetra-jarvis"/>
    </keybind>
    <keybind key="W-S-j">
      <action name="Execute" command="alacritty --title 'Vetra J.A.R.V.I.S. (Hands-Free)' -e /usr/local/bin/vetra-jarvis --hands-free"/>
    </keybind>'''
if anchor in s:
    open(p, "w", encoding="utf-8").write(s.replace(anchor, inject, 1))
PY
  labwc --reconfigure 2>/dev/null || true
fi

echo "[4/5] Testing & auto-fixing PipeWire microphone + pre-warming Whisper base model..."
/usr/local/bin/vetra-jarvis --fix-mic || true
/opt/vetra-jarvis/venv/bin/python3 -c "from faster_whisper import WhisperModel; WhisperModel('base', device='cpu', compute_type='int8'); print('✓ Whisper base (int8) cached!')" || true

echo "[5/5] Rebuilding Vetra AI Studio & Taskbar with native Jarvis controls (if cargo is installed)..."
if command -v cargo >/dev/null 2>&1 && [ -f "$REPO_DIR/Cargo.toml" ]; then
  (
    cd "$REPO_DIR"
    cargo build --release -p vibe-shell --bins
    sudo cp target/release/vetra-ai-studio /usr/local/bin/vetra-ai-studio
    sudo cp target/release/koda-bar /usr/local/bin/koda-bar
    sudo chmod +x /usr/local/bin/vetra-ai-studio /usr/local/bin/koda-bar
  ) && echo "✓ Rebuilt & installed native Rust vetra-ai-studio + koda-bar!" || echo "[warn] Rust rebuild skipped (run 'cargo build --release -p vibe-shell' anytime)."
else
  echo "[info] cargo not found yet — standalone 'vetra-jarvis' is already 100% ready!"
fi

echo ""
echo "═══════════════════════════════════════════════════════════════"
echo "  ✓ Vetra J.A.R.V.I.S. is ONLINE!"
echo "═══════════════════════════════════════════════════════════════"
echo "  • Press Win + J            -> Push-to-Talk Jarvis (Enter to speak)"
echo "  • Press Win + Shift + J    -> Hands-Free Mode (say 'Jarvis ...')"
echo "  • Open Vetra AI Studio     -> Click 'Jarvis' or 'Mic' next to prompt"
echo "  • Test voice right now     -> vetra-jarvis --speak 'Jarvis online and ready to build.'"
echo ""
/usr/local/bin/vetra-jarvis --speak "Vetra Jarvis online. Microphone and neural voice are ready." || true
