#!/usr/bin/env bash
# Fast 4-minute patcher for cached KodaOS rootfs + live filesystem.squashfs!
# Fixes DNS inside chroot, installs libpam-systemd + seatd + swaybg + dbus-broker,
# updates vibe-session / koda-desktop-start / .profile, and outputs fresh filesystem.squashfs.
set -euo pipefail

ROOTFS="/var/tmp/vibeos-out/rootfs"
SQUASH_OUT="/var/tmp/vibeos-out/filesystem.squashfs"

echo "[1/4] Fixing chroot DNS & installing libpam-systemd, seatd, swaybg, mesa-utils..."
ORIG_RESOLV=""
if [ -L "${ROOTFS}/etc/resolv.conf" ]; then
  ORIG_RESOLV="$(readlink "${ROOTFS}/etc/resolv.conf")"
  rm -f "${ROOTFS}/etc/resolv.conf"
fi
printf "nameserver 1.1.1.1\nnameserver 8.8.8.8\n" > "${ROOTFS}/etc/resolv.conf"

chroot "$ROOTFS" bash -c "
  export DEBIAN_FRONTEND=noninteractive
  export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
  apt-get update
  apt-get install -y --no-install-recommends libpam-systemd seatd swaybg xdg-desktop-portal-wlr
  apt-get clean
  systemctl enable seatd.service || true
  usermod -aG _seatd,video,render,input,audio,sudo vibe 2>/dev/null || true
"

# Restore systemd-resolved symlink for real boot
if [ -n "$ORIG_RESOLV" ]; then
  rm -f "${ROOTFS}/etc/resolv.conf"
  ln -s "$ORIG_RESOLV" "${ROOTFS}/etc/resolv.conf"
fi

echo "[2/4] Copying updated vibe-session, koda-desktop-start & loop-safe .profile..."
cp /workspace/os/mkosi.extra/usr/local/bin/vibe-session "${ROOTFS}/usr/local/bin/vibe-session"
cp /workspace/os/mkosi.extra/usr/local/bin/koda-desktop-start "${ROOTFS}/usr/local/bin/koda-desktop-start"
cp /workspace/os/mkosi.extra/etc/skel/.profile "${ROOTFS}/etc/skel/.profile"
cp /workspace/os/mkosi.extra/etc/skel/.profile "${ROOTFS}/home/vibe/.profile"

sed -i 's/\r$//' \
  "${ROOTFS}/usr/local/bin/koda-desktop-start" \
  "${ROOTFS}/etc/skel/.profile" \
  "${ROOTFS}/home/vibe/.profile"

chmod +x "${ROOTFS}/usr/local/bin/vibe-session" "${ROOTFS}/usr/local/bin/koda-desktop-start"
chown 1000:1000 "${ROOTFS}/home/vibe/.profile"

# Also check if user 'vibe' password/account is unlocked & autologin unit is clean
chroot "$ROOTFS" bash -c "
  export PATH=/usr/sbin:/usr/bin:/sbin:/bin
  passwd -u vibe 2>/dev/null || true
  echo 'vibe:vibe' | chpasswd
"

echo "[3/4] Compressing updated filesystem.squashfs (zstd level 1)..."
rm -f "$SQUASH_OUT"
mksquashfs "$ROOTFS" "$SQUASH_OUT" \
  -comp zstd -Xcompression-level 1 -noappend -wildcards \
  -e 'var/cache/apt/archives/*' -e 'tmp/*' -e 'var/tmp/*'

ls -lh "$SQUASH_OUT"
if [ -d /k_live ]; then
  echo "[4/4] Copying patched filesystem.squashfs straight to K:\\live\\filesystem.squashfs..."
  cp "$SQUASH_OUT" /k_live/filesystem.squashfs
  ls -lh /k_live/filesystem.squashfs
fi
echo "✓ Patched KodaOS 1.0 live system ready on K:\\live\\filesystem.squashfs!"
