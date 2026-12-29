#!/usr/bin/env bash
# Installs Papirus-Dark icons, deploys true Wayland wlr-layer-shell koda-bar & koda-panel,
# applies KodaOS Obsidian labwc window theme + GTK dark mode, and updates K:\live\filesystem.squashfs.
set -euo pipefail

ROOTFS="/var/tmp/vibeos-out/rootfs"
SQUASH_OUT="/var/tmp/vibeos-out/filesystem.squashfs"

echo "[1/4] Installing papirus-icon-theme & adwaita-icon-theme inside cached rootfs..."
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
  apt-get install -y --no-install-recommends papirus-icon-theme adwaita-icon-theme
  apt-get clean
"

if [ -n "$ORIG_RESOLV" ]; then
  rm -f "${ROOTFS}/etc/resolv.conf"
  ln -s "$ORIG_RESOLV" "${ROOTFS}/etc/resolv.conf"
fi

echo "[2/4] Deploying native Wayland koda-bar, koda-panel, Obsidian labwc theme & dark GTK configs..."
for bin in koda-bar koda-panel koda-toggle-panel koda-desktop-start; do
  cp "/workspace/os/mkosi.extra/usr/local/bin/${bin}" "${ROOTFS}/usr/local/bin/${bin}"
  chmod +x "${ROOTFS}/usr/local/bin/${bin}"
done
sed -i 's/\r$//' "${ROOTFS}/usr/local/bin/koda-toggle-panel" "${ROOTFS}/usr/local/bin/koda-desktop-start"

mkdir -p "${ROOTFS}/etc/skel/.config/labwc" "${ROOTFS}/etc/skel/.config/gtk-3.0" "${ROOTFS}/etc/skel/.config/gtk-4.0"
mkdir -p "${ROOTFS}/home/vibe/.config/labwc" "${ROOTFS}/home/vibe/.config/gtk-3.0" "${ROOTFS}/home/vibe/.config/gtk-4.0"

cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/rc.xml "${ROOTFS}/etc/skel/.config/labwc/rc.xml"
cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/themerc-override "${ROOTFS}/etc/skel/.config/labwc/themerc-override"
cp /workspace/os/mkosi.extra/etc/skel/.config/gtk-3.0/settings.ini "${ROOTFS}/etc/skel/.config/gtk-3.0/settings.ini"
cp /workspace/os/mkosi.extra/etc/skel/.config/gtk-4.0/settings.ini "${ROOTFS}/etc/skel/.config/gtk-4.0/settings.ini"

cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/rc.xml "${ROOTFS}/home/vibe/.config/labwc/rc.xml"
cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/themerc-override "${ROOTFS}/home/vibe/.config/labwc/themerc-override"
cp /workspace/os/mkosi.extra/etc/skel/.config/gtk-3.0/settings.ini "${ROOTFS}/home/vibe/.config/gtk-3.0/settings.ini"
cp /workspace/os/mkosi.extra/etc/skel/.config/gtk-4.0/settings.ini "${ROOTFS}/home/vibe/.config/gtk-4.0/settings.ini"

sed -i 's/\r$//' \
  "${ROOTFS}/home/vibe/.config/labwc/rc.xml" \
  "${ROOTFS}/home/vibe/.config/labwc/themerc-override" \
  "${ROOTFS}/home/vibe/.config/gtk-3.0/settings.ini" \
  "${ROOTFS}/home/vibe/.config/gtk-4.0/settings.ini"

chown -R 1000:1000 "${ROOTFS}/home/vibe/.config"

echo "Verifying shared libraries on koda-bar & koda-panel:"
for b in koda-bar koda-panel; do
  miss=$(chroot "$ROOTFS" ldd "/usr/local/bin/$b" 2>&1 | grep "not found" || true)
  if [ -n "$miss" ]; then echo "MISSING in $b: $miss"; exit 1; else echo "OK: $b"; fi
done

echo "[3/4] Compressing updated filesystem.squashfs (zstd level 1)..."
rm -f "$SQUASH_OUT"
mksquashfs "$ROOTFS" "$SQUASH_OUT" \
  -comp zstd -Xcompression-level 1 -noappend -wildcards \
  -e 'var/cache/apt/archives/*' -e 'tmp/*' -e 'var/tmp/*'

echo "[4/4] Updating K:\\live\\filesystem.squashfs..."
cp "$SQUASH_OUT" /k_live/filesystem.squashfs
ls -lh /k_live/filesystem.squashfs
echo "✓ KodaOS 1.1 Native Wayland Layer-Shell UI ready on K:\\live\\filesystem.squashfs!"
