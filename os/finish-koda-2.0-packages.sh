#!/usr/bin/env bash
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

  dpkg --configure -a
  apt-get -f install -y

  if [ -f /etc/locale.gen ]; then
    sed -i "s/^# *en_US.UTF-8 UTF-8/en_US.UTF-8 UTF-8/" /etc/locale.gen
    locale-gen || true
  fi

  cat > /etc/default/zramswap <<EOF
ALGO=zstd
PERCENT=50
PRIORITY=100
EOF

  systemctl enable earlyoom.service 2>/dev/null || true
  systemctl enable zramswap.service 2>/dev/null || true
  systemctl enable ufw.service 2>/dev/null || true

  ufw --force default deny incoming 2>/dev/null || true
  ufw --force default allow outgoing 2>/dev/null || true
  ufw --force enable 2>/dev/null || true

  grep -q "^vibe:" /etc/subuid 2>/dev/null || echo "vibe:100000:65536" >> /etc/subuid
  grep -q "^vibe:" /etc/subgid 2>/dev/null || echo "vibe:100000:65536" >> /etc/subgid

  if ! command -v tailscale >/dev/null 2>&1; then
    curl -fsSL https://pkgs.tailscale.com/stable/debian/trixie.noarmor.gpg -o /usr/share/keyrings/tailscale-archive-keyring.gpg 2>/dev/null || true
    if [ -s /usr/share/keyrings/tailscale-archive-keyring.gpg ]; then
      echo "deb [signed-by=/usr/share/keyrings/tailscale-archive-keyring.gpg] https://pkgs.tailscale.com/stable/debian trixie main" > /etc/apt/sources.list.d/tailscale.list
      apt-get update && apt-get install -y --no-install-recommends tailscale || true
      systemctl enable tailscaled.service 2>/dev/null || true
    fi
  fi

  apt-get clean

  echo "=== KODAOS 2.0 VERIFICATION ==="
  for c in gnome-keyring-daemon lxpolkit mako notify-send swaylock swayidle wlopm wlr-randr kanshi wlsunset playerctl imv mpv evince file-roller 7z tesseract swappy podman docker ufw tailscale gparted nm-connection-editor; do
    printf "  %-22s: %s\n" "$c" "$(command -v "$c" 2>/dev/null || echo MISSING)"
  done
'
