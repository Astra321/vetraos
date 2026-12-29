#!/usr/bin/env bash
set -u
R="/var/tmp/vibeos-out/rootfs"
chroot "$R" bash -c '
echo "=== PASSWD VIBE ==="
passwd -S vibe 2>&1 || true
echo "=== PAM SWAYLOCK ==="
cat /etc/pam.d/swaylock 2>&1 || true
echo "=== UNIX_CHKPWD PERMS ==="
ls -la /usr/sbin/unix_chkpwd /usr/bin/swaylock /usr/local/bin/koda-lock 2>&1 || true
echo "=== SWAYLOCK VERSION & HELP ==="
swaylock --version 2>&1 || true
swaylock --help 2>&1 | head -n 40 || true
echo "=== LOCK WALLPAPER EXISTS? ==="
ls -la /usr/share/kodaos/assets/ 2>&1 || true
echo "=== LABWC VERSION ==="
labwc --version 2>&1 || true
'
