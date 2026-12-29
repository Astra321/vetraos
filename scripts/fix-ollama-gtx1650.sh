#!/usr/bin/env bash
# VetraOS 2.2 — Instant Permanent Fix for Ollama on ASUS TUF A15 GTX 1650 (driver 550.163.01 + Ollama 0.40)
# Switches Ollama to native Vulkan GPU acceleration (libggml-vulkan.so) & disables Flash Attention (TU117 GTX 1650).
set -euo pipefail

echo "→ Updating /etc/systemd/system/ollama.service.d/vetra-tuf-a15.conf for GTX 1650 Vulkan GPU..."
sudo mkdir -p /etc/systemd/system/ollama.service.d
sudo tee /etc/systemd/system/ollama.service.d/vetra-tuf-a15.conf >/dev/null <<'EOF'
[Service]
Environment="OLLAMA_VULKAN=1"
Environment="OLLAMA_FLASH_ATTENTION=0"
Environment="OLLAMA_MAX_LOADED_MODELS=1"
Environment="OLLAMA_NUM_PARALLEL=1"
Environment="OLLAMA_CONTEXT_LENGTH=4096"
Environment="OLLAMA_GPU_OVERHEAD=536870912"
Environment="OLLAMA_KEEP_ALIVE=5m"
EOF

echo "→ Reloading systemd and restarting Ollama..."
sudo systemctl daemon-reload
sudo systemctl restart ollama
sleep 2

echo "→ Checking Ollama status & running live test with installed Qwen model..."
ollama list || true
MODEL="$(ollama list 2>/dev/null | awk 'NR>1 && tolower($1) ~ /qwen/ {print $1; exit}')"
[ -z "$MODEL" ] && MODEL="$(ollama list 2>/dev/null | awk 'NR==2 {print $1}')"
if [ -n "$MODEL" ]; then
  echo "→ Testing $MODEL..."
  ollama run "$MODEL" "Say hello in 5 words."
  echo ""
  echo "→ Active GPU/VRAM allocation (ollama ps):"
  ollama ps || true
else
  echo "No model pulled yet — run: ollama pull qwen2.5-coder:3b"
fi
echo "✓ Ollama GTX 1650 Vulkan fix applied permanently!"
