#!/usr/bin/env bash
# KodaOS 2.0 Full Evolution — Installs all audited missing Day-1 OS subsystems,
# laptop/display/security tools, media apps, OCR snipping, and rootless Podman/Docker.
set -euo pipefail

ROOTFS="/var/tmp/vibeos-out/rootfs"

echo "[1/3] Preparing chroot DNS for apt-get..."
ORIG_RESOLV=""
if [ -L "${ROOTFS}/etc/resolv.conf" ]; then
  ORIG_RESOLV="$(readlink "${ROOTFS}/etc/resolv.conf")"
  rm -f "${ROOTFS}/etc/resolv.conf"
fi
printf "nameserver 1.1.1.1\nnameserver 8.8.8.8\n" > "${ROOTFS}/etc/resolv.conf"

cleanup_dns() {
  if [ -n "$ORIG_RESOLV" ]; then
    rm -f "${ROOTFS}/etc/resolv.conf"
    ln -s "$ORIG_RESOLV" "${ROOTFS}/etc/resolv.conf"
  fi
}
trap cleanup_dns EXIT

echo "[2/3] Installing KodaOS 2.0 packages inside cached rootfs..."
chroot "$ROOTFS" bash -c '
  set -euo pipefail
  export DEBIAN_FRONTEND=noninteractive
  export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin

  apt-get update

  # Desired packages across Waves 1-4; filter dynamically via apt-cache so Debian Sid renames never abort install
  CANDIDATES=(
    # Wave 1: Auth, Keyring, Polkit, Notifications, Firewall, USB/Trash, Archives, Media, Fonts, zRAM
    gnome-keyring libpam-gnome-keyring lxpolkit ufw
    mako-notifier libnotify-bin
    nm-connection-editor
    gvfs gvfs-backends gvfs-fuse udisks2
    tumbler ffmpegthumbnailer
    file-roller 7zip p7zip-full unrar-free
    imv mpv evince
    locales fonts-noto-core fonts-noto-ui-core fonts-firacode
    zram-tools earlyoom
    # Wave 2: Screen Lock, Idle, Display/144Hz, Night Light, Media Controls
    swaylock swayidle wlopm wlr-randr kanshi wlsunset playerctl
    # Wave 3: Koda Snip + OCR + Annotator + Rootless Docker/Podman + Networking
    tesseract-ocr tesseract-ocr-eng swappy python3-pil
    podman podman-docker podman-compose uidmap slirp4netns fuse-overlayfs
    # Wave 4: GUI partition/install & system polish
    gparted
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

  echo "Installing ${#INSTALL_LIST[@]} verified packages..."
  apt-get install -y --no-install-recommends -o Dpkg::Options::="--force-confnew" "${INSTALL_LIST[@]}"

  # Configure UTF-8 locale cleanly
  if [ -f /etc/locale.gen ]; then
    sed -i "s/^# *en_US.UTF-8 UTF-8/en_US.UTF-8 UTF-8/" /etc/locale.gen
    locale-gen || true
  fi

  # Configure zRAM (50% of RAM = ~8 GB fast zstd compressed swap -> prevents OOM freezes!)
  cat > /etc/default/zramswap <<EOF
ALGO=zstd
PERCENT=50
PRIORITY=100
EOF

  # Enable security & memory protection daemons
  systemctl enable earlyoom.service 2>/dev/null || true
  systemctl enable zramswap.service 2>/dev/null || true
  systemctl enable ufw.service 2>/dev/null || true

  # Configure safe default UFW firewall (block unsolicited incoming on cafe Wi-Fi, allow outbound + local share)
  ufw --force default deny incoming 2>/dev/null || true
  ufw --force default allow outgoing 2>/dev/null || true
  ufw --force enable 2>/dev/null || true

  # Ensure user "vibe" has subuid/subgid for rootless podman/docker
  grep -q "^vibe:" /etc/subuid 2>/dev/null || echo "vibe:100000:65536" >> /etc/subuid
  grep -q "^vibe:" /etc/subgid 2>/dev/null || echo "vibe:100000:65536" >> /etc/subgid

  # Install Tailscale CLI cleanly if network allows
  if ! command -v tailscale >/dev/null 2>&1; then
    curl -fsSL https://pkgs.tailscale.com/stable/debian/trixie.noarmor.gpg -o /usr/share/keyrings/tailscale-archive-keyring.gpg 2>/dev/null || true
    if [ -s /usr/share/keyrings/tailscale-archive-keyring.gpg ]; then
      echo "deb [signed-by=/usr/share/keyrings/tailscale-archive-keyring.gpg] https://pkgs.tailscale.com/stable/debian trixie main" > /etc/apt/sources.list.d/tailscale.list
      apt-get update && apt-get install -y --no-install-recommends tailscale || true
      systemctl enable tailscaled.service 2>/dev/null || true
    fi
  fi

  apt-get clean
'

echo "[3/3] Verifying installed KodaOS 2.0 core binaries..."
chroot "$ROOTFS" bash -c '
  for c in gnome-keyring-daemon lxpolkit mako notify-send swaylock swayidle wlr-randr kanshi wlsunset playerctl imv mpv evince tesseract swappy podman docker ufw tailscale; do
    printf "  %-22s: %s\n" "$c" "$(command -v "$c" 2>/dev/null || echo MISSING)"
  done
'
echo "✓ KodaOS 2.0 system packages installed!"
