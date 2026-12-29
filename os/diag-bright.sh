#!/usr/bin/env bash
set -u
R="/var/tmp/vibeos-out/rootfs"
chroot "$R" bash -c '
echo "=== BRIGHTNESSCTL ==="
which brightnessctl 2>&1 || true
ls -la /usr/bin/brightnessctl 2>&1 || true
echo "=== UDEV RULES ==="
ls -la /etc/udev/rules.d/ /usr/lib/udev/rules.d/*back* /usr/lib/udev/rules.d/*bright* 2>&1 || true
cat /usr/lib/udev/rules.d/*bright* /usr/lib/udev/rules.d/*back* /etc/udev/rules.d/*back* 2>&1 || true
echo "=== VIBE GROUPS ==="
id vibe 2>&1 || true
echo "=== GRUB K: CONFIG ==="
'
cat /k_live/../EFI/kodaos/grub.cfg 2>/dev/null || true
