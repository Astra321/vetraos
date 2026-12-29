#!/usr/bin/env bash
# Installs missing ALSA UCM2, topology, pactl, and rtkit audio packages,
# compiles updated koda-panel (with Mixer button), updates cached rootfs,
# and builds the fast stacked overlay K:\live\z-vetra-2.0.squashfs!
set -euo pipefail

ROOTFS="/var/tmp/vibeos-out/rootfs"
DELTA="/tmp/vetra-delta"

echo "[1/4] Installing alsa-ucm-conf, alsa-topology-conf, pulseaudio-utils, rtkit in rootfs..."
ORIG_RESOLV=""
if [ -L "${ROOTFS}/etc/resolv.conf" ]; then
  ORIG_RESOLV="$(readlink "${ROOTFS}/etc/resolv.conf")"
  rm -f "${ROOTFS}/etc/resolv.conf"
fi
printf "nameserver 1.1.1.1\nnameserver 8.8.8.8\n" > "${ROOTFS}/etc/resolv.conf"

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
  apt-get update -qq
  PKGS=(alsa-ucm-conf alsa-topology-conf pulseaudio-utils rtkit pipewire-audio)
  INSTALL=()
  for p in "${PKGS[@]}"; do
    cand="$(apt-cache policy "$p" 2>/dev/null | sed -n "s/.*Candidate: //p" | head -n1)"
    if [ -n "$cand" ] && [ "$cand" != "(none)" ]; then
      INSTALL+=("$p")
    fi
  done
  echo "Installing audio stack packages: ${INSTALL[*]}"
  apt-get install -y --no-install-recommends -o Dpkg::Options::="--force-confnew" "${INSTALL[@]}"
  systemctl enable rtkit-daemon.service 2>/dev/null || true
  apt-get clean
  echo "Verified UCM2 count: $(find /usr/share/alsa/ucm2 -name "*.conf" 2>/dev/null | wc -l) files"
  echo "Verified pactl: $(command -v pactl || echo MISSING)"
'

umount -l "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true

echo "[2/4] Compiling updated koda-panel (with Audio Mixer button)..."
cd /workspace
cargo build --release -p vibe-shell --bin koda-panel
cp /var/tmp/vibeos-target/release/koda-panel /workspace/os/mkosi.extra/usr/local/bin/koda-panel

echo "[3/4] Assembling complete VetraOS 2.0 + Audio Fix delta overlay..."
rm -rf "$DELTA"
mkdir -p \
  "${DELTA}/etc/modprobe.d" \
  "${DELTA}/usr/local/bin" \
  "${DELTA}/usr/share/alsa" \
  "${DELTA}/usr/bin" \
  "${DELTA}/usr/lib" \
  "${DELTA}/etc/skel/.config/labwc" \
  "${DELTA}/etc/skel/.config/alacritty" \
  "${DELTA}/home/vibe/.config/labwc" \
  "${DELTA}/home/vibe/.config/alacritty"

# System identity + modprobe audio fix
cp /workspace/os/mkosi.extra/etc/os-release "${DELTA}/etc/os-release"
cp /workspace/os/mkosi.extra/etc/modprobe.d/vibeos-tuf-a15.conf "${DELTA}/etc/modprobe.d/vibeos-tuf-a15.conf"
sed -i 's/\r$//' "${DELTA}/etc/os-release" "${DELTA}/etc/modprobe.d/vibeos-tuf-a15.conf"
echo "vetraos" > "${DELTA}/etc/hostname"
printf "127.0.0.1 localhost\n127.0.1.1 vetraos\n::1 localhost ip6-localhost ip6-loopback\n" > "${DELTA}/etc/hosts"

# Copy newly installed ALSA UCM2, topology, pactl, and PipeWire/WirePlumber drop-ins into delta
cp -a "${ROOTFS}/usr/share/alsa/ucm2" "${DELTA}/usr/share/alsa/" 2>/dev/null || true
cp -a "${ROOTFS}/usr/share/alsa/topology" "${DELTA}/usr/share/alsa/" 2>/dev/null || true
for f in /usr/bin/pactl /usr/bin/paplay /usr/bin/pacat /usr/bin/parecord; do
  [ -e "${ROOTFS}${f}" ] && cp -a "${ROOTFS}${f}" "${DELTA}${f}"
done
# Copy libpulsecommon needed by pactl if newly updated
mkdir -p "${DELTA}/usr/lib/x86_64-linux-gnu/pulseaudio"
cp -a "${ROOTFS}/usr/lib/x86_64-linux-gnu/pulseaudio/"* "${DELTA}/usr/lib/x86_64-linux-gnu/pulseaudio/" 2>/dev/null || true
if [ -d "${ROOTFS}/usr/libexec" ] && [ -e "${ROOTFS}/usr/libexec/rtkit-daemon" ]; then
  mkdir -p "${DELTA}/usr/libexec" "${DELTA}/usr/lib/systemd/system" "${DELTA}/usr/share/dbus-1/system-services" "${DELTA}/usr/share/dbus-1/system.d"
  cp -a "${ROOTFS}/usr/libexec/rtkit-daemon" "${DELTA}/usr/libexec/"
  cp -a "${ROOTFS}/usr/lib/systemd/system/rtkit-daemon.service" "${DELTA}/usr/lib/systemd/system/" 2>/dev/null || true
  cp -a "${ROOTFS}/usr/share/dbus-1/system-services/org.freedesktop.RealtimeKit1.service" "${DELTA}/usr/share/dbus-1/system-services/" 2>/dev/null || true
  cp -a "${ROOTFS}/usr/share/dbus-1/system.d/org.freedesktop.RealtimeKit1.conf" "${DELTA}/usr/share/dbus-1/system.d/" 2>/dev/null || true
fi

# Binaries & scripts (including fixed koda-desktop-start & vetra-audio-init!)
for b in vibe-session koda-bar koda-panel koda-desktop-start vetra-audio-init koda-fetch koda-installer koda-snip koda-colorpick koda-focus koda-drop vibe-doctor; do
  cp "/workspace/os/mkosi.extra/usr/local/bin/${b}" "${DELTA}/usr/local/bin/${b}"
  chmod +x "${DELTA}/usr/local/bin/${b}"
done
for sc in koda-desktop-start vetra-audio-init koda-fetch koda-installer koda-snip koda-colorpick koda-focus koda-drop vibe-doctor; do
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

echo "[4/4] Writing K:\\live\\z-vetra-2.0.squashfs overlay..."
rm -f /k_live/z-vetra-2.0.squashfs /k_live/z-koda-ui.squashfs
mksquashfs "$DELTA" /k_live/z-vetra-2.0.squashfs -comp zstd -Xcompression-level 1 -noappend >/dev/null
ls -lh /k_live/
echo "✓ VetraOS 2.0 Audio Fix (ALSA UCM2 + PipeWire-Pulse + Auto-Unmute + Analog Sink + Mixer) READY!"
