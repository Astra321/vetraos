#!/usr/bin/env bash
# KodaOS 2.0 — Essential Power-User, Developer, GUI, Hardware & Compatibility Tools
set -euo pipefail

ROOTFS="/var/tmp/vibeos-out/rootfs"

ORIG_RESOLV=""
if [ -L "${ROOTFS}/etc/resolv.conf" ]; then
  ORIG_RESOLV="$(readlink "${ROOTFS}/etc/resolv.conf")"
  rm -f "${ROOTFS}/etc/resolv.conf"
fi
printf "nameserver 1.1.1.1\nnameserver 8.8.8.8\n" > "${ROOTFS}/etc/resolv.conf"

mount --bind /dev "${ROOTFS}/dev"
mount -t proc proc "${ROOTFS}/proc"
mount -t sysfs sys "${ROOTFS}/sys"

cleanup() {
  umount -l "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true
  if [ -n "$ORIG_RESOLV" ]; then
    rm -f "${ROOTFS}/etc/resolv.conf"
    ln -s "$ORIG_RESOLV" "${ROOTFS}/etc/resolv.conf"
  fi
}
trap cleanup EXIT

chroot "$ROOTFS" bash -c '
  set -euo pipefail
  export DEBIAN_FRONTEND=noninteractive
  export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin

  apt-get update

  CANDIDATES=(
    # S-Tier Modern Terminal & Git/Vibe-Coding Toolkit
    tmux fzf eza git-delta lazygit starship direnv httpie xh hyperfine ncdu tree
    # Everyday Missing GUI Apps & Wayland Clipboard Persistence
    galculator mousepad wl-clip-persist
    # Hardware, GPU, NVMe & Network Diagnostics (ASUS TUF A15)
    nvtop fastfetch lm-sensors smartmontools pciutils usbutils inxi
    dnsutils mtr-tiny nmap net-tools strace
    # Media, Cloud, Database & Scripting Tools
    ffmpeg imagemagick rclone postgresql-client redis-tools
    # Universal Linux App Ecosystem (Flatpak + AppImage FUSE2/3)
    flatpak fuse3 libfuse2t64
  )

  INSTALL_LIST=()
  for pkg in "${CANDIDATES[@]}"; do
    cand="$(apt-cache policy "$pkg" 2>/dev/null | sed -n "s/.*Candidate: //p" | head -n1)"
    if [ -n "$cand" ] && [ "$cand" != "(none)" ]; then
      INSTALL_LIST+=("$pkg")
    else
      echo "  [skip unavailable in Sid] $pkg"
    fi
  done

  echo "Installing ${#INSTALL_LIST[@]} essential tools..."
  apt-get install -y --no-install-recommends -o Dpkg::Options::="--force-confnew" "${INSTALL_LIST[@]}"

  # Pre-register Flathub so `flatpak install flathub <app>` works out of the box!
  if command -v flatpak >/dev/null 2>&1; then
    flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo 2>/dev/null || true
  fi

  apt-get clean

  echo ""
  echo "=== ESSENTIAL TOOLS VERIFICATION ==="
  for c in tmux fzf eza delta lazygit starship direnv http xh hyperfine ncdu tree galculator mousepad wl-clip-persist nvtop fastfetch sensors smartctl lspci lsusb dig nmap ffmpeg convert rclone psql redis-cli flatpak; do
    printf "  %-18s: %s\n" "$c" "$(command -v "$c" 2>/dev/null || echo MISSING)"
  done
'
