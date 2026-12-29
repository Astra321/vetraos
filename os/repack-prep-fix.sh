#!/usr/bin/env bash
# Fast 5-second repack of K:\live\z-vetra-2.0.squashfs (no Rust recompile needed!)
# Updates vetra-prep-disk (fixed lsblk -l PATH) + copies any missing xhost libs into delta!
set -euo pipefail

ROOTFS="/var/tmp/vibeos-out/rootfs"
DELTA="/tmp/vetra-delta"

echo "=== Checking xhost shared libs ==="
chroot "$ROOTFS" ldd /usr/bin/xhost || true

# Copy fixed script into rootfs
cp /workspace/os/mkosi.extra/usr/local/bin/vetra-prep-disk "${ROOTFS}/usr/local/bin/vetra-prep-disk"
sed -i 's/\r$//' "${ROOTFS}/usr/local/bin/vetra-prep-disk"
chmod +x "${ROOTFS}/usr/local/bin/vetra-prep-disk"

# Unpack current K:\live\z-vetra-2.0.squashfs? Even cleaner: patch directly onto a fresh copy via unsquashfs!
rm -rf "$DELTA"
unsquashfs -d "$DELTA" /k_live/z-vetra-2.0.squashfs >/dev/null
cp "${ROOTFS}/usr/local/bin/vetra-prep-disk" "${DELTA}/usr/local/bin/vetra-prep-disk"
cp /workspace/os/mkosi.extra/usr/local/bin/vetra-gparted "${DELTA}/usr/local/bin/vetra-gparted"
sed -i 's/\r$//' "${DELTA}/usr/local/bin/vetra-gparted"
chmod +x "${DELTA}/usr/local/bin/vetra-gparted" "${DELTA}/usr/local/bin/vetra-prep-disk"

# Copy any shared libraries needed by xhost (e.g. libXmuu.so.1) into delta!
mkdir -p "${DELTA}/usr/lib/x86_64-linux-gnu"
for lib in /usr/lib/x86_64-linux-gnu/libXmuu.so*; do
  [ -e "${ROOTFS}${lib}" ] && cp -a "${ROOTFS}${lib}" "${DELTA}/usr/lib/x86_64-linux-gnu/"
done
cp -a "${ROOTFS}/etc/ld.so.cache" "${DELTA}/etc/ld.so.cache"

rm -f /k_live/z-vetra-2.0.squashfs
mksquashfs "$DELTA" /k_live/z-vetra-2.0.squashfs -comp zstd -Xcompression-level 1 -noappend >/dev/null
ls -lh /k_live/
echo "=== Verified vetra-prep-disk syntax ==="
bash -n "${DELTA}/usr/local/bin/vetra-prep-disk"
bash -n "${DELTA}/usr/local/bin/vetra-gparted"
echo "✓ Repacked K:\\live\\z-vetra-2.0.squashfs in seconds!"
