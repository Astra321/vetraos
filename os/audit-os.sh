#!/usr/bin/env bash
set -u
R="/var/tmp/vibeos-out/rootfs"

chroot "$R" bash -c '
echo "=== 1. CORE DESKTOP INFRASTRUCTURE ==="
for pkg in \
  mako-notifier dunst sway-notification-center \
  swaylock hyprlock swayidle wlopm \
  wlsunset wlr-randr kanshi nwg-displays \
  gnome-keyring libsecret-1-0 seahorse \
  polkitd lxpolkit polkit-kde-agent-1 policykit-1-gnome \
  xdg-utils xdg-desktop-portal xdg-desktop-portal-gtk xdg-desktop-portal-wlr \
  gvfs gvfs-backends gvfs-fuse udisks2 \
  file-roller xarchiver p7zip-full unrar-free \
  tumbler ffmpegthumbnailer \
  evince imv mpv vlc \
  fonts-noto fonts-noto-cjk fonts-firacode fonts-font-awesome \
  network-manager-gnome nm-connection-editor \
  playerctl pamixer pavucontrol \
  swappy satty grim slurp tesseract-ocr \
  zram-tools earlyoom thermald tlp \
  ufw firewalld \
  flatpak \
  gparted \
  cups system-config-printer \
  docker.io podman \
  asusctl supergfxctl \
  locales console-setup
do
  if dpkg -s "$pkg" 2>/dev/null | grep -q "Status: install ok installed"; then
    printf "[OK]      %s\n" "$pkg"
  else
    printf "[MISSING] %s\n" "$pkg"
  fi
done

echo ""
echo "=== 2. CHECK PORTALS, MIME, BATTERY, POWER, DISPLAY ==="
ls -la /usr/share/xdg-desktop-portal/portals/ 2>/dev/null || echo "NO PORTALS DIR"
echo "xdg-open: $(command -v xdg-open || echo MISSING)"
echo "notify-send: $(command -v notify-send || echo MISSING)"
echo "nm-applet: $(command -v nm-applet || echo MISSING)"
echo "upower: $(command -v upower || echo MISSING)"
echo "powerprofilesctl: $(command -v powerprofilesctl || echo MISSING)"
echo "docker/podman: $(command -v docker || command -v podman || echo MISSING)"
echo "gh: $(command -v gh || echo MISSING)"
echo "tailscale: $(command -v tailscale || echo MISSING)"
echo "Total installed debs: $(dpkg-query -f ".\n" -W | wc -l)"
echo "Total rootfs size: $(du -sh / 2>/dev/null || true)"
'
