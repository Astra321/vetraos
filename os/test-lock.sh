#!/usr/bin/env bash
set -u
R="/var/tmp/vibeos-out/rootfs"
mount --bind /dev "${R}/dev"
mount -t tmpfs tmpfs "${R}/dev/shm"
mount -t proc proc "${R}/proc"
mount -t sysfs sys "${R}/sys"
trap 'umount -l "${R}/dev/shm" "${R}/dev" "${R}/proc" "${R}/sys" 2>/dev/null || true' EXIT

chroot "$R" bash -c '
echo "=== /etc/pam.d/common-auth ==="
cat /etc/pam.d/common-auth 2>&1 || true
echo "=== TEST UNIX_CHKPWD FOR VIBE ==="
su - vibe -c "printf \"vibe\0\" | /usr/sbin/unix_chkpwd vibe nullok; echo EXIT=\$?"
echo "=== TEST SWAYLOCK HEADLESS IN LABWC ==="
su - vibe -c "
  export XDG_RUNTIME_DIR=/tmp/vt-lock
  mkdir -p /tmp/vt-lock && chmod 700 /tmp/vt-lock
  export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
  labwc >/tmp/vl-lock.log 2>&1 &
  LPID=\$!
  sleep 1
  export WAYLAND_DISPLAY=\$(ls /tmp/vt-lock/wayland-* 2>/dev/null | grep -v lock | head -n1 | xargs -r basename)
  swaylock -d -c 080c14 --indicator-idle-visible >/tmp/swaylock.log 2>&1 &
  SPID=\$!
  sleep 1.2
  echo \"SWAYLOCK RUNNING: \$(ps -p \$SPID -o comm= || echo DEAD)\"
  cat /tmp/swaylock.log
  kill \$SPID \$LPID 2>/dev/null || true
  rm -rf /tmp/vt-lock /tmp/vl-lock.log /tmp/swaylock.log
"
'
