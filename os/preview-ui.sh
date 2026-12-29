#!/usr/bin/env bash
set -euo pipefail

sed -i 's/\r$//' /workspace/os/extract-icons.sh
bash /workspace/os/extract-icons.sh

cd /workspace
cargo build --release -p vibe-shell --bin koda-bar --bin koda-panel
cp /var/tmp/vibeos-target/release/koda-bar /workspace/os/mkosi.extra/usr/local/bin/koda-bar
cp /var/tmp/vibeos-target/release/koda-panel /workspace/os/mkosi.extra/usr/local/bin/koda-panel

ROOTFS="/var/tmp/vibeos-out/rootfs"
mkdir -p "${ROOTFS}/usr/share/kodaos/icons"
cp -f /workspace/os/mkosi.extra/usr/share/kodaos/icons/*.png "${ROOTFS}/usr/share/kodaos/icons/"
for bin in koda-bar koda-panel koda-toggle-panel; do
  cp "/workspace/os/mkosi.extra/usr/local/bin/${bin}" "${ROOTFS}/usr/local/bin/${bin}"
  chmod +x "${ROOTFS}/usr/local/bin/${bin}"
done
sed -i 's/\r$//' "${ROOTFS}/usr/local/bin/koda-toggle-panel"

for home_base in "${ROOTFS}/etc/skel" "${ROOTFS}/home/vibe"; do
  mkdir -p "${home_base}/.config/labwc" "${home_base}/.config/gtk-3.0" "${home_base}/.config/gtk-4.0" "${home_base}/.config/alacritty"
  cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/rc.xml "${home_base}/.config/labwc/rc.xml"
  cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/menu.xml "${home_base}/.config/labwc/menu.xml"
  cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/themerc-override "${home_base}/.config/labwc/themerc-override"
  cp /workspace/os/mkosi.extra/etc/skel/.config/gtk-3.0/gtk.css "${home_base}/.config/gtk-3.0/gtk.css"
  cp /workspace/os/mkosi.extra/etc/skel/.config/gtk-4.0/gtk.css "${home_base}/.config/gtk-4.0/gtk.css"
  cp /workspace/os/mkosi.extra/etc/skel/.config/alacritty/alacritty.toml "${home_base}/.config/alacritty/alacritty.toml"
  sed -i 's/\r$//' \
    "${home_base}/.config/labwc/rc.xml" \
    "${home_base}/.config/labwc/menu.xml" \
    "${home_base}/.config/labwc/themerc-override" \
    "${home_base}/.config/gtk-3.0/gtk.css" \
    "${home_base}/.config/gtk-4.0/gtk.css" \
    "${home_base}/.config/alacritty/alacritty.toml"
done
chown -R 1000:1000 "${ROOTFS}/home/vibe/.config"

mount --bind /dev "${ROOTFS}/dev"
mount -t tmpfs tmpfs "${ROOTFS}/dev/shm"
mount -t proc proc "${ROOTFS}/proc"
mount -t sysfs sys "${ROOTFS}/sys"
trap 'umount -l "${ROOTFS}/dev/shm" "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true' EXIT

chroot "$ROOTFS" bash -c '
  export XDG_RUNTIME_DIR=/tmp/prev-rt
  mkdir -p /tmp/prev-rt && chmod 700 /tmp/prev-rt
  export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
  labwc >/tmp/prev-labwc.log 2>&1 &
  LPID=$!
  sleep 1
  export WAYLAND_DISPLAY=$(ls /tmp/prev-rt/wayland-* 2>/dev/null | grep -v lock | head -n1 | xargs -r basename)
  /usr/local/bin/koda-wallpaper obsidian &
  /usr/local/bin/koda-bar >/tmp/prev-bar.log 2>&1 &
  BPID=$!
  sleep 1
  for m in start winx "ctx:vscode:1" qs; do
    /usr/local/bin/koda-toggle-panel "$m"
    sleep 1
    safe=$(echo "$m" | tr ":" "-")
    grim "/tmp/preview2-${safe}.png"
  done
  /usr/local/bin/koda-toggle-panel qs
  kill $BPID $LPID 2>/dev/null || true
  rm -rf /tmp/prev-rt /tmp/prev-labwc.log /tmp/prev-bar.log /tmp/koda-panel.log /tmp/koda-panel.pid /tmp/koda-panel.mode
'

cp "${ROOTFS}"/tmp/preview2-*.png /workspace/build/
rm -f "${ROOTFS}"/tmp/preview2-*.png
ls -lh /workspace/build/preview2-*.png
