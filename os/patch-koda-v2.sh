#!/usr/bin/env bash
# Fast 2-minute sync of all 8 upgraded KodaOS Rust binaries straight into cached rootfs + K:\live\filesystem.squashfs!
set -euo pipefail

ROOTFS="/var/tmp/vibeos-out/rootfs"
SQUASH_OUT="/var/tmp/vibeos-out/filesystem.squashfs"

echo "[1/3] Updating all 8 KodaOS Rust binaries inside cached rootfs..."
for bin in vibe-shell vibe-exe vibe-skills vibe-session vibe-wizard vibe-box vibe-stack koda-rewind; do
  cp "/workspace/os/mkosi.extra/usr/local/bin/${bin}" "${ROOTFS}/usr/local/bin/${bin}"
  chmod +x "${ROOTFS}/usr/local/bin/${bin}"
done

# Refresh koda-* symlinks
for pair in "koda-shell:vibe-shell" "koda-exe:vibe-exe" "koda-skills:vibe-skills" "koda-session:vibe-session" "koda-wizard:vibe-wizard" "koda-box:vibe-box" "koda-stack:vibe-stack"; do
  dst="${pair%%:*}"
  src="${pair#*:}"
  ln -sf "/usr/local/bin/${src}" "${ROOTFS}/usr/local/bin/${dst}"
done

echo "[2/3] Compressing updated filesystem.squashfs (zstd level 1)..."
rm -f "$SQUASH_OUT"
mksquashfs "$ROOTFS" "$SQUASH_OUT" \
  -comp zstd -Xcompression-level 1 -noappend -wildcards \
  -e 'var/cache/apt/archives/*' -e 'tmp/*' -e 'var/tmp/*'

echo "[3/3] Updating K:\\live\\filesystem.squashfs..."
cp "$SQUASH_OUT" /k_live/filesystem.squashfs
ls -lh /k_live/filesystem.squashfs
echo "✓ KodaOS 1.0 One-of-a-Kind Edition updated on K:\\live\\filesystem.squashfs!"
