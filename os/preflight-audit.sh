#!/usr/bin/env bash
set -u
R="/var/tmp/vibeos-out/rootfs"

echo "=== 1. AUTOLOGIN UNIT (cat -A) ==="
cat -A "$R/etc/systemd/system/getty@tty1.service.d/autologin.conf" 2>&1 || true
ls -la "$R/sbin/agetty" "$R/usr/sbin/agetty" "$R/bin/login" "$R/usr/bin/login" 2>&1 || true

echo "=== 2. USER VIBE PASSWD/SHADOW/GROUPS ==="
grep "^vibe:" "$R/etc/passwd" "$R/etc/shadow" 2>&1 || true
grep -E "vibe|_seatd|video|render|input|sudo" "$R/etc/group" | head -n 15

echo "=== 3. HOME/VIBE FILES & PERMS ==="
ls -la "$R/home/vibe/" 2>&1 || true
ls -la "$R/home/vibe/.config/labwc/" 2>&1 || true
head -n 3 "$R/home/vibe/.profile" | cat -A

echo "=== 4. MISSING SHARED LIBS IN RUST BINARIES ==="
for b in vibe-shell vibe-session vibe-exe vibe-skills vibe-wizard vibe-box vibe-stack; do
  miss=$(chroot "$R" ldd "/usr/local/bin/$b" 2>&1 | grep "not found" || true)
  if [ -n "$miss" ]; then echo "MISSING in $b: $miss"; else echo "OK: $b"; fi
done

echo "=== 5. LABWC + SWAYBG + APPS CHECK ==="
for bin in labwc swaybg alacritty chromium code claude-desktop antigravity-app zed thunar wine nvidia-smi; do
  chroot "$R" bash -c "PATH=/usr/local/bin:/usr/bin:/bin command -v $bin || echo MISSING:$bin"
done

echo "=== 6. ASUS TUF A15 FIRMWARE CHECK ==="
ls "$R"/usr/lib/firmware/mediatek/*7961* "$R"/usr/lib/firmware/amdgpu/renoir_* 2>&1 | head -n 15

echo "=== 7. DEFAULT TARGET & ENABLED SERVICES ==="
ls -la "$R/etc/systemd/system/default.target" "$R/etc/systemd/system/multi-user.target.wants/" 2>&1 | head -n 25
