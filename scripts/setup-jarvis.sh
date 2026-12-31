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
sudo install -m 0755 "$REPO_DIR/os/mkosi.extra/usr/local/bin/vetra-jarvis-launch" /usr/local/bin/vetra-jarvis-launch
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
      <action name="Execute" command="bash -c '/usr/local/bin/vetra-jarvis-hud || alacritty --title Vetra-JARVIS -e /usr/local/bin/vetra-jarvis'"/>
    </keybind>
    <keybind key="W-S-j">
      <action name="Execute" command="bash -c '/usr/local/bin/vetra-jarvis-hud --hands-free || alacritty --title Vetra-JARVIS -e /usr/local/bin/vetra-jarvis --hands-free'"/>
    </keybind>'''
if anchor in s:
    open(p, "w", encoding="utf-8").write(s.replace(anchor, inject, 1))
PY
  labwc --reconfigure 2>/dev/null || true
fi

echo "[4/5] Initializing Obsidian Memory Vault (~/VetraMemory), fixing PipeWire mic & pre-warming Whisper..."
/opt/vetra-jarvis/venv/bin/python3 -c "import sys; sys.path.insert(0, '/usr/share/vibeos/jarvis'); import jarvis_engine; v = jarvis_engine.ensure_memory_vault(); print(f'✓ Obsidian Memory Vault ready at {v}')" || true
/usr/local/bin/vetra-jarvis --fix-mic || true
/opt/vetra-jarvis/venv/bin/python3 -c "from faster_whisper import WhisperModel; WhisperModel('base', device='cpu', compute_type='int8'); print('✓ Whisper base (int8) cached!')" || true
echo "Downloading the more accurate speech model (about 490 MB)..."
/usr/local/bin/vetra-jarvis --get-speech-model || echo "Not downloaded. Jarvis uses the small model until then."

echo "[5/5] Rebuilding Vetra Jarvis HUD (60 FPS Arc-Reactor), AI Studio & Taskbar..."
if command -v cargo >/dev/null 2>&1 && [ -f "$REPO_DIR/Cargo.toml" ]; then
  # Not inside `( ... ) && ...`: bash ignores `set -e` there and would report success after a failure
  if (cd "$REPO_DIR" && cargo build --release --locked -p vibe-shell --bins); then
    for b in vetra-jarvis-hud vetra-ai-studio koda-bar koda-panel; do
      sudo install -m 0755 "$REPO_DIR/target/release/$b" "/usr/local/bin/$b.new"
      sudo mv -f "/usr/local/bin/$b.new" "/usr/local/bin/$b"
    done
    echo "✓ Installed vetra-jarvis-hud + vetra-ai-studio + koda-bar + koda-panel!"
  else
    echo "[warn] The Rust programs could not be built; the installed ones were left as they are."
  fi
else
  echo "[info] cargo not found yet — standalone 'vetra-jarvis' & ~/VetraMemory vault are already 100% ready!"
fi

echo ""
echo "═══════════════════════════════════════════════════════════════"
echo "  ✓ Vetra J.A.R.V.I.S. + Holographic HUD + Obsidian Vault ONLINE!"
echo "═══════════════════════════════════════════════════════════════"
echo "  • Press Win + J            -> Floating 60 FPS Jarvis Arc-Reactor HUD"
echo "  • Press Win + Shift + J    -> Hands-Free Jarvis HUD"
echo "  • Memory Vault (Obsidian)  -> ~/VetraMemory (open in Obsidian for Graph View!)"
echo "  • Open Vetra AI Studio     -> 'Jarvis' (Orb + Voice) & 'Vault' (Obsidian Memory)"
echo ""
/usr/local/bin/vetra-jarvis --speak "Vetra Jarvis online. Holographic interface and Obsidian memory vault are ready." || true
