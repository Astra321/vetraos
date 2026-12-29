#!/usr/bin/env bash
# Builds the standalone UEFI GRUB bootloader (grubx64.efi) with grub.cfg embedded directly
# in (memdisk)/boot/grub/grub.cfg so $prefix NEVER leaves (memdisk) and every module/command works.
set -euo pipefail

OUT_DIR="/workspace/build/usbless"
mkdir -p "$OUT_DIR"

if [ "${GRUB_ONLY:-0}" != "1" ]; then
  ROOTFS="/var/tmp/vibeos-out/rootfs"
  echo "[1/3] Ensuring exfat, nvme, squashfs, and overlay modules are baked into initrd..."
  grep -qxF 'exfat' "${ROOTFS}/etc/initramfs-tools/modules" || echo 'exfat' >> "${ROOTFS}/etc/initramfs-tools/modules"
  grep -qxF 'nvme' "${ROOTFS}/etc/initramfs-tools/modules" || echo 'nvme' >> "${ROOTFS}/etc/initramfs-tools/modules"
  grep -qxF 'squashfs' "${ROOTFS}/etc/initramfs-tools/modules" || echo 'squashfs' >> "${ROOTFS}/etc/initramfs-tools/modules"
  grep -qxF 'overlay' "${ROOTFS}/etc/initramfs-tools/modules" || echo 'overlay' >> "${ROOTFS}/etc/initramfs-tools/modules"
  chroot "$ROOTFS" update-initramfs -u -k all

  VMLINUZ="$(ls -1 "${ROOTFS}"/boot/vmlinuz-* | sort -V | tail -n 1)"
  INITRD="$(ls -1 "${ROOTFS}"/boot/initrd.img-* | sort -V | tail -n 1)"
  cp "$VMLINUZ" "${OUT_DIR}/vmlinuz"
  cp "$INITRD" "${OUT_DIR}/initrd"
  if [ -f "${ROOTFS}/usr/share/kodaos/assets/boot-splash.png" ]; then
    cp "${ROOTFS}/usr/share/kodaos/assets/boot-splash.png" "${OUT_DIR}/boot-splash.png"
  fi
fi

echo "[GRUB] Writing self-contained grub.cfg (keeps \$prefix on memdisk)..."
cat > "${OUT_DIR}/grub.cfg" <<'EOF'
insmod part_gpt
insmod part_msdos
insmod fat
insmod exfat
insmod ntfs
insmod search
insmod search_label
insmod search_fs_file
insmod test
insmod normal
insmod linux
insmod chain
insmod all_video
insmod gfxterm
insmod png

set default=0
set timeout=6
set gfxmode=auto
set gfxpayload=keep

terminal_output gfxterm

search --no-floppy --set=root --label KODA_LIVE

if [ -f /boot/grub/boot-splash.png ]; then
    background_image /boot/grub/boot-splash.png
fi

set color_normal=light-gray/black
set color_highlight=black/light-cyan
set menu_color_normal=light-gray/black
set menu_color_highlight=black/light-cyan

menuentry "  VetraOS 2.2 — Install Permanently onto K: (22 GB Persistent NVMe · RAM Mode)" {
    search --no-floppy --set=root --label KODA_LIVE
    linux /live/vmlinuz boot=live components toram quiet loglevel=3 rd.udev.log_level=3 systemd.show_status=error vt.global_cursor_default=0 amd_pstate=active acpi_backlight=native nvidia-drm.modeset=1 nvidia-drm.fbdev=1 pcie_aspm=off
    initrd /live/initrd
}

menuentry "  VetraOS 2.2 (Obsidian) — USB-Less Live [AMD Radeon + NVIDIA GTX 1650 · Wine 12]" {
    search --no-floppy --set=root --label KODA_LIVE
    linux /live/vmlinuz boot=live components quiet loglevel=3 rd.udev.log_level=3 systemd.show_status=error vt.global_cursor_default=0 amd_pstate=active acpi_backlight=native nvidia-drm.modeset=1 nvidia-drm.fbdev=1 pcie_aspm=off
    initrd /live/initrd
}

menuentry "  VetraOS 2.0 (Obsidian) — Safe Graphics Mode [nomodeset fallback]" {
    search --no-floppy --set=root --label KODA_LIVE
    linux /live/vmlinuz boot=live components nomodeset pcie_aspm=off
    initrd /live/initrd
}

menuentry "  VetraOS 2.0 (Obsidian) — Verbose Hardware Debug Boot" {
    search --no-floppy --set=root --label KODA_LIVE
    linux /live/vmlinuz boot=live components pcie_aspm=off
    initrd /live/initrd
}

menuentry "  Return to Windows 11 Boot Manager" {
    search --no-floppy --set=win_efi --file /EFI/Microsoft/Boot/bootmgfw.efi
    chainloader ($win_efi)/EFI/Microsoft/Boot/bootmgfw.efi
}
EOF

echo "[GRUB] Building standalone grubx64.efi with grub.cfg embedded directly in (memdisk)..."
grub-mkstandalone \
  --format=x86_64-efi \
  --output="${OUT_DIR}/grubx64.efi" \
  --locales="" \
  --fonts="unicode" \
  "boot/grub/grub.cfg=${OUT_DIR}/grub.cfg"

ls -lh "${OUT_DIR}/grubx64.efi" "${OUT_DIR}/grub.cfg"
echo "✓ Fixed standalone grubx64.efi ready!"
