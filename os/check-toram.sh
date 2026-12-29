#!/usr/bin/env bash
set -u
R="/var/tmp/vibeos-out/rootfs"
echo "=== 1. ROOTFS UNPACKED SIZE ==="
du -sh "$R" 2>/dev/null || true
echo "=== 2. CHECK 9990-toram-todisk.sh ==="
sed -n '1,100p' "${R}/usr/lib/live/boot/9990-toram-todisk.sh" 2>/dev/null || true
echo "=== 3. CHECK GRUB-MKSTANDALONE IN ROOTFS ==="
chroot "$R" which grub-mkstandalone grub-mkimage efibootmgr mkfs.btrfs rsync 2>&1 || true
