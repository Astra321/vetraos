#!/usr/bin/env bash
# Universal Hybrid UEFI + Legacy BIOS ISO Builder for VetraOS 2.2 (Obsidian)
# Produces a single worldwide bootable ISO (works on Legacy BIOS MBR, modern UEFI x86_64,
# Ventoy, Rufus, balenaEtcher, VirtualBox, VMware, and QEMU/KVM!).
set -euo pipefail

WORK="/var/tmp/vibeos-work"
OUT="/var/tmp/vibeos-out"
STAGE="/var/tmp/vibeos-iso-stage"
ISO_TMP="/var/tmp/vetraos-2.6-universal-amd64.iso"
ISO_FINAL="/workspace/build/vetraos-2.6-universal-amd64.iso"
XORRISO_WRAP="$(mktemp /tmp/xorriso-lvl3.XXXXXX.sh)"
trap 'rm -rf "$WORK" "$STAGE" "$ISO_TMP" "$XORRISO_WRAP"' EXIT

for req_bin in mkosi mksquashfs grub-mkrescue xorriso mformat; do
  if ! command -v "$req_bin" >/dev/null 2>&1; then
    echo "ERROR: Missing required ISO build tool: $req_bin"
    exit 1
  fi
done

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
# Strip CR from text scripts/configs ONLY — NEVER corrupt compiled ELF binaries in usr/local/bin!
while IFS= read -r -d '' f; do
  [ "$(head -c 4 "$f" | od -An -tx1 | tr -d ' \n')" = "7f454c46" ] && continue
  sed -i 's/\r$//' "$f"
done < <(find . -type f \( -name "*.sh" -o -name "*.py" -o -name "*.conf" -o -name "*.service" -o -name "*.timer" -o -name "*.rules" -o -name "*.desktop" -o -name "*.xml" -o -name ".bashrc" -o -name ".profile" -o -name "mkosi.*" -o -path "*/usr/local/bin/*" \) -print0)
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

menuentry "  VetraOS 2.6 (Obsidian) — Universal Live & Install [UEFI + Legacy BIOS]" {
    linux /live/vmlinuz boot=live components quiet loglevel=3 rd.udev.log_level=3 nvidia-drm.modeset=1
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
cat > "$XORRISO_WRAP" <<'XEOF'
#!/bin/sh
if [ "${1:-}" = "-as" ] && [ "${2:-}" = "mkisofs" ]; then
  shift 2
  exec xorriso -as mkisofs -iso-level 3 "$@"
else
  exec xorriso -compliance iso_9660_level=3 "$@"
fi
XEOF
chmod +x "$XORRISO_WRAP"
grub-mkrescue --xorriso="$XORRISO_WRAP" -o "$ISO_TMP" "$STAGE" -- -volid "VETRAOS_2_6"
cp "$ISO_TMP" "$ISO_FINAL"

ls -lh "$ISO_FINAL"
echo "✓ Universal Hybrid UEFI + Legacy BIOS VetraOS 2.6 ISO ready at ${ISO_FINAL}"
