#!/usr/bin/env bash
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
command -v rsvg-convert >/dev/null 2>&1 || (apt-get update -qq && apt-get install -y -qq --no-install-recommends librsvg2-bin)

OUT="/workspace/os/mkosi.extra/usr/share/kodaos/icons"
R="/var/tmp/vibeos-out/rootfs"
PAP="${R}/usr/share/icons/Papirus-Dark/48x48/apps"
mkdir -p "$OUT"

cp "${R}/usr/share/icons/hicolor/128x128/apps/chromium.png" "${OUT}/chromium.png"
cp "${R}/usr/share/icons/hicolor/512x512/apps/antigravity-app.png" "${OUT}/antigravity.png"
cp "${R}/usr/share/icons/hicolor/256x256/apps/claude-desktop.png" "${OUT}/claude-desktop.png"
cp "${R}/usr/share/pixmaps/vscode.png" "${OUT}/vscode.png"
rsvg-convert -w 256 -h 256 "/workspace/brand/koda-mark.svg" -o "${OUT}/koda.png"

rsvg-convert -w 128 -h 128 "${PAP}/zed.svg" -o "${OUT}/zed.png"
rsvg-convert -w 128 -h 128 "${PAP}/system-file-manager.svg" -o "${OUT}/files.png"
rsvg-convert -w 128 -h 128 "${PAP}/Alacritty.svg" -o "${OUT}/terminal.png"
rsvg-convert -w 128 -h 128 "${PAP}/wine.svg" -o "${OUT}/wine.png"
rsvg-convert -w 128 -h 128 "${PAP}/utilities-terminal.svg" -o "${OUT}/cli-agent.png"
rsvg-convert -w 128 -h 128 "${PAP}/utilities-system-monitor.svg" -o "${OUT}/monitor.png"
rsvg-convert -w 128 -h 128 "${PAP}/simplescreenrecorder.svg" -o "${OUT}/recorder.png"
rsvg-convert -w 128 -h 128 "${PAP}/preferences-system.svg" -o "${OUT}/wizard.png"
rsvg-convert -w 128 -h 128 "${PAP}/accessories-calculator.svg" -o "${OUT}/calculator.png" 2>/dev/null || true
rsvg-convert -w 128 -h 128 "${PAP}/accessories-text-editor.svg" -o "${OUT}/notes.png" 2>/dev/null || true
rsvg-convert -w 128 -h 128 "${PAP}/git.svg" -o "${OUT}/lazygit.png" 2>/dev/null || cp "${OUT}/cli-agent.png" "${OUT}/lazygit.png"
rsvg-convert -w 128 -h 128 "${PAP}/nvidia.svg" -o "${OUT}/gpumon.png" 2>/dev/null || cp "${OUT}/monitor.png" "${OUT}/gpumon.png"

ls -lh "$OUT"
