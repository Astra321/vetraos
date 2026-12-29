#!/usr/bin/env bash
# Universal Hybrid UEFI + Legacy BIOS ISO Builder for VetraOS 2.2 (Obsidian)
# Produces a single worldwide bootable ISO (works on Legacy BIOS MBR, modern UEFI x86_64,
# Ventoy, Rufus, balenaEtcher, VirtualBox, VMware, and QEMU/KVM!).
set -euo pipefail

WORK="/var/tmp/vibeos-work"
OUT="/var/tmp/vibeos-out"
STAGE="/var/tmp/vibeos-iso-stage"
ISO_TMP="/var/tmp/vetraos-2.2-universal-amd64.iso"
ISO_FINAL="/workspace/build/vetraos-2.2-universal-amd64.iso"

echo "═══════════════════════════════════════════════════════════════"
echo "  [1/4] Staging VetraOS 2.2 Universal OS recipe & UI Vault..."
echo "═══════════════════════════════════════════════════════════════"
rm -rf "$WORK" "$OUT/rootfs" "$STAGE" "$ISO_TMP"
mkdir -p "$WORK" "$OUT" "$STAGE" /workspace/build /var/cache/mkosi /var/cache/mkosi-inc

if [ -f /workspace/build/os-stage.tar ]; then
  tar -C "$WORK" -xf /workspace/build/os-stage.tar
else
  tar -C /workspace/os --exclude='.git' --exclude='node_modules' -cf - . | tar -C "$WORK" -xf -
fi

# Bake offline 24 React Bits / Shadcn UI Vault components if Python is available
if [ -f /workspace/os/build-ui-vault.py ]; then
  python3 /workspace/os/build-ui-vault.py "$WORK/mkosi.extra/usr/share/vibeos/ui-vault" || true
fi

cd "$WORK"
find . -type f \( -name "*.sh" -o -path "*/usr/local/bin/*" -o -name "mkosi.*" \) -exec sed -i 's/\r$//' {} + 2>/dev/null || true
chmod +x mkosi.postinst.chroot mkosi.extra/usr/local/bin/* 2>/dev/null || true

echo "═══════════════════════════════════════════════════════════════"
echo "  [2/4] Building VetraOS 2.2 Universal RootFS via mkosi..."
echo "═══════════════════════════════════════════════════════════════"
mkosi --force

ROOTFS="${OUT}/rootfs"
chroot "$ROOTFS" systemctl enable vetra-hw-detect.service 2>/dev/null || true

echo "═══════════════════════════════════════════════════════════════"
echo "  [3/4] Packing SquashFS (zstd) & Universal Kernel/Initrd..."
echo "═══════════════════════════════════════════════════════════════"
mkdir -p "${STAGE}/live" "${STAGE}/boot/grub"

VMLINUZ="$(ls -1 "${ROOTFS}"/boot/vmlinuz-* | sort -V | tail -n 1)"
INITRD="$(ls -1 "${ROOTFS}"/boot/initrd.img-* | sort -V | tail -n 1)"

if [ -z "$VMLINUZ" ] || [ -z "$INITRD" ]; then
  echo "ERROR: Kernel or initrd not found in ${ROOTFS}/boot/"
  exit 1
fi

cp "$VMLINUZ" "${STAGE}/live/vmlinuz"
cp "$INITRD" "${STAGE}/live/initrd"

mksquashfs "$ROOTFS" "${STAGE}/live/filesystem.squashfs" \
  -comp zstd -Xcompression-level 1 -noappend -wildcards \
  -e 'var/cache/apt/archives/*' -e 'tmp/*' -e 'var/tmp/*'

cat > "${STAGE}/boot/grub/grub.cfg" <<'EOF'
set default=0
set timeout=6

menuentry "  VetraOS 2.2 (Obsidian) — Universal Live & Install [UEFI + Legacy BIOS]" {
    linux /live/vmlinuz boot=live components quiet loglevel=3 rd.udev.log_level=3 acpi_backlight=native nvidia-drm.modeset=1
    initrd /live/initrd
}

menuentry "  VetraOS 2.2 — Safe Graphics Mode (Older / Legacy GPUs & VMs)" {
    linux /live/vmlinuz boot=live components nomodeset
    initrd /live/initrd
}

menuentry "  VetraOS 2.2 — RAM Mode (Load into RAM to Install onto Live Disk)" {
    linux /live/vmlinuz boot=live components toram quiet loglevel=3
    initrd /live/initrd
}

menuentry "  VetraOS 2.2 — Verbose Hardware Debug Boot" {
    linux /live/vmlinuz boot=live components
    initrd /live/initrd
}
EOF

echo "═══════════════════════════════════════════════════════════════"
echo "  [4/4] Creating Hybrid UEFI + Legacy BIOS ISO -> ${ISO_FINAL}"
echo "═══════════════════════════════════════════════════════════════"
cat > /tmp/xorriso-lvl3.sh <<'XEOF'
#!/bin/sh
if [ "${1:-}" = "-as" ] && [ "${2:-}" = "mkisofs" ]; then
  shift 2
  exec xorriso -as mkisofs -iso-level 3 "$@"
else
  exec xorriso -compliance iso_9660_level=3 "$@"
fi
XEOF
chmod +x /tmp/xorriso-lvl3.sh
grub-mkrescue --xorriso=/tmp/xorriso-lvl3.sh -o "$ISO_TMP" "$STAGE" -- -volid "VETRAOS_2_2"
cp "$ISO_TMP" "$ISO_FINAL"

rm -rf "$WORK" "$STAGE" "$ISO_TMP" /tmp/xorriso-lvl3.sh
ls -lh "$ISO_FINAL"
echo "✓ Universal Hybrid UEFI + Legacy BIOS VetraOS 2.2 ISO ready at ${ISO_FINAL}"
