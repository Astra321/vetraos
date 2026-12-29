#!/usr/bin/env bash
set -u
ROOTFS="/var/tmp/vibeos-out/rootfs"

echo "=== 1. CHECK ICED_LAYERSHELL MULTI-WINDOW API ==="
LS_DIR=$(ls -d /usr/local/cargo/registry/src/*/iced_layershell-0.13.4 2>/dev/null | head -n1 || true)
echo "LS_DIR=$LS_DIR"
if [ -n "$LS_DIR" ]; then
  ls -la "$LS_DIR/src/"
  grep -n "pub trait\|pub fn" "$LS_DIR/src/lib.rs" "$LS_DIR/src/multi_window.rs" "$LS_DIR/src/multi_window/"*.rs 2>/dev/null | head -n 40
fi

echo ""
echo "=== 2. CHECK WAYLAND-CLIENT / PROTOCOLS IN CARGO CACHE ==="
ls -d /usr/local/cargo/registry/src/*/wayland-* 2>/dev/null || true

echo ""
echo "=== 3. AUDIT INITRD & LIVE-BOOT FOR 'not found' CAUSES ==="
INITRD=$(ls -1 "${ROOTFS}"/boot/initrd.img-* | sort -V | tail -n1)
mkdir -p /tmp/ird
unmkinitramfs "$INITRD" /tmp/ird >/dev/null 2>&1 || true

echo "--- Commands called in /scripts/live* & /usr/lib/live/boot/* ---"
# Check /tmp/ird/scripts/init-top/keymap and live scripts for missing binaries
cat /tmp/ird/scripts/init-top/keymap 2>/dev/null || true
echo "--- Check /tmp/ird/etc/console-setup or keymaps ---"
ls -la /tmp/ird/etc/ 2>/dev/null || true
echo "--- Check which binaries live-boot scripts reference that might be missing in initrd ---"
grep -rn "plymouth\|eject\|dialog\|whiptail\|fsck\|lvm\|mdadm\|cryptsetup\|dmraid\|iscsi\|curl\|wget\|cifs\|nfs\|rsync\|awk\|sed\|grep\|cut\|tr\|sort\|head\|tail\|tee\|stat\|find\|xargs\|udevadm\|blkid\|losetup\|modprobe\|mount" /tmp/ird/usr/lib/live/boot/ 2>/dev/null | head -n 40
echo "--- Check /tmp/ird/usr/bin busybox applets vs missing ---"
chroot /tmp/ird /usr/bin/busybox --list 2>/dev/null | tr '\n' ' '; echo ""
echo "--- Check kernel cmdline & systemd units that print not found ---"
chroot "$ROOTFS" bash -c '
  systemctl list-unit-files --state=enabled 2>/dev/null || ls -la /etc/systemd/system/*.wants/ 2>/dev/null
  echo "--- Check getty@tty1 autologin.conf ---"
  cat /etc/systemd/system/getty@tty1.service.d/autologin.conf 2>/dev/null || true
  echo "--- Check /etc/fstab ---"
  cat /etc/fstab 2>/dev/null || true
  echo "--- Check /etc/modules-load.d/* ---"
  head -n 20 /etc/modules-load.d/* /etc/modprobe.d/* 2>/dev/null || true
  echo "--- Check /usr/lib/live/boot/9990-main.sh & 9990-misc-helpers.sh around errors ---"
  grep -n "not found\|command not found\|No such file" /usr/lib/live/boot/* 2>/dev/null | head -n 30
'
rm -rf /tmp/ird

echo ""
echo "=== 4. SCREENSHOT KODA-BAR + KODA-PANEL START IN HEADLESS LABWC ==="
mount --bind /dev "${ROOTFS}/dev"
mount -t tmpfs tmpfs "${ROOTFS}/dev/shm"
mount -t proc proc "${ROOTFS}/proc"
mount -t sysfs sys "${ROOTFS}/sys"
trap 'umount -l "${ROOTFS}/dev/shm" "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true' EXIT

chroot "$ROOTFS" bash -c '
  export XDG_RUNTIME_DIR=/tmp/test-rt
  mkdir -p /tmp/test-rt && chmod 700 /tmp/test-rt
  export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
  labwc >/tmp/labwc-s.log 2>&1 &
  LPID=$!
  sleep 1
  export WAYLAND_DISPLAY=$(ls /tmp/test-rt/wayland-* 2>/dev/null | grep -v lock | head -n1 | xargs -r basename)
  /usr/local/bin/koda-wallpaper obsidian &
  /usr/local/bin/koda-bar >/tmp/bar-s.log 2>&1 &
  BPID=$!
  sleep 2
  /usr/local/bin/koda-panel start >/tmp/panel-s.log 2>&1 &
  PPID2=$!
  sleep 2
  grim /tmp/koda-shot.png 2>&1 || echo "grim failed"
  ls -lh /tmp/koda-shot.png 2>/dev/null || true
  echo "--- bar-s.log ---"; cat /tmp/bar-s.log
  echo "--- panel-s.log ---"; cat /tmp/panel-s.log
  echo "--- labwc-s.log ---"; cat /tmp/labwc-s.log
  kill $PPID2 $BPID $LPID 2>/dev/null || true
  rm -rf /tmp/test-rt /tmp/bar-s.log /tmp/panel-s.log /tmp/labwc-s.log
'
cp "${ROOTFS}/tmp/koda-shot.png" /workspace/build/koda-shot.png 2>/dev/null || true
rm -f "${ROOTFS}/tmp/koda-shot.png"
