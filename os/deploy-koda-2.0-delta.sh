#!/usr/bin/env bash
set -euo pipefail

cd /workspace
cargo build --release -p vibe-shell --bin koda-bar --bin koda-panel
cp /var/tmp/vibeos-target/release/koda-bar /workspace/os/mkosi.extra/usr/local/bin/koda-bar
cp /var/tmp/vibeos-target/release/koda-panel /workspace/os/mkosi.extra/usr/local/bin/koda-panel

ROOTFS="/var/tmp/vibeos-out/rootfs"
cp /workspace/os/mkosi.extra/usr/local/bin/koda-bar "${ROOTFS}/usr/local/bin/koda-bar"
cp /workspace/os/mkosi.extra/usr/local/bin/koda-panel "${ROOTFS}/usr/local/bin/koda-panel"
chmod +x "${ROOTFS}/usr/local/bin/koda-bar" "${ROOTFS}/usr/local/bin/koda-panel"

# Deploy 1-second delta overlay to K:\live\z-koda-ui.squashfs
rm -rf /tmp/koda-delta
mkdir -p /tmp/koda-delta/usr/local/bin
cp /workspace/os/mkosi.extra/usr/local/bin/koda-bar /workspace/os/mkosi.extra/usr/local/bin/koda-panel /tmp/koda-delta/usr/local/bin/
chmod +x /tmp/koda-delta/usr/local/bin/*
rm -f /k_live/z-koda-ui.squashfs
mksquashfs /tmp/koda-delta /k_live/z-koda-ui.squashfs -comp zstd -Xcompression-level 1 -noappend >/dev/null

# Capture final spotless screenshots in headless labwc
mount --bind /dev "${ROOTFS}/dev"
mount -t tmpfs tmpfs "${ROOTFS}/dev/shm"
mount -t proc proc "${ROOTFS}/proc"
mount -t sysfs sys "${ROOTFS}/sys"
trap 'umount -l "${ROOTFS}/dev/shm" "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true' EXIT

chroot "$ROOTFS" bash -c '
  export XDG_RUNTIME_DIR=/tmp/fin-rt
  mkdir -p /tmp/fin-rt && chmod 700 /tmp/fin-rt
  export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
  labwc >/tmp/fin-labwc.log 2>&1 &
  LPID=$!
  sleep 1
  export WAYLAND_DISPLAY=$(ls /tmp/fin-rt/wayland-* 2>/dev/null | grep -v lock | head -n1 | xargs -r basename)
  /usr/local/bin/koda-wallpaper obsidian &
  /usr/local/bin/koda-bar >/tmp/fin-bar.log 2>&1 &
  BPID=$!
  sleep 1.2
  /usr/local/bin/koda-toggle-panel start
  sleep 1
  grim /tmp/koda2-start-final.png
  /usr/local/bin/koda-toggle-panel qs
  sleep 1
  grim /tmp/koda2-qs-final.png
  /usr/local/bin/koda-toggle-panel qs
  sleep 0.2
  /usr/local/bin/koda-panel "osd:Volume:75" >/dev/null 2>&1 &
  sleep 0.6
  grim /tmp/koda2-osd-final.png
  sleep 1
  kill $BPID $LPID 2>/dev/null || true
  rm -rf /tmp/fin-rt /tmp/fin-labwc.log /tmp/fin-bar.log /tmp/koda-panel.pid /tmp/koda-panel.mode /tmp/koda-panel.log
'

cp "${ROOTFS}"/tmp/koda2-*-final.png /workspace/build/
rm -f "${ROOTFS}"/tmp/koda2-*-final.png
ls -lh /k_live/ /workspace/build/koda2-*-final.png
