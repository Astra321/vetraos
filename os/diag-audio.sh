#!/usr/bin/env bash
set -u
R="/var/tmp/vibeos-out/rootfs"

chroot "$R" bash -c '
echo "=== 1. AUDIO PACKAGES ==="
dpkg -l | grep -iE "pipewire|wireplumber|pulse|alsa|spa|ucm|sof|audio" || true

echo ""
echo "=== 2. AUDIO BINARIES ==="
for c in pipewire pipewire-pulse wireplumber wpctl pactl aplay amixer alsactl pavucontrol; do
  printf "  %-18s: %s\n" "$c" "$(command -v "$c" 2>/dev/null || echo MISSING)"
done

echo ""
echo "=== 3. USER GROUPS FOR VIBE ==="
id vibe || true

echo ""
echo "=== 4. SYSTEMD USER UNITS FOR PIPEWIRE / WIREPLUMBER ==="
ls -la /etc/systemd/user/ /etc/systemd/user/*.wants/ /usr/lib/systemd/user/*pipewire* /usr/lib/systemd/user/*wireplumber* 2>/dev/null || true

echo ""
echo "=== 5. MODPROBE & ALSA / PIPEWIRE CONFIGS ==="
cat /etc/modprobe.d/vibeos-tuf-a15.conf 2>/dev/null || true
ls -la /usr/share/alsa/ucm2/ /etc/pipewire/ /usr/share/pipewire/ 2>/dev/null | head -n 40
'
