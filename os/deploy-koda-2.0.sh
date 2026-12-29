#!/usr/bin/env bash
# KodaOS 2.0 Obsidian — Full Build, Headless Visual Verification & Deployment to K:\live\
set -euo pipefail

ROOTFS="/var/tmp/vibeos-out/rootfs"
SQUASH_OUT="/var/tmp/vibeos-out/filesystem.squashfs"

echo "[1/5] Extracting icons & compiling KodaOS 2.0 Rust binaries (vibe-session, koda-bar, koda-panel)..."
if [ ! -f /workspace/os/mkosi.extra/usr/share/kodaos/icons/calculator.png ]; then
  sed -i 's/\r$//' /workspace/os/extract-icons.sh
  bash /workspace/os/extract-icons.sh
fi
cd /workspace
cargo build --release -p vibe-session -p vibe-shell --bin vibe-session --bin koda-bar --bin koda-panel
for b in vibe-session koda-bar koda-panel; do
  cp "/var/tmp/vibeos-target/release/${b}" "/workspace/os/mkosi.extra/usr/local/bin/${b}"
done

echo "[2/5] Deploying KodaOS 2.0 binaries, scripts, icons, mako, MIME, labwc & themes..."
mkdir -p "${ROOTFS}/usr/share/kodaos/icons" "${ROOTFS}/etc/sysctl.d"
cp -f /workspace/os/mkosi.extra/usr/share/kodaos/icons/*.png "${ROOTFS}/usr/share/kodaos/icons/"
cp -f /workspace/os/mkosi.extra/etc/os-release "${ROOTFS}/etc/os-release"
sed -i 's/\r$//' "${ROOTFS}/etc/os-release"

BINS=(
  vibe-session koda-bar koda-panel koda-toggle-panel koda-desktop-start
  koda-lock koda-snip koda-colorpick koda-osd koda-focus koda-winbridge
  koda-drop koda-installer
)
for bin in "${BINS[@]}"; do
  cp "/workspace/os/mkosi.extra/usr/local/bin/${bin}" "${ROOTFS}/usr/local/bin/${bin}"
  chmod +x "${ROOTFS}/usr/local/bin/${bin}"
done
# Strip Windows CRLF from all shell scripts (skip ELF binaries)
for sc in koda-toggle-panel koda-desktop-start koda-lock koda-snip koda-colorpick koda-osd koda-focus koda-winbridge koda-drop koda-installer; do
  sed -i 's/\r$//' "${ROOTFS}/usr/local/bin/${sc}"
done

# Ensure `imv` symlink exists if Debian only shipped `imv-wayland`
if [ -x "${ROOTFS}/usr/bin/imv-wayland" ]; then
  ln -sfn /usr/bin/imv-wayland "${ROOTFS}/usr/bin/imv"
fi

# Deploy configs to BOTH /etc/skel and /home/vibe
for home_base in "${ROOTFS}/etc/skel" "${ROOTFS}/home/vibe"; do
  mkdir -p \
    "${home_base}/.config/labwc" \
    "${home_base}/.config/mako" \
    "${home_base}/.config/gtk-3.0" \
    "${home_base}/.config/gtk-4.0" \
    "${home_base}/.config/alacritty" \
    "${home_base}/Pictures/Screenshots"
  cp /workspace/os/mkosi.extra/etc/skel/.bashrc "${home_base}/.bashrc"
  cp /workspace/os/mkosi.extra/etc/skel/.gitconfig "${home_base}/.gitconfig"
  cp /workspace/os/mkosi.extra/etc/skel/.config/starship.toml "${home_base}/.config/starship.toml"
  cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/rc.xml "${home_base}/.config/labwc/rc.xml"
  cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/menu.xml "${home_base}/.config/labwc/menu.xml"
  cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/themerc-override "${home_base}/.config/labwc/themerc-override"
  cp /workspace/os/mkosi.extra/etc/skel/.config/mako/config "${home_base}/.config/mako/config"
  cp /workspace/os/mkosi.extra/etc/skel/.config/mimeapps.list "${home_base}/.config/mimeapps.list"
  cp /workspace/os/mkosi.extra/etc/skel/.config/gtk-3.0/settings.ini "${home_base}/.config/gtk-3.0/settings.ini"
  cp /workspace/os/mkosi.extra/etc/skel/.config/gtk-3.0/gtk.css "${home_base}/.config/gtk-3.0/gtk.css"
  cp /workspace/os/mkosi.extra/etc/skel/.config/gtk-4.0/settings.ini "${home_base}/.config/gtk-4.0/settings.ini"
  cp /workspace/os/mkosi.extra/etc/skel/.config/gtk-4.0/gtk.css "${home_base}/.config/gtk-4.0/gtk.css"
  cp /workspace/os/mkosi.extra/etc/skel/.config/alacritty/alacritty.toml "${home_base}/.config/alacritty/alacritty.toml"
  sed -i 's/\r$//' \
    "${home_base}/.bashrc" \
    "${home_base}/.gitconfig" \
    "${home_base}/.config/starship.toml" \
    "${home_base}/.config/labwc/rc.xml" \
    "${home_base}/.config/labwc/menu.xml" \
    "${home_base}/.config/labwc/themerc-override" \
    "${home_base}/.config/mako/config" \
    "${home_base}/.config/mimeapps.list" \
    "${home_base}/.config/gtk-3.0/settings.ini" \
    "${home_base}/.config/gtk-3.0/gtk.css" \
    "${home_base}/.config/gtk-4.0/settings.ini" \
    "${home_base}/.config/gtk-4.0/gtk.css" \
    "${home_base}/.config/alacritty/alacritty.toml"
done
chown -R 1000:1000 "${ROOTFS}/home/vibe/.config" "${ROOTFS}/home/vibe/Pictures" "${ROOTFS}/home/vibe/.bashrc" "${ROOTFS}/home/vibe/.gitconfig"

echo "Checking shared libraries on Rust binaries:"
for b in vibe-session koda-bar koda-panel; do
  miss=$(chroot "$ROOTFS" ldd "/usr/local/bin/$b" 2>&1 | grep "not found" || true)
  if [ -n "$miss" ]; then echo "MISSING in $b: $miss"; exit 1; else echo "  OK: $b"; fi
done

echo "[3/5] Running live headless labwc verification & capturing KodaOS 2.0 screenshots..."
mount --bind /dev "${ROOTFS}/dev"
mount -t tmpfs tmpfs "${ROOTFS}/dev/shm"
mount -t proc proc "${ROOTFS}/proc"
mount -t sysfs sys "${ROOTFS}/sys"
trap 'umount -l "${ROOTFS}/dev/shm" "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true' EXIT

chroot "$ROOTFS" bash -c '
  export XDG_RUNTIME_DIR=/tmp/v2-rt
  mkdir -p /tmp/v2-rt && chmod 700 /tmp/v2-rt
  export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
  labwc >/tmp/v2-labwc.log 2>&1 &
  LPID=$!
  sleep 1
  export WAYLAND_DISPLAY=$(ls /tmp/v2-rt/wayland-* 2>/dev/null | grep -v lock | head -n1 | xargs -r basename)
  /usr/local/bin/koda-wallpaper obsidian &
  /usr/local/bin/koda-bar >/tmp/v2-bar.log 2>&1 &
  BPID=$!
  sleep 1

  for m in start qs settings hub ports ai clip winx; do
    /usr/local/bin/koda-toggle-panel "$m"
    sleep 1
    if [ -f /tmp/koda-panel.pid ] && kill -0 "$(cat /tmp/koda-panel.pid)" 2>/dev/null; then
      echo "  ✓ panel [$m] RUNNING cleanly"
    else
      echo "  ✗ panel [$m] FAILED!"
      cat /tmp/koda-panel.log 2>/dev/null || true
      exit 1
    fi
    if [ "$m" = "start" ] || [ "$m" = "qs" ] || [ "$m" = "settings" ]; then
      grim "/tmp/koda2-${m}.png" 2>/dev/null || true
    fi
  done
  /usr/local/bin/koda-toggle-panel winx
  sleep 0.3

  # Test Hardware OSD HUD (auto-dismisses after 1.25s!)
  /usr/local/bin/koda-panel "osd:Volume:75" >/dev/null 2>&1 &
  sleep 0.6
  grim /tmp/koda2-osd.png 2>/dev/null || true
  sleep 1.2

  kill $BPID $LPID 2>/dev/null || true
  rm -rf /tmp/v2-rt /tmp/v2-labwc.log /tmp/v2-bar.log /tmp/koda-panel.log /tmp/koda-panel.pid /tmp/koda-panel.mode /tmp/koda-windows.json
'

cp "${ROOTFS}"/tmp/koda2-*.png /workspace/build/ 2>/dev/null || true
rm -f "${ROOTFS}"/tmp/koda2-*.png
umount -l "${ROOTFS}/dev/shm" "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true
trap - EXIT

echo "[4/5] Compressing unified KodaOS 2.0 filesystem.squashfs (zstd level 1)..."
rm -f "$SQUASH_OUT"
mksquashfs "$ROOTFS" "$SQUASH_OUT" \
  -comp zstd -Xcompression-level 1 -noappend -wildcards \
  -e 'var/cache/apt/archives/*' -e 'tmp/*' -e 'var/tmp/*'

echo "[5/5] Deploying KodaOS 2.0 to K:\\live\\ (removing old delta overlay)..."
rm -f /k_live/z-koda-ui.squashfs
cp "$SQUASH_OUT" /k_live/filesystem.squashfs
ls -lh /k_live/
echo "✓ KodaOS 2.0 Obsidian FULL EVOLUTION READY ON K:\\live\\!"
