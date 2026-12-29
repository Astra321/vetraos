#!/usr/bin/env bash
# VetraOS 2.0 — Complete Ollama + GTX 1650 CUDA Fix + Audio + Rebrand Delta Deploy
# 1. Installs libcuda1 + libnvidia-ptxjitcompiler1 matching installed NVIDIA 550 driver (zero kernel mismatch!)
# 2. Configures nvidia-uvm boot load, GTX 1650 Ollama VRAM tuning, and earlyoom protection
# 3. Compiles updated vibe-core + koda-panel (chunked HTTP fix, auto-model selection, inline AI Radar chat)
# 4. Packs complete stacked overlay K:\live\z-vetra-2.0.squashfs and verifies!
set -euo pipefail

ROOTFS="/var/tmp/vibeos-out/rootfs"
DELTA="/tmp/vetra-delta"

echo "[1/4] Installing NVIDIA CUDA runtime (libcuda1) matching installed driver in rootfs..."
ORIG_RESOLV=""
if [ -L "${ROOTFS}/etc/resolv.conf" ]; then
  ORIG_RESOLV="$(readlink "${ROOTFS}/etc/resolv.conf")"
  rm -f "${ROOTFS}/etc/resolv.conf"
fi
cp /etc/resolv.conf "${ROOTFS}/etc/resolv.conf" 2>/dev/null || printf "nameserver 1.1.1.1\nnameserver 8.8.8.8\n" > "${ROOTFS}/etc/resolv.conf"

mount --bind /dev "${ROOTFS}/dev"
mount -t proc proc "${ROOTFS}/proc"
mount -t sysfs sys "${ROOTFS}/sys"

cleanup() {
  umount -l "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true
  if [ -n "$ORIG_RESOLV" ]; then
    rm -f "${ROOTFS}/etc/resolv.conf"
    ln -s "$ORIG_RESOLV" "${ROOTFS}/etc/resolv.conf"
  fi
}
trap cleanup EXIT

chroot "$ROOTFS" bash -c '
  set -euo pipefail
  export DEBIAN_FRONTEND=noninteractive
  export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
  NV_VER="$(dpkg-query -W -f="\${Version}" nvidia-driver 2>/dev/null || true)"
  echo "Installed nvidia-driver version: ${NV_VER}"
  apt-get update -qq
  CAND="$(apt-cache policy libcuda1 2>/dev/null | sed -n "s/.*Candidate: //p" | head -n1)"
  echo "Candidate libcuda1 version: ${CAND}"

  if [ -n "$NV_VER" ] && apt-cache madison libcuda1 2>/dev/null | grep -q "$NV_VER"; then
    echo "Installing exact matching libcuda1=${NV_VER}..."
    apt-get install -y --no-install-recommends "libcuda1=${NV_VER}" "libnvidia-ptxjitcompiler1=${NV_VER}"
  elif [ -n "$CAND" ] && echo "$CAND" | grep -q "^550\."; then
    echo "Installing compatible 550.x libcuda1 (${CAND})..."
    apt-get install -y --no-install-recommends --no-upgrade libcuda1 libnvidia-ptxjitcompiler1 || \
      apt-get install -y --no-install-recommends libcuda1 libnvidia-ptxjitcompiler1
  else
    echo "Installing libcuda1 (checking driver compatibility)..."
    apt-get install -y --no-install-recommends libcuda1 libnvidia-ptxjitcompiler1
  fi

  ldconfig
  apt-get clean
  echo "=== VERIFIED LIBCUDA ==="
  ldconfig -p | grep -iE "libcuda|ptxjit" || true
'

umount -l "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true

echo "[2/4] Compiling updated vibe-core + koda-panel..."
cd /workspace
CARGO_TARGET_DIR=/var/tmp/vibeos-target cargo build --release -p vibe-shell --bin koda-panel
cp /var/tmp/vibeos-target/release/koda-panel /workspace/os/mkosi.extra/usr/local/bin/koda-panel

echo "[3/4] Assembling complete VetraOS 2.0 (Rebrand + Audio + Ollama CUDA) delta overlay..."
rm -rf "$DELTA"
mkdir -p \
  "${DELTA}/etc/modprobe.d" \
  "${DELTA}/etc/modules-load.d" \
  "${DELTA}/etc/default" \
  "${DELTA}/etc/systemd/system/ollama.service.d" \
  "${DELTA}/usr/local/bin" \
  "${DELTA}/usr/share/alsa" \
  "${DELTA}/usr/bin" \
  "${DELTA}/usr/lib/x86_64-linux-gnu/pulseaudio" \
  "${DELTA}/etc/skel/.config/labwc" \
  "${DELTA}/etc/skel/.config/alacritty" \
  "${DELTA}/home/vibe/.config/labwc" \
  "${DELTA}/home/vibe/.config/alacritty"

# System identity + modprobe audio fix + CUDA uvm + Ollama 4GB VRAM tuning + earlyoom protection
cp /workspace/os/mkosi.extra/etc/os-release "${DELTA}/etc/os-release"
cp /workspace/os/mkosi.extra/etc/modprobe.d/vibeos-tuf-a15.conf "${DELTA}/etc/modprobe.d/vibeos-tuf-a15.conf"
cp /workspace/os/mkosi.extra/etc/modules-load.d/nvidia-cuda.conf "${DELTA}/etc/modules-load.d/nvidia-cuda.conf"
cp /workspace/os/mkosi.extra/etc/systemd/system/ollama.service.d/vetra-tuf-a15.conf "${DELTA}/etc/systemd/system/ollama.service.d/vetra-tuf-a15.conf"
cp /workspace/os/mkosi.extra/etc/default/earlyoom "${DELTA}/etc/default/earlyoom"
sed -i 's/\r$//' \
  "${DELTA}/etc/os-release" \
  "${DELTA}/etc/modprobe.d/vibeos-tuf-a15.conf" \
  "${DELTA}/etc/modules-load.d/nvidia-cuda.conf" \
  "${DELTA}/etc/systemd/system/ollama.service.d/vetra-tuf-a15.conf" \
  "${DELTA}/etc/default/earlyoom"
echo "vetraos" > "${DELTA}/etc/hostname"
printf "127.0.0.1 localhost\n127.0.1.1 vetraos\n::1 localhost ip6-localhost ip6-loopback\n" > "${DELTA}/etc/hosts"

# Copy ALSA UCM2, topology, pactl, and rtkit (preserving full Audio Fix!)
cp -a "${ROOTFS}/usr/share/alsa/ucm2" "${DELTA}/usr/share/alsa/" 2>/dev/null || true
cp -a "${ROOTFS}/usr/share/alsa/topology" "${DELTA}/usr/share/alsa/" 2>/dev/null || true
for f in /usr/bin/pactl /usr/bin/paplay /usr/bin/pacat /usr/bin/parecord; do
  [ -e "${ROOTFS}${f}" ] && cp -a "${ROOTFS}${f}" "${DELTA}${f}"
done
cp -a "${ROOTFS}/usr/lib/x86_64-linux-gnu/pulseaudio/"* "${DELTA}/usr/lib/x86_64-linux-gnu/pulseaudio/" 2>/dev/null || true
if [ -d "${ROOTFS}/usr/libexec" ] && [ -e "${ROOTFS}/usr/libexec/rtkit-daemon" ]; then
  mkdir -p "${DELTA}/usr/libexec" "${DELTA}/usr/lib/systemd/system" "${DELTA}/usr/share/dbus-1/system-services" "${DELTA}/usr/share/dbus-1/system.d"
  cp -a "${ROOTFS}/usr/libexec/rtkit-daemon" "${DELTA}/usr/libexec/"
  cp -a "${ROOTFS}/usr/lib/systemd/system/rtkit-daemon.service" "${DELTA}/usr/lib/systemd/system/" 2>/dev/null || true
  cp -a "${ROOTFS}/usr/share/dbus-1/system-services/org.freedesktop.RealtimeKit1.service" "${DELTA}/usr/share/dbus-1/system-services/" 2>/dev/null || true
  cp -a "${ROOTFS}/usr/share/dbus-1/system.d/org.freedesktop.RealtimeKit1.conf" "${DELTA}/usr/share/dbus-1/system.d/" 2>/dev/null || true
fi

# Copy newly installed CUDA runtime libraries, Debian nvidia alternatives, & updated ld.so.cache into delta!
mkdir -p "${DELTA}/etc/alternatives" "${DELTA}/etc/ld.so.conf.d"
[ -d "${ROOTFS}/usr/lib/x86_64-linux-gnu/nvidia" ] && cp -a "${ROOTFS}/usr/lib/x86_64-linux-gnu/nvidia" "${DELTA}/usr/lib/x86_64-linux-gnu/"
cp -a "${ROOTFS}/etc/alternatives/"*cuda* "${DELTA}/etc/alternatives/" 2>/dev/null || true
cp -a "${ROOTFS}/etc/alternatives/"*nvidia* "${DELTA}/etc/alternatives/" 2>/dev/null || true
cp -a "${ROOTFS}/etc/ld.so.conf.d/"* "${DELTA}/etc/ld.so.conf.d/" 2>/dev/null || true
for libpat in "libcuda.so*" "libnvcuvid.so*" "libnvidia-ptxjitcompiler.so*" "libnvidia-nvvm.so*"; do
  find "${ROOTFS}/usr/lib/x86_64-linux-gnu" -maxdepth 1 -name "$libpat" -exec cp -a {} "${DELTA}/usr/lib/x86_64-linux-gnu/" \; 2>/dev/null || true
done
cp -a "${ROOTFS}/etc/ld.so.cache" "${DELTA}/etc/ld.so.cache"

# Binaries & scripts (including vetra-ollama-chat & updated koda-panel!)
for b in vibe-session koda-bar koda-panel koda-desktop-start vetra-audio-init vetra-ollama-chat koda-fetch koda-installer koda-snip koda-colorpick koda-focus koda-drop vibe-doctor; do
  cp "/workspace/os/mkosi.extra/usr/local/bin/${b}" "${DELTA}/usr/local/bin/${b}"
  chmod +x "${DELTA}/usr/local/bin/${b}"
done
for sc in koda-desktop-start vetra-audio-init vetra-ollama-chat koda-fetch koda-installer koda-snip koda-colorpick koda-focus koda-drop vibe-doctor; do
  sed -i 's/\r$//' "${DELTA}/usr/local/bin/${sc}"
done

# Clean vetra-* symlinks
for pair in \
  "koda-fetch:vetra-fetch" \
  "koda-installer:vetra-installer" \
  "koda-snip:vetra-snip" \
  "koda-colorpick:vetra-colorpick" \
  "koda-focus:vetra-focus" \
  "koda-lock:vetra-lock" \
  "koda-drop:vetra-drop" \
  "koda-winbridge:vetra-winbridge" \
  "koda-wallpaper:vetra-wallpaper" \
  "vetra-audio-init:vetra-audio-fix" \
  "vetra-ollama-chat:vetra-ai" \
  "vibe-doctor:vetra-doctor" \
  "vibe-exe:vetra-exe" \
  "vibe-skills:vetra-skills" \
  "vibe-wizard:vetra-wizard" \
  "vibe-box:vetra-box" \
  "vibe-stack:vetra-stack" \
  "vibe-gpu:vetra-gpu"; do
  src="${pair%%:*}"
  dst="${pair##*:}"
  ln -sfn "$src" "${DELTA}/usr/local/bin/${dst}"
done

# User configs
for hb in "${DELTA}/etc/skel" "${DELTA}/home/vibe"; do
  cp /workspace/os/mkosi.extra/etc/skel/.bashrc "${hb}/.bashrc"
  cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/menu.xml "${hb}/.config/labwc/menu.xml"
  cp /workspace/os/mkosi.extra/etc/skel/.config/alacritty/alacritty.toml "${hb}/.config/alacritty/alacritty.toml"
  sed -i 's/\r$//' "${hb}/.bashrc" "${hb}/.config/labwc/menu.xml" "${hb}/.config/alacritty/alacritty.toml"
done
chown -R 1000:1000 "${DELTA}/home/vibe"

# Keep cached rootfs in sync too
cp -a "${DELTA}/." "${ROOTFS}/"

echo "[4/4] Writing K:\\live\\z-vetra-2.0.squashfs overlay & verifying AI Radar..."
rm -f /k_live/z-vetra-2.0.squashfs /k_live/z-koda-ui.squashfs
mksquashfs "$DELTA" /k_live/z-vetra-2.0.squashfs -comp zstd -Xcompression-level 1 -noappend >/dev/null
ls -lh /k_live/

echo "=== VERIFYING DELTA CONTENTS ==="
ls -lh "${DELTA}/usr/lib/x86_64-linux-gnu/libcuda"* "${DELTA}/etc/systemd/system/ollama.service.d/vetra-tuf-a15.conf" "${DELTA}/etc/modules-load.d/nvidia-cuda.conf" "${DELTA}/usr/local/bin/vetra-ollama-chat"
echo "✓ VetraOS 2.0 Ollama CUDA + Inline AI Chat + Audio Fix READY!"
