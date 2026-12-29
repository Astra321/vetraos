#!/usr/bin/env bash
set -u
ROOTFS="/var/tmp/vibeos-out/rootfs"

mount --bind /dev "${ROOTFS}/dev"
mount --bind /dev/shm "${ROOTFS}/dev/shm" 2>/dev/null || mount -t tmpfs tmpfs "${ROOTFS}/dev/shm"
mount -t proc proc "${ROOTFS}/proc"
mount -t sysfs sys "${ROOTFS}/sys"

cleanup() {
  umount -l "${ROOTFS}/dev/shm" 2>/dev/null || true
  umount -l "${ROOTFS}/dev" 2>/dev/null || true
  umount -l "${ROOTFS}/proc" 2>/dev/null || true
  umount -l "${ROOTFS}/sys" 2>/dev/null || true
}
trap cleanup EXIT

echo "=== 1. TEST KODA-BAR & KODA-PANEL LIVE UNDER HEADLESS LABWC ==="
chroot "$ROOTFS" bash -c '
export XDG_RUNTIME_DIR=/tmp/test-rt
mkdir -p /tmp/test-rt && chmod 700 /tmp/test-rt
export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
labwc >/tmp/labwc-test.log 2>&1 &
LPID=$!
sleep 1
WS=$(ls /tmp/test-rt/wayland-* 2>/dev/null | grep -v lock | head -n1 | xargs -r basename)
echo "WAYLAND_DISPLAY=$WS"
export WAYLAND_DISPLAY="$WS"

echo "--- Testing koda-bar (3s) ---"
timeout 3 /usr/local/bin/koda-bar >/tmp/koda-bar-test.log 2>&1
echo "koda-bar exit=$? (124=running OK!)"
cat /tmp/koda-bar-test.log

for m in start hub ports ai clip qs; do
  echo "--- Testing koda-panel $m (2s) ---"
  timeout 2 /usr/local/bin/koda-panel "$m" >/tmp/koda-panel-test.log 2>&1
  echo "koda-panel $m exit=$? (124=running OK!)"
  cat /tmp/koda-panel-test.log
done

echo "--- Testing koda-toggle-panel start ---"
/usr/local/bin/koda-toggle-panel start
sleep 1
echo "pgrep koda-panel: $(pgrep -a koda-panel || echo NOT_RUNNING)"
cat /tmp/koda-panel.log 2>/dev/null || echo "NO LOG"
pkill -x koda-panel 2>/dev/null || true

echo "--- labwc-test.log ---"
cat /tmp/labwc-test.log
kill $LPID 2>/dev/null || true
rm -rf /tmp/test-rt /tmp/koda-panel*.log /tmp/koda-bar-test.log /tmp/labwc-test.log /tmp/koda-panel.mode
'

echo ""
echo "=== 2. FIND WHERE BOOT 'not found' MESSAGES COME FROM ==="
chroot "$ROOTFS" bash -c '
echo "--- Check /usr/lib/live/boot scripts for commands not in initrd ---"
INITRD=$(ls -1 /boot/initrd.img-* | sort -V | tail -n1)
mkdir -p /tmp/ird && cd /tmp/ird
unmkinitramfs "$INITRD" /tmp/ird >/dev/null 2>&1 || true
echo "Initrd top dirs:"
ls -la /tmp/ird/
echo "--- /tmp/ird/main/scripts/live-bottom or live-premount ---"
find /tmp/ird -path "*live*" -o -path "*init-*" 2>/dev/null | head -n 40
echo "--- Check /etc/rc.local, /etc/init.d, /lib/systemd/system/live* ---"
ls -la /etc/init.d/ 2>/dev/null || true
ls -la /usr/lib/systemd/system/*live* 2>/dev/null || true
echo "--- Check /etc/profile and /etc/bash.bashrc ---"
cat /etc/profile 2>/dev/null || true
echo "--- Check koda-fetch ---"
cat /usr/local/bin/koda-fetch 2>/dev/null || true
rm -rf /tmp/ird
'
