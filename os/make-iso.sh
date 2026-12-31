#!/usr/bin/env bash
# Universal Hybrid UEFI + Legacy BIOS ISO Builder for VetraOS (Obsidian)
# Produces a single worldwide bootable ISO (works on Legacy BIOS MBR, modern UEFI x86_64,
# Ventoy, Rufus, balenaEtcher, VirtualBox, VMware, and QEMU/KVM!).
set -euo pipefail

WORK="/var/tmp/vibeos-work"
OUT="/var/tmp/vibeos-out"
STAGE="/var/tmp/vibeos-iso-stage"
# The version comes from Cargo.toml only; everything below is stamped with it
VERSION="$(sed -n 's/^version = "\([0-9.]*\)"\r\{0,1\}$/\1/p' /workspace/Cargo.toml | head -n 1)"
if [ -z "$VERSION" ]; then
  echo "ERROR: No version found in /workspace/Cargo.toml"
  exit 1
fi
COMMIT="$(git -c safe.directory=/workspace -C /workspace rev-parse --short=7 HEAD 2>/dev/null || echo base-iso)"
ISO_TMP="/var/tmp/vetraos-${VERSION}-universal-amd64.iso"
ISO_FINAL="/workspace/build/vetraos-${VERSION}-universal-amd64.iso"
XORRISO_WRAP="$(mktemp /tmp/xorriso-lvl3.XXXXXX.sh)"
trap 'rm -rf "$WORK" "$STAGE" "$ISO_TMP" "$XORRISO_WRAP"' EXIT

for req_bin in mkosi mksquashfs grub-mkrescue xorriso mformat; do
  if ! command -v "$req_bin" >/dev/null 2>&1; then
    echo "ERROR: Missing required ISO build tool: $req_bin"
    exit 1
  fi
done

echo "═══════════════════════════════════════════════════════════════"
echo "  [1/4] Staging VetraOS ${VERSION} Universal OS recipe & UI Vault..."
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
# Files from Windows or a Docker mount arrive writable for everybody. In the image, that would let
# any program replace system scripts that run as root.
find mkosi.extra -type d -exec chmod 0755 {} +
find mkosi.extra -type f -exec chmod 0644 {} +
chmod 0755 mkosi.postinst.chroot mkosi.extra/usr/local/bin/* mkosi.extra/usr/share/vibeos/jarvis/*.py

# Stop here rather than ship a desktop without its dock, or with an empty file in its place
MISSING=()
for b in koda-bar koda-panel vetra-ai-studio vetra-jarvis-hud vetra-files vetra-install-gui vibe-shell vibe-session vibe-skills vibe-exe koda-rewind vibe-stack vibe-box vibe-wizard; do
  [ "$(head -c 4 "mkosi.extra/usr/local/bin/$b" 2>/dev/null | od -An -tx1 | tr -d ' \n')" = "7f454c46" ] || MISSING+=("$b")
done
if [ "${#MISSING[@]}" -gt 0 ]; then
  echo "ERROR: These programs are missing or not Linux binaries: ${MISSING[*]}"
  echo "Run scripts/build-rust.ps1 first."
  exit 1
fi

echo "$VERSION Obsidian ($COMMIT)" > mkosi.extra/etc/vetraos-version
echo "$COMMIT" > mkosi.extra/etc/vetraos-commit
sed -i -E "s/[0-9]+(\.[0-9]+)+ \(Obsidian\)/$VERSION (Obsidian)/; s/^VERSION_ID=.*/VERSION_ID=\"$VERSION\"/" mkosi.extra/etc/os-release

echo "═══════════════════════════════════════════════════════════════"
echo "  [2/4] Building VetraOS ${VERSION} Universal RootFS via mkosi..."
echo "═══════════════════════════════════════════════════════════════"
mkosi --force

ROOTFS="${OUT}/rootfs"
chroot "$ROOTFS" systemctl enable vetra-hw-detect.service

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

cat > "${STAGE}/boot/grub/grub.cfg" <<EOF
set default=0
set timeout=6

menuentry "  VetraOS ${VERSION} (Obsidian) - Universal Live & Install [UEFI + Legacy BIOS]" {
    linux /live/vmlinuz boot=live components quiet loglevel=3 rd.udev.log_level=3 nvidia-drm.modeset=1
    initrd /live/initrd
}

menuentry "  VetraOS ${VERSION} - Safe Graphics Mode (Older / Legacy GPUs & VMs)" {
    linux /live/vmlinuz boot=live components nomodeset
    initrd /live/initrd
}

menuentry "  VetraOS ${VERSION} - RAM Mode (Load into RAM to Install onto Live Disk)" {
    linux /live/vmlinuz boot=live components toram quiet loglevel=3
    initrd /live/initrd
}

menuentry "  VetraOS ${VERSION} - Verbose Hardware Debug Boot" {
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
grub-mkrescue --xorriso="$XORRISO_WRAP" -o "$ISO_TMP" "$STAGE" -- -volid "VETRAOS_${VERSION//./_}"
cp "$ISO_TMP" "$ISO_FINAL"
(cd "$(dirname "$ISO_FINAL")" && sha256sum "$(basename "$ISO_FINAL")" > "$(basename "$ISO_FINAL").sha256")

ls -lh "$ISO_FINAL"
echo "✓ Universal Hybrid UEFI + Legacy BIOS VetraOS ${VERSION} ISO ready at ${ISO_FINAL}"
