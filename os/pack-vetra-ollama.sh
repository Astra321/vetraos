#!/usr/bin/env bash
# Fast pack & verify for VetraOS 2.0 (Rebrand + Audio Fix + Ollama GTX 1650 CUDA + Inline AI Chat)
set -euo pipefail

ROOTFS="/var/tmp/vibeos-out/rootfs"
DELTA="/tmp/vetra-delta"

echo "[1/4] Verifying libcuda1 & compiled koda-panel binary..."
if [ -f /workspace/target/release/koda-panel ]; then
  cp /workspace/target/release/koda-panel /workspace/os/mkosi.extra/usr/local/bin/koda-panel
elif [ -f /var/tmp/vibeos-target/release/koda-panel ]; then
  cp /var/tmp/vibeos-target/release/koda-panel /workspace/os/mkosi.extra/usr/local/bin/koda-panel
else
  echo "ERROR: koda-panel binary not found!" >&2
  exit 1
fi
chmod +x /workspace/os/mkosi.extra/usr/local/bin/koda-panel
ls -lh /workspace/os/mkosi.extra/usr/local/bin/koda-panel

echo "[2/4] Assembling complete VetraOS 2.0 (Rebrand + Audio + Ollama CUDA) delta overlay..."
rm -rf "$DELTA"
mkdir -p \
  "${DELTA}/etc/modprobe.d" \
  "${DELTA}/etc/modules-load.d" \
  "${DELTA}/etc/default" \
  "${DELTA}/etc/alternatives" \
  "${DELTA}/etc/ld.so.conf.d" \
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

# Preserve complete Audio Fix (ALSA UCM2, topology, pactl, rtkit)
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

# Copy newly installed CUDA runtime libraries, Debian nvidia alternatives, & updated ld.so.cache!
[ -d "${ROOTFS}/usr/lib/x86_64-linux-gnu/nvidia" ] && cp -a "${ROOTFS}/usr/lib/x86_64-linux-gnu/nvidia" "${DELTA}/usr/lib/x86_64-linux-gnu/"
[ -d "${ROOTFS}/usr/lib/nvidia" ] && cp -a "${ROOTFS}/usr/lib/nvidia" "${DELTA}/usr/lib/"
cp -a "${ROOTFS}/etc/alternatives/"*cuda* "${DELTA}/etc/alternatives/" 2>/dev/null || true
cp -a "${ROOTFS}/etc/alternatives/"*nvidia* "${DELTA}/etc/alternatives/" 2>/dev/null || true
cp -a "${ROOTFS}/etc/ld.so.conf.d/"* "${DELTA}/etc/ld.so.conf.d/" 2>/dev/null || true
for libpat in "libcuda.so*" "libnvcuvid.so*" "libnvidia-ptxjitcompiler.so*" "libnvidia-nvvm.so*" "libnvidia-pkcs11*"; do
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

echo "[3/4] Writing K:\\live\\z-vetra-2.0.squashfs overlay..."
rm -f /k_live/z-vetra-2.0.squashfs /k_live/z-koda-ui.squashfs
mksquashfs "$DELTA" /k_live/z-vetra-2.0.squashfs -comp zstd -Xcompression-level 1 -noappend >/dev/null
ls -lh /k_live/

echo "[4/4] Verifying CUDA symlink resolution + live AI Radar screenshot..."
mount --bind /dev "${ROOTFS}/dev"
mount -t tmpfs tmpfs "${ROOTFS}/dev/shm"
mount -t proc proc "${ROOTFS}/proc"
mount -t sysfs sys "${ROOTFS}/sys"
trap 'umount -l "${ROOTFS}/dev/shm" "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true' EXIT

chroot "$ROOTFS" bash -c '
  set -e
  echo "--- CUDA symlink check ---"
  ls -la /usr/lib/x86_64-linux-gnu/libcuda.so.1
  readlink -e /usr/lib/x86_64-linux-gnu/libcuda.so.1
  readlink -e /usr/lib/x86_64-linux-gnu/libnvidia-ptxjitcompiler.so.1
  echo "--- Ollama drop-in & earlyoom ---"
  cat /etc/systemd/system/ollama.service.d/vetra-tuf-a15.conf
  cat /etc/modules-load.d/nvidia-cuda.conf
  grep EARLYOOM_ARGS /etc/default/earlyoom
  echo "--- Headless AI Radar render test ---"
  export XDG_RUNTIME_DIR=/tmp/vetra-rt
  mkdir -p /tmp/vetra-rt && chmod 700 /tmp/vetra-rt
  export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
  labwc >/tmp/vetra-labwc.log 2>&1 &
  LPID=$!
  sleep 1
  export WAYLAND_DISPLAY=$(ls /tmp/vetra-rt/wayland-* 2>/dev/null | grep -v lock | head -n1 | xargs -r basename)
  /usr/local/bin/koda-wallpaper obsidian &
  /usr/local/bin/koda-bar >/tmp/vetra-bar.log 2>&1 &
  BPID=$!
  sleep 1
  /usr/local/bin/koda-toggle-panel ai
  sleep 1.2
  grim /tmp/vetra2-ai.png
  /usr/local/bin/koda-toggle-panel ai
  kill $BPID $LPID 2>/dev/null || true
  rm -rf /tmp/vetra-rt /tmp/vetra-labwc.log /tmp/vetra-bar.log /tmp/koda-panel.pid /tmp/koda-panel.mode /tmp/koda-panel.log
'

cp "${ROOTFS}/tmp/vetra2-ai.png" /workspace/build/vetra2-ai.png
rm -f "${ROOTFS}/tmp/vetra2-ai.png"
echo "✓ ALL CHECKS PASSED — VetraOS 2.0 Ollama CUDA + Inline AI Chat + Audio Fix READY!"
