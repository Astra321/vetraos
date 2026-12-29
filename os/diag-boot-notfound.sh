#!/usr/bin/env bash
set -u
ROOTFS="/var/tmp/vibeos-out/rootfs"

chroot "$ROOTFS" bash -c '
INITRD=$(ls -1 /boot/initrd.img-* | sort -V | tail -n1)
rm -rf /tmp/ird && mkdir -p /tmp/ird
unmkinitramfs "$INITRD" /tmp/ird

echo "=== 1. CHECK INITRD SCRIPTS FOR COMMANDS MISSING FROM INITRD ==="
PATH_IN_IRD="/tmp/ird/usr/bin:/tmp/ird/usr/sbin:/tmp/ird/bin:/tmp/ird/sbin"
echo "--- scripts/init-top/keymap ---"
cat /tmp/ird/scripts/init-top/keymap 2>/dev/null || true
echo "--- scripts/live ---"
head -n 60 /tmp/ird/scripts/live 2>/dev/null || true
echo "--- grep commands in /tmp/ird/usr/lib/live/boot/* ---"
for cmd in plymouth eject loadkeys setfont kbd_mode blkid udevadm losetup mount umount awk sed grep cut tr sort head tail find xargs stat df du ps killall pkill pgrep pidof fsck modprobe depmod ip ifconfig dhclient udhcpc wget curl rsync tar gzip zstd cpio dd lsblk; do
  if grep -rq "\b${cmd}\b" /tmp/ird/scripts /tmp/ird/usr/lib/live/boot 2>/dev/null; then
    if [ ! -e "/tmp/ird/usr/bin/$cmd" ] && [ ! -e "/tmp/ird/usr/sbin/$cmd" ] && [ ! -e "/tmp/ird/bin/$cmd" ] && [ ! -e "/tmp/ird/sbin/$cmd" ]; then
      echo "REFERENCED IN INITRD BUT MISSING: $cmd"
    fi
  fi
done

echo ""
echo "=== 2. CHECK /usr/lib/live/boot FOR LIVE-CONFIG / COMPONENTS ==="
grep -rn "components\|live-config\|not found" /tmp/ird/usr/lib/live/boot/ /tmp/ird/scripts/ 2>/dev/null | head -n 40

echo ""
echo "=== 3. CHECK /etc/systemd & /lib/systemd FOR MISSING EXECSTART OR WANTS ==="
for f in /etc/systemd/system/*.service /etc/systemd/system/*/*.conf /etc/systemd/system/*/*.service; do
  [ -f "$f" ] || continue
  echo "--- $f ---"
  cat "$f"
done

echo ""
echo "=== 4. CHECK /etc/modules-load.d MODULES EXIST IN /lib/modules ==="
KVER=$(basename "$INITRD" | sed "s/initrd.img-//")
echo "Kernel: $KVER"
for m in ntsync asus-nb-wmi i2c-hid-acpi btusb mt7921e nvidia-drm; do
  res=$(modprobe -d / -S "$KVER" -n -v "$m" 2>&1 || true)
  echo "modprobe $m -> $(echo "$res" | tail -n 1)"
done

rm -rf /tmp/ird
'
