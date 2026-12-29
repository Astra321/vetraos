#!/usr/bin/env bash
set -euo pipefail
R="/var/tmp/vibeos-out/rootfs"
mount --bind /dev "${R}/dev"
mount -t tmpfs tmpfs "${R}/dev/shm"
mount -t proc proc "${R}/proc"
mount -t sysfs sys "${R}/sys"
trap 'umount -l "${R}/dev/shm" "${R}/dev" "${R}/proc" "${R}/sys" 2>/dev/null || true' EXIT

chroot "$R" bash -c '
  echo "=== LDD CHECK ==="
  ldd /usr/local/bin/koda-panel | grep -iE "not found|libc\.so" || true
  export XDG_RUNTIME_DIR=/tmp/vt
  mkdir -p /tmp/vt && chmod 700 /tmp/vt
  export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 ICED_BACKEND=tiny-skia
  labwc >/tmp/vl.log 2>&1 &
  LPID=$!
  sleep 1
  export WAYLAND_DISPLAY=$(ls /tmp/vt/wayland-* 2>/dev/null | grep -v lock | head -n1 | xargs -r basename)
  /usr/local/bin/koda-wallpaper obsidian &
  /usr/local/bin/koda-bar >/tmp/vb.log 2>&1 &
  BPID=$!
  sleep 1
  /usr/local/bin/koda-panel ai >/tmp/vp.log 2>&1 &
  PPID2=$!
  sleep 2
  grim /tmp/vetra2-ai-test.png
  kill $PPID2 $BPID $LPID 2>/dev/null || true
  echo "=== PANEL LOG ==="
  cat /tmp/vp.log || true
  echo "=== BAR LOG ==="
  cat /tmp/vb.log || true
  rm -rf /tmp/vt /tmp/vl.log /tmp/vb.log /tmp/vp.log /tmp/koda-panel.pid /tmp/koda-panel.mode
'
cp "${R}/tmp/vetra2-ai-test.png" /workspace/build/vetra2-ai.png
rm -f "${R}/tmp/vetra2-ai-test.png"
