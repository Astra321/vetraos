#!/usr/bin/env bash
set -euo pipefail
ROOTFS="/var/tmp/vibeos-out/rootfs"

echo "=== CHECK OVERLAY LOWERDIR ORDER ==="
grep -n -C 5 "lowerdir\|rofslist\|overlay" "${ROOTFS}/usr/lib/live/boot/9990-overlay.sh" | tail -n 35 || true

echo "=== SCREENSHOT CURSOR-ANCHORED RIGHT-CLICK MENU & SNUG PANELS ==="
mount --bind /dev "${ROOTFS}/dev"
mount -t tmpfs tmpfs "${ROOTFS}/dev/shm"
mount -t proc proc "${ROOTFS}/proc"
mount -t sysfs sys "${ROOTFS}/sys"
trap 'umount -l "${ROOTFS}/dev/shm" "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true' EXIT

chroot "$ROOTFS" bash -c '
  export XDG_RUNTIME_DIR=/tmp/snug-rt
  mkdir -p /tmp/snug-rt && chmod 700 /tmp/snug-rt
  export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
  labwc >/tmp/snug-labwc.log 2>&1 &
  LPID=$!
  sleep 1
  export WAYLAND_DISPLAY=$(ls /tmp/snug-rt/wayland-* 2>/dev/null | grep -v lock | head -n1 | xargs -r basename)
  /usr/local/bin/koda-wallpaper obsidian &
  /usr/local/bin/koda-bar >/tmp/snug-bar.log 2>&1 &
  BPID=$!
  sleep 1
  # Simulate right-click directly over VS Code icon (x=485 on 1280px headless screen)
  KODA_ANCHOR_X=485 /usr/local/bin/koda-panel "ctx:vscode:1" >/tmp/snug-p.log 2>&1 &
  PPID2=$!
  sleep 1
  grim /tmp/snug-ctx.png
  kill $PPID2 2>/dev/null || true
  sleep 0.2
  /usr/local/bin/koda-panel qs >/tmp/snug-p.log 2>&1 &
  PPID3=$!
  sleep 1
  grim /tmp/snug-qs.png
  kill $PPID3 $BPID $LPID 2>/dev/null || true
  rm -rf /tmp/snug-rt /tmp/snug-labwc.log /tmp/snug-bar.log /tmp/snug-p.log /tmp/koda-panel.pid /tmp/koda-panel.mode
'
cp "${ROOTFS}/tmp/snug-ctx.png" /workspace/build/snug-ctx.png
cp "${ROOTFS}/tmp/snug-qs.png" /workspace/build/snug-qs.png
rm -f "${ROOTFS}/tmp/snug-ctx.png" "${ROOTFS}/tmp/snug-qs.png"
