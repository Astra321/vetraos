#!/usr/bin/env bash
# Installs the missing `login` (/bin/login) + `kbd` packages in cached rootfs, verifies
# seatd/bluetooth/login, rebuilds filesystem.squashfs, and updates K:\live\filesystem.squashfs.
set -euo pipefail

ROOTFS="/var/tmp/vibeos-out/rootfs"
SQUASH_OUT="/var/tmp/vibeos-out/filesystem.squashfs"

echo "[1/3] Installing missing login (/bin/login) & kbd packages into cached rootfs..."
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
  apt-get install -y --no-install-recommends login kbd
  apt-get clean
  systemctl enable bluetooth.service seatd.service NetworkManager.service || true
"

# Restore systemd-resolved symlink
if [ -n "$ORIG_RESOLV" ]; then
  rm -f "${ROOTFS}/etc/resolv.conf"
  ln -s "$ORIG_RESOLV" "${ROOTFS}/etc/resolv.conf"
fi

echo "Verifying /bin/login & seatd.service:"
ls -la "${ROOTFS}/bin/login" "${ROOTFS}/usr/bin/login" 2>&1 || true
cat "${ROOTFS}/usr/lib/systemd/system/seatd.service" 2>&1 || true

echo "[2/3] Re-compressing filesystem.squashfs (zstd level 1)..."
rm -f "$SQUASH_OUT"
mksquashfs "$ROOTFS" "$SQUASH_OUT" \
  -comp zstd -Xcompression-level 1 -noappend -wildcards \
  -e 'var/cache/apt/archives/*' -e 'tmp/*' -e 'var/tmp/*'

echo "[3/3] Updating K:\\live\\filesystem.squashfs..."
cp "$SQUASH_OUT" /k_live/filesystem.squashfs
ls -lh /k_live/filesystem.squashfs
echo "✓ /bin/login fixed & K:\\live\\filesystem.squashfs updated!"
