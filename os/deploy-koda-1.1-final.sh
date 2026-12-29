#!/usr/bin/env bash
set -euo pipefail

ROOTFS="/var/tmp/vibeos-out/rootfs"
SQUASH_OUT="/var/tmp/vibeos-out/filesystem.squashfs"

echo "[1/4] Building final polished koda-bar & koda-panel binaries..."
cd /workspace
cargo build --release -p vibe-shell --bin koda-bar --bin koda-panel
cp /var/tmp/vibeos-target/release/koda-bar /workspace/os/mkosi.extra/usr/local/bin/koda-bar
cp /var/tmp/vibeos-target/release/koda-panel /workspace/os/mkosi.extra/usr/local/bin/koda-panel

echo "[2/4] Deploying binaries, 13 high-res app icons, and OS-wide Obsidian theme..."
mkdir -p "${ROOTFS}/usr/share/kodaos/icons" "${ROOTFS}/etc/sysctl.d"
cp -f /workspace/os/mkosi.extra/usr/share/kodaos/icons/*.png "${ROOTFS}/usr/share/kodaos/icons/"

for bin in koda-bar koda-panel koda-toggle-panel; do
  cp "/workspace/os/mkosi.extra/usr/local/bin/${bin}" "${ROOTFS}/usr/local/bin/${bin}"
  chmod +x "${ROOTFS}/usr/local/bin/${bin}"
done
sed -i 's/\r$//' "${ROOTFS}/usr/local/bin/koda-toggle-panel"

cp /workspace/os/mkosi.extra/etc/sysctl.d/20-quiet-printk.conf "${ROOTFS}/etc/sysctl.d/20-quiet-printk.conf"
sed -i 's/\r$//' "${ROOTFS}/etc/sysctl.d/20-quiet-printk.conf"

for home_base in "${ROOTFS}/etc/skel" "${ROOTFS}/home/vibe"; do
  mkdir -p "${home_base}/.config/labwc" "${home_base}/.config/gtk-3.0" "${home_base}/.config/gtk-4.0" "${home_base}/.config/alacritty"
  cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/rc.xml "${home_base}/.config/labwc/rc.xml"
  cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/menu.xml "${home_base}/.config/labwc/menu.xml"
  cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/themerc-override "${home_base}/.config/labwc/themerc-override"
  cp /workspace/os/mkosi.extra/etc/skel/.config/gtk-3.0/settings.ini "${home_base}/.config/gtk-3.0/settings.ini"
  cp /workspace/os/mkosi.extra/etc/skel/.config/gtk-3.0/gtk.css "${home_base}/.config/gtk-3.0/gtk.css"
  cp /workspace/os/mkosi.extra/etc/skel/.config/gtk-4.0/settings.ini "${home_base}/.config/gtk-4.0/settings.ini"
  cp /workspace/os/mkosi.extra/etc/skel/.config/gtk-4.0/gtk.css "${home_base}/.config/gtk-4.0/gtk.css"
  cp /workspace/os/mkosi.extra/etc/skel/.config/alacritty/alacritty.toml "${home_base}/.config/alacritty/alacritty.toml"
  sed -i 's/\r$//' \
    "${home_base}/.config/labwc/rc.xml" \
    "${home_base}/.config/labwc/menu.xml" \
    "${home_base}/.config/labwc/themerc-override" \
    "${home_base}/.config/gtk-3.0/settings.ini" \
    "${home_base}/.config/gtk-3.0/gtk.css" \
    "${home_base}/.config/gtk-4.0/settings.ini" \
    "${home_base}/.config/gtk-4.0/gtk.css" \
    "${home_base}/.config/alacritty/alacritty.toml"
done
chown -R 1000:1000 "${ROOTFS}/home/vibe/.config"

for b in koda-bar koda-panel; do
  miss=$(chroot "$ROOTFS" ldd "/usr/local/bin/$b" 2>&1 | grep "not found" || true)
  if [ -n "$miss" ]; then echo "MISSING in $b: $miss"; exit 1; else echo "OK: $b"; fi
done

echo "[3/4] Running live headless labwc verification of all 6 panels..."
mount --bind /dev "${ROOTFS}/dev"
mount -t tmpfs tmpfs "${ROOTFS}/dev/shm"
mount -t proc proc "${ROOTFS}/proc"
mount -t sysfs sys "${ROOTFS}/sys"
trap 'umount -l "${ROOTFS}/dev/shm" "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true' EXIT

chroot "$ROOTFS" bash -c '
  export XDG_RUNTIME_DIR=/tmp/ver2-rt
  mkdir -p /tmp/ver2-rt && chmod 700 /tmp/ver2-rt
  export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
  labwc >/tmp/ver2-labwc.log 2>&1 &
  LPID=$!
  sleep 1
  export WAYLAND_DISPLAY=$(ls /tmp/ver2-rt/wayland-* 2>/dev/null | grep -v lock | head -n1 | xargs -r basename)
  /usr/local/bin/koda-wallpaper obsidian &
  /usr/local/bin/koda-bar >/tmp/ver2-bar.log 2>&1 &
  BPID=$!
  sleep 1
  for m in start hub ports ai clip qs; do
    /usr/local/bin/koda-toggle-panel "$m"
    sleep 1.2
    if [ -f /tmp/koda-panel.pid ] && kill -0 "$(cat /tmp/koda-panel.pid)" 2>/dev/null; then
      echo "  ✓ panel [$m] RUNNING cleanly"
    else
      echo "  ✗ panel [$m] FAILED!"
      cat /tmp/koda-panel.log 2>/dev/null || true
      exit 1
    fi
    if [ "$m" = "start" ] || [ "$m" = "hub" ] || [ "$m" = "qs" ]; then
      grim "/tmp/final-${m}.png" 2>/dev/null || true
    fi
  done
  /usr/local/bin/koda-toggle-panel qs
  sleep 0.3
  kill $BPID $LPID 2>/dev/null || true
  rm -rf /tmp/ver2-rt /tmp/ver2-labwc.log /tmp/ver2-bar.log /tmp/koda-panel.log /tmp/koda-panel.pid /tmp/koda-panel.mode
'

cp "${ROOTFS}"/tmp/final-*.png /workspace/build/ 2>/dev/null || true
rm -f "${ROOTFS}"/tmp/final-*.png
umount -l "${ROOTFS}/dev/shm" "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true
trap - EXIT

echo "[4/4] Compressing & writing K:\\live\\filesystem.squashfs (zstd level 1)..."
rm -f "$SQUASH_OUT"
mksquashfs "$ROOTFS" "$SQUASH_OUT" \
  -comp zstd -Xcompression-level 1 -noappend -wildcards \
  -e 'var/cache/apt/archives/*' -e 'tmp/*' -e 'var/tmp/*'

cp "$SQUASH_OUT" /k_live/filesystem.squashfs
ls -lh /k_live/filesystem.squashfs /k_live/initrd
echo "✓ KodaOS 1.1 Obsidian (Full UI/UX Overhaul + Real Icons + Quiet Boot + Native Window Toggle) READY!"
