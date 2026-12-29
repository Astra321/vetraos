#!/usr/bin/env bash
# Fast repack of KodaOS 1.0 Live ISO from the cached Docker rootfs (/var/tmp/vibeos-out/rootfs).
# Installs swaybg (if missing), overlays updated Rust binaries + KodaOS brand assets + GRUB boot splash,
# compresses SquashFS (zstd-1), and writes /workspace/build/kodaos-tuf-a15-amd64.iso.
set -euo pipefail

ROOTFS="/var/tmp/vibeos-out/rootfs"
SQUASH_CACHE="/var/tmp/vibeos-out/filesystem.squashfs"
STAGE="/var/tmp/vibeos-out/iso-stage"
ISO_TMP="/var/tmp/vibeos-out/kodaos-tuf-a15-amd64.iso"
ISO_FINAL="/workspace/build/kodaos-tuf-a15-amd64.iso"

if [ ! -d "$ROOTFS" ]; then
  echo "ERROR: No cached rootfs found at $ROOTFS. Run ./scripts/build-iso.ps1 first."
  exit 1
fi

rm -rf "$STAGE" "$ISO_TMP"
mkdir -p "${STAGE}/live" "${STAGE}/boot/grub" /workspace/build

# Ensure swaybg (tiny Wayland wallpaper engine) is installed inside cached rootfs
if [ ! -x "${ROOTFS}/usr/bin/swaybg" ]; then
  echo "[0/4] Installing swaybg (Wayland 4K wallpaper daemon) inside cached rootfs..."
  cp /etc/resolv.conf "${ROOTFS}/etc/resolv.conf" 2>/dev/null || true
  chroot "$ROOTFS" bash -c "DEBIAN_FRONTEND=noninteractive apt-get update && apt-get install -y --no-install-recommends swaybg && apt-get clean" || true
fi

# Apply updated Rust binaries, KodaOS branding, wallpapers, and configs from os-stage.tar
if [ -f /workspace/build/os-stage.tar ] && [ "${SYNC_OVERLAY:-1}" = "1" ]; then
  echo "[1/4] Syncing KodaOS 1.0 Rust binaries, wallpapers, logo & configs into cached rootfs..."
  WORK="/var/tmp/vibeos-repack"
  rm -rf "$WORK"
  mkdir -p "$WORK"
  tar -C "$WORK" -xf /workspace/build/os-stage.tar

  # Strip CRLF from updated scripts/configs
  sed -i 's/\r$//' \
    "$WORK"/mkosi.extra/usr/local/bin/vibe-doctor \
    "$WORK"/mkosi.extra/usr/local/bin/vibe-exe-binfmt \
    "$WORK"/mkosi.extra/usr/local/bin/vibe-explain \
    "$WORK"/mkosi.extra/usr/local/bin/vibe-gpu \
    "$WORK"/mkosi.extra/usr/local/bin/vibe-install-dualboot \
    "$WORK"/mkosi.extra/usr/local/bin/vibe-record \
    "$WORK"/mkosi.extra/usr/local/bin/koda-wallpaper \
    "$WORK"/mkosi.extra/usr/local/bin/koda-fetch \
    "$WORK"/mkosi.extra/etc/os-release \
    "$WORK"/mkosi.extra/etc/skel/.bashrc \
    "$WORK"/mkosi.extra/etc/skel/.profile 2>/dev/null || true

  # Copy everything EXCEPT already-synced huge skills folders if they already exist in rootfs
  cp -a "$WORK/mkosi.extra/etc/." "$ROOTFS/etc/"
  cp -a "$WORK/mkosi.extra/usr/local/." "$ROOTFS/usr/local/"
  mkdir -p "$ROOTFS/usr/share/kodaos"
  if [ -d "$WORK/mkosi.extra/usr/share/kodaos" ]; then
    cp -a "$WORK/mkosi.extra/usr/share/kodaos/." "$ROOTFS/usr/share/kodaos/"
  fi
  if [ -d "$WORK/mkosi.extra/usr/share/applications" ]; then
    cp -a "$WORK/mkosi.extra/usr/share/applications/." "$ROOTFS/usr/share/applications/"
  fi

  # Sync updated /etc/skel dotfiles into user 'vibe' home directory
  cp -a "$ROOTFS/etc/skel/." "$ROOTFS/home/vibe/" || true
  chown -R 1000:1000 "$ROOTFS/home/vibe" || true

  # Update hostname to kodaos & add koda-* CLI symlinks
  echo "kodaos" > "$ROOTFS/etc/hostname"
  chmod +x "$ROOTFS"/usr/local/bin/vibe-* "$ROOTFS"/usr/local/bin/koda-* 2>/dev/null || true
  for pair in "koda-shell:vibe-shell" "koda-exe:vibe-exe" "koda-skills:vibe-skills" "koda-session:vibe-session" "koda-wizard:vibe-wizard" "koda-box:vibe-box" "koda-stack:vibe-stack" "koda-doctor:vibe-doctor" "koda-gpu:vibe-gpu" "koda-record:vibe-record" "koda-explain:vibe-explain" "koda-install-dualboot:vibe-install-dualboot"; do
    dst="${pair%%:*}"
    src="${pair#*:}"
    ln -sf "/usr/local/bin/${src}" "$ROOTFS/usr/local/bin/${dst}"
  done

  rm -rf "$WORK" "$SQUASH_CACHE"
fi

echo "[2/4] Copying kernel, initrd & KodaOS UEFI GRUB Boot Splash..."
VMLINUZ="$(ls -1 "${ROOTFS}"/boot/vmlinuz-* | sort -V | tail -n 1)"
INITRD="$(ls -1 "${ROOTFS}"/boot/initrd.img-* | sort -V | tail -n 1)"
cp "$VMLINUZ" "${STAGE}/live/vmlinuz"
cp "$INITRD" "${STAGE}/live/initrd"

if [ -f "${ROOTFS}/usr/share/kodaos/assets/boot-splash.png" ]; then
  cp "${ROOTFS}/usr/share/kodaos/assets/boot-splash.png" "${STAGE}/boot/grub/boot-splash.png"
fi

if [ ! -f "$SQUASH_CACHE" ] || [ "${RECOMPRESS:-0}" = "1" ]; then
  echo "[3/4] Compressing SquashFS (zstd level 1) -> ${SQUASH_CACHE}..."
  rm -f "$SQUASH_CACHE"
  mksquashfs "$ROOTFS" "$SQUASH_CACHE" \
    -comp zstd -Xcompression-level 1 -noappend -wildcards \
    -e 'var/cache/apt/archives/*' -e 'tmp/*' -e 'var/tmp/*'
else
  echo "[3/4] Reusing cached SquashFS (${SQUASH_CACHE})..."
fi

ln "$SQUASH_CACHE" "${STAGE}/live/filesystem.squashfs" 2>/dev/null || cp "$SQUASH_CACHE" "${STAGE}/live/filesystem.squashfs"

cat > "${STAGE}/boot/grub/grub.cfg" <<'EOF'
set default=0
set timeout=6
set gfxmode=auto
set gfxpayload=keep

insmod all_video
insmod gfxterm
insmod png
terminal_output gfxterm

if [ -f /boot/grub/boot-splash.png ]; then
    background_image /boot/grub/boot-splash.png
fi

set color_normal=light-gray/black
set color_highlight=black/light-cyan
set menu_color_normal=light-gray/black
set menu_color_highlight=black/light-cyan

menuentry "  KodaOS 1.0 (Obsidian) — ASUS TUF A15 [AMD Radeon + NVIDIA GTX 1650 · Wine 12 ntsync]" {
    linux /live/vmlinuz boot=live components quiet splash amd_pstate=active nvidia-drm.modeset=1 nvidia-drm.fbdev=1 pcie_aspm=off
    initrd /live/initrd
}

menuentry "  KodaOS 1.0 (Obsidian) — Safe Graphics Mode [nomodeset fallback]" {
    linux /live/vmlinuz boot=live components nomodeset pcie_aspm=off
    initrd /live/initrd
}

menuentry "  KodaOS 1.0 (Obsidian) — Verbose Hardware Debug Boot" {
    linux /live/vmlinuz boot=live components pcie_aspm=off
    initrd /live/initrd
}
EOF

# Wrapper injecting ISO-9660 Level 3 BEFORE grub-mkrescue adds >4 GiB filesystem.squashfs
cat > /tmp/xorriso-lvl3.sh <<'EOF'
#!/bin/sh
if [ "${1:-}" = "-as" ] && [ "${2:-}" = "mkisofs" ]; then
  shift 2
  exec xorriso -as mkisofs -iso-level 3 "$@"
else
  exec xorriso -compliance iso_9660_level=3 "$@"
fi
EOF
chmod +x /tmp/xorriso-lvl3.sh

echo "[4/4] Creating Hybrid UEFI+BIOS ISO (ISO-9660 Level 3) -> ${ISO_FINAL}..."
grub-mkrescue --xorriso=/tmp/xorriso-lvl3.sh -o "$ISO_TMP" "$STAGE" -- -volid "KODAOS_1_0"
cp "$ISO_TMP" "$ISO_FINAL"

rm -rf "$STAGE" "$ISO_TMP" /tmp/xorriso-lvl3.sh
ls -lh "$ISO_FINAL"
echo "✓ Bootable KodaOS 1.0 ISO ready at ${ISO_FINAL}"
