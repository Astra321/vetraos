#!/usr/bin/env bash
# Compiles VetraOS 2.0 Obsidian rebrand, updates cached rootfs, verifies live screenshots,
# and writes the instant 1-second stacked overlay K:\live\z-vetra-2.0.squashfs!
set -euo pipefail

ROOTFS="/var/tmp/vibeos-out/rootfs"
DELTA="/tmp/vetra-delta"

echo "[1/4] Compiling rebranded VetraOS 2.0 binaries..."
cd /workspace
cargo build --release -p vibe-session -p vibe-shell --bin vibe-session --bin koda-bar --bin koda-panel
for b in vibe-session koda-bar koda-panel; do
  cp "/var/tmp/vibeos-target/release/${b}" "/workspace/os/mkosi.extra/usr/local/bin/${b}"
done

echo "[2/4] Applying VetraOS 2.0 identity to rootfs AND delta overlay..."
rm -rf "$DELTA"
mkdir -p \
  "${DELTA}/etc" \
  "${DELTA}/usr/local/bin" \
  "${DELTA}/etc/skel/.config/labwc" \
  "${DELTA}/etc/skel/.config/alacritty" \
  "${DELTA}/home/vibe/.config/labwc" \
  "${DELTA}/home/vibe/.config/alacritty"

# System identity (/etc/os-release + /etc/hostname + /etc/hosts)
cp /workspace/os/mkosi.extra/etc/os-release "${DELTA}/etc/os-release"
sed -i 's/\r$//' "${DELTA}/etc/os-release"
echo "vetraos" > "${DELTA}/etc/hostname"
printf "127.0.0.1 localhost\n127.0.1.1 vetraos\n::1 localhost ip6-localhost ip6-loopback\n" > "${DELTA}/etc/hosts"

# Binaries & scripts
for b in vibe-session koda-bar koda-panel koda-fetch koda-installer koda-snip koda-colorpick koda-focus koda-drop vibe-doctor; do
  cp "/workspace/os/mkosi.extra/usr/local/bin/${b}" "${DELTA}/usr/local/bin/${b}"
  chmod +x "${DELTA}/usr/local/bin/${b}"
done
for sc in koda-fetch koda-installer koda-snip koda-colorpick koda-focus koda-drop vibe-doctor; do
  sed -i 's/\r$//' "${DELTA}/usr/local/bin/${sc}"
done

# Create clean vetra-* symlinks so every CLI works under vetra-* even in non-interactive shells
ln -sfn koda-fetch "${DELTA}/usr/local/bin/vetra-fetch"
ln -sfn koda-installer "${DELTA}/usr/local/bin/vetra-installer"
ln -sfn koda-snip "${DELTA}/usr/local/bin/vetra-snip"
ln -sfn koda-colorpick "${DELTA}/usr/local/bin/vetra-colorpick"
ln -sfn koda-focus "${DELTA}/usr/local/bin/vetra-focus"
ln -sfn koda-lock "${DELTA}/usr/local/bin/vetra-lock"
ln -sfn koda-drop "${DELTA}/usr/local/bin/vetra-drop"
ln -sfn koda-winbridge "${DELTA}/usr/local/bin/vetra-winbridge"
ln -sfn koda-wallpaper "${DELTA}/usr/local/bin/vetra-wallpaper"
ln -sfn vibe-doctor "${DELTA}/usr/local/bin/vetra-doctor"
ln -sfn vibe-exe "${DELTA}/usr/local/bin/vetra-exe"
ln -sfn vibe-skills "${DELTA}/usr/local/bin/vetra-skills"
ln -sfn vibe-wizard "${DELTA}/usr/local/bin/vetra-wizard"
ln -sfn vibe-box "${DELTA}/usr/local/bin/vetra-box"
ln -sfn vibe-stack "${DELTA}/usr/local/bin/vetra-stack"
ln -sfn vibe-gpu "${DELTA}/usr/local/bin/vetra-gpu"

# User configs (.bashrc, menu.xml, alacritty.toml)
for hb in "${DELTA}/etc/skel" "${DELTA}/home/vibe"; do
  cp /workspace/os/mkosi.extra/etc/skel/.bashrc "${hb}/.bashrc"
  cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/menu.xml "${hb}/.config/labwc/menu.xml"
  cp /workspace/os/mkosi.extra/etc/skel/.config/alacritty/alacritty.toml "${hb}/.config/alacritty/alacritty.toml"
  sed -i 's/\r$//' "${hb}/.bashrc" "${hb}/.config/labwc/menu.xml" "${hb}/.config/alacritty/alacritty.toml"
done
chown -R 1000:1000 "${DELTA}/home/vibe"

# Sync delta into cached rootfs too so future clean builds stay in sync
cp -a "${DELTA}/." "${ROOTFS}/"

echo "[3/4] Writing instant K:\\live\\z-vetra-2.0.squashfs overlay..."
rm -f /k_live/z-koda-ui.squashfs /k_live/z-vetra-2.0.squashfs
mksquashfs "$DELTA" /k_live/z-vetra-2.0.squashfs -comp zstd -Xcompression-level 1 -noappend >/dev/null
ls -lh /k_live/

echo "[4/4] Capturing live VetraOS 2.0 verification screenshots..."
mount --bind /dev "${ROOTFS}/dev"
mount -t tmpfs tmpfs "${ROOTFS}/dev/shm"
mount -t proc proc "${ROOTFS}/proc"
mount -t sysfs sys "${ROOTFS}/sys"
trap 'umount -l "${ROOTFS}/dev/shm" "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true' EXIT

chroot "$ROOTFS" bash -c '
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
  /usr/local/bin/koda-toggle-panel settings
  sleep 1
  grim /tmp/vetra2-settings.png
  /usr/local/bin/koda-toggle-panel qs
  sleep 1
  grim /tmp/vetra2-qs.png
  /usr/local/bin/koda-toggle-panel qs
  kill $BPID $LPID 2>/dev/null || true
  rm -rf /tmp/vetra-rt /tmp/vetra-labwc.log /tmp/vetra-bar.log /tmp/koda-panel.pid /tmp/koda-panel.mode /tmp/koda-panel.log
'

cp "${ROOTFS}/tmp/vetra2-settings.png" /workspace/build/vetra2-settings.png
cp "${ROOTFS}/tmp/vetra2-qs.png" /workspace/build/vetra2-qs.png
rm -f "${ROOTFS}/tmp/vetra2-settings.png" "${ROOTFS}/tmp/vetra2-qs.png"
echo "✓ VetraOS 2.0 Obsidian rebrand deployed!"
