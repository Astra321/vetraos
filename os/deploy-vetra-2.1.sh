#!/usr/bin/env bash
# VetraOS 2.1 — Complete Build, Verification & Overlay Deploy:
# - Vetra AI Studio (two-sided persistent chat + Agentic Mode: files, shell, servers)
# - Graphical Dual-Boot NVMe Installer (vetra-install-gui + UEFI GRUB2 koda-installer)
# - Vetra App Store (Flathub/APT 1-click), MIME .exe double-click, vetra-update, Blueman
# - Preserves ALL previous fixes: VetraOS 2.0 Rebrand + Audio UCM2 + GTX 1650 CUDA + Obsidian Lock Screen
set -euo pipefail

ROOTFS="/var/tmp/vibeos-out/rootfs"
DELTA="/tmp/vetra-delta"

echo "[1/5] Ensuring bare-metal installer & OS packages (grub-efi-amd64, efibootmgr, btrfs-progs, rsync, psmisc, blueman)..."
ORIG_RESOLV=""
if [ -L "${ROOTFS}/etc/resolv.conf" ]; then
  ORIG_RESOLV="$(readlink "${ROOTFS}/etc/resolv.conf")"
  rm -f "${ROOTFS}/etc/resolv.conf"
fi
cp /etc/resolv.conf "${ROOTFS}/etc/resolv.conf" 2>/dev/null || printf "nameserver 1.1.1.1\nnameserver 8.8.8.8\n" > "${ROOTFS}/etc/resolv.conf"

mount --bind /dev "${ROOTFS}/dev"
mount -t proc proc "${ROOTFS}/proc"
mount -t sysfs sys "${ROOTFS}/sys"

cleanup() {
  umount -l "${ROOTFS}/dev/shm" "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true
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
  MISSING=()
  for p in grub-efi-amd64-bin grub-common efibootmgr btrfs-progs dosfstools rsync psmisc blueman desktop-file-utils x11-xserver-utils ntfs-3g parted gparted; do
    if ! dpkg -s "$p" >/dev/null 2>&1; then
      MISSING+=("$p")
    fi
  done
  if [ ${#MISSING[@]} -gt 0 ]; then
    echo "Installing missing OS/installer packages: ${MISSING[*]}"
    apt-get update -qq
    apt-get install -y --no-install-recommends -o Dpkg::Options::="--force-confnew" "${MISSING[@]}"
    apt-get clean
  else
    echo "All installer & OS packages already present."
  fi
'

umount -l "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true

echo "[2/5] Baking 24 offline React Bits / Shadcn UI components & crisp icons..."
python3 /workspace/os/build-ui-vault.py /workspace/os/mkosi.extra/usr/share/vibeos/ui-vault
chroot "$ROOTFS" python3 - <<'PYEOF'
import os
from PIL import Image, ImageDraw

os.makedirs("/usr/share/kodaos/icons", exist_ok=True)

# 1. AI Studio icon (Obsidian rounded badge + electric cyan/emerald neural spark)
img = Image.new("RGBA", (128, 128), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.rounded_rectangle([8, 8, 120, 120], radius=28, fill=(11, 18, 34, 255), outline=(56, 189, 248, 220), width=4)
# Glowing diamond/spark + orbital dots
d.polygon([(64, 24), (82, 52), (104, 64), (82, 76), (64, 104), (46, 76), (24, 64), (46, 52)], fill=(56, 189, 248, 245))
d.polygon([(64, 38), (74, 56), (90, 64), (74, 72), (64, 90), (54, 72), (38, 64), (54, 56)], fill=(52, 211, 153, 255))
d.ellipse([57, 57, 71, 71], fill=(238, 246, 255, 255))
img.save("/usr/share/kodaos/icons/ai-studio.png", "PNG")

# 2. VetraOS Installer icon (Obsidian badge + emerald NVMe download arrow)
img2 = Image.new("RGBA", (128, 128), (0, 0, 0, 0))
d2 = ImageDraw.Draw(img2)
d2.rounded_rectangle([8, 8, 120, 120], radius=28, fill=(11, 20, 32, 255), outline=(52, 211, 153, 220), width=4)
d2.rounded_rectangle([28, 82, 100, 102], radius=8, fill=(56, 189, 248, 230))
d2.rectangle([54, 26, 74, 62], fill=(52, 211, 153, 255))
d2.polygon([(38, 56), (90, 56), (64, 80)], fill=(52, 211, 153, 255))
img2.save("/usr/share/kodaos/icons/installer.png", "PNG")
print("Generated ai-studio.png and installer.png")
PYEOF

echo "[3/5] Compiling updated koda-panel & vetra-install-gui (incremental)..."
cd /workspace
cargo build --release -p vibe-shell --bin koda-panel --bin vetra-install-gui
for b in koda-panel vetra-install-gui; do
  cp "/workspace/target/release/${b}" "/workspace/os/mkosi.extra/usr/local/bin/${b}"
  chmod +x "/workspace/os/mkosi.extra/usr/local/bin/${b}"
done
ls -lh /workspace/os/mkosi.extra/usr/local/bin/koda-panel /workspace/os/mkosi.extra/usr/local/bin/vetra-install-gui

echo "[4/5] Packing complete VetraOS 2.1 delta overlay -> K:\\live\\z-vetra-2.0.squashfs..."
rm -rf "$DELTA"
mkdir -p \
  "${DELTA}/etc/modprobe.d" \
  "${DELTA}/etc/modules-load.d" \
  "${DELTA}/etc/default" \
  "${DELTA}/etc/NetworkManager/conf.d" \
  "${DELTA}/etc/udev/rules.d" \
  "${DELTA}/etc/alternatives" \
  "${DELTA}/etc/ld.so.conf.d" \
  "${DELTA}/etc/systemd/system/ollama.service.d" \
  "${DELTA}/usr/local/bin" \
  "${DELTA}/usr/share/alsa" \
  "${DELTA}/usr/share/applications" \
  "${DELTA}/usr/share/vibeos/ui-vault" \
  "${DELTA}/usr/share/vibeos/skills/vetra-ui-vault" \
  "${DELTA}/usr/share/kodaos/assets" \
  "${DELTA}/usr/share/kodaos/icons" \
  "${DELTA}/usr/bin" \
  "${DELTA}/usr/lib/x86_64-linux-gnu/pulseaudio" \
  "${DELTA}/etc/skel/.config/labwc" \
  "${DELTA}/etc/skel/.config/alacritty" \
  "${DELTA}/home/vibe/.config/labwc" \
  "${DELTA}/home/vibe/.config/alacritty"

# System configs
cp /workspace/os/mkosi.extra/etc/os-release "${DELTA}/etc/os-release"
cp /workspace/os/mkosi.extra/etc/modprobe.d/vibeos-tuf-a15.conf "${DELTA}/etc/modprobe.d/vibeos-tuf-a15.conf"
cp /workspace/os/mkosi.extra/etc/modules-load.d/nvidia-cuda.conf "${DELTA}/etc/modules-load.d/nvidia-cuda.conf"
cp /workspace/os/mkosi.extra/etc/systemd/system/ollama.service.d/vetra-tuf-a15.conf "${DELTA}/etc/systemd/system/ollama.service.d/vetra-tuf-a15.conf"
cp /workspace/os/mkosi.extra/etc/default/earlyoom "${DELTA}/etc/default/earlyoom"
cp /workspace/os/mkosi.extra/etc/NetworkManager/conf.d/vetra-wifi-persist.conf "${DELTA}/etc/NetworkManager/conf.d/vetra-wifi-persist.conf"
cp /workspace/os/mkosi.extra/etc/udev/rules.d/90-vetra-backlight.rules "${DELTA}/etc/udev/rules.d/90-vetra-backlight.rules"
sed -i 's/\r$//' \
  "${DELTA}/etc/os-release" \
  "${DELTA}/etc/modprobe.d/vibeos-tuf-a15.conf" \
  "${DELTA}/etc/modules-load.d/nvidia-cuda.conf" \
  "${DELTA}/etc/systemd/system/ollama.service.d/vetra-tuf-a15.conf" \
  "${DELTA}/etc/default/earlyoom" \
  "${DELTA}/etc/NetworkManager/conf.d/vetra-wifi-persist.conf" \
  "${DELTA}/etc/udev/rules.d/90-vetra-backlight.rules"
echo "vetraos" > "${DELTA}/etc/hostname"
printf "127.0.0.1 localhost\n127.0.1.1 vetraos\n::1 localhost ip6-localhost ip6-loopback\n" > "${DELTA}/etc/hosts"

# Assets & icons
cp "${ROOTFS}/usr/share/kodaos/assets/lock-obsidian.png" "${DELTA}/usr/share/kodaos/assets/lock-obsidian.png"
cp "${ROOTFS}/usr/share/kodaos/icons/ai-studio.png" "${DELTA}/usr/share/kodaos/icons/ai-studio.png"
cp "${ROOTFS}/usr/share/kodaos/icons/installer.png" "${DELTA}/usr/share/kodaos/icons/installer.png"

# Offline UI/UX Component Reference Vault (24 React Bits / Shadcn / Motion components) + AI Skill
cp -a /workspace/os/mkosi.extra/usr/share/vibeos/ui-vault/. "${DELTA}/usr/share/vibeos/ui-vault/"
cp /workspace/os/mkosi.extra/usr/share/vibeos/skills/vetra-ui-vault/SKILL.md "${DELTA}/usr/share/vibeos/skills/vetra-ui-vault/SKILL.md"
sed -i 's/\r$//' "${DELTA}/usr/share/vibeos/skills/vetra-ui-vault/SKILL.md"

# Desktop entries & MIME handlers
for df in vibe-exe.desktop vetra-ai-studio.desktop vetra-install.desktop; do
  cp "/workspace/os/mkosi.extra/usr/share/applications/${df}" "${DELTA}/usr/share/applications/${df}"
  sed -i 's/\r$//' "${DELTA}/usr/share/applications/${df}"
done

# Preserve Audio Fix (ALSA UCM2, topology, pactl, rtkit)
cp -a "${ROOTFS}/usr/share/alsa/ucm2" "${DELTA}/usr/share/alsa/" 2>/dev/null || true
cp -a "${ROOTFS}/usr/share/alsa/topology" "${DELTA}/usr/share/alsa/" 2>/dev/null || true
for f in /usr/bin/pactl /usr/bin/paplay /usr/bin/pacat /usr/bin/parecord /usr/bin/fuser; do
  [ -e "${ROOTFS}${f}" ] && cp -a "${ROOTFS}${f}" "${DELTA}${f}"
done
cp -a "${ROOTFS}/usr/lib/x86_64-linux-gnu/pulseaudio/"* "${DELTA}/usr/lib/x86_64-linux-gnu/pulseaudio/" 2>/dev/null || true
if [ -d "${ROOTFS}/usr/libexec" ] && [ -e "${ROOTFS}/usr/libexec/rtkit-daemon" ]; then
  mkdir -p "${DELTA}/usr/libexec" "${DELTA}/usr/lib/systemd/system" "${DELTA}/usr/share/dbus-1/system-services" "${DELTA}/usr/share/dbus-1/system.d"
  cp -a "${ROOTFS}/usr/libexec/rtkit-daemon" "${DELTA}/usr/libexec/"
  cp -a "${ROOTFS}/usr/lib/systemd/system/rtkit-daemon.service" "${DELTA}/usr/lib/systemd/system/" 2>/dev/null || true
  cp -a "${ROOTFS}/usr/share/dbus-1/system-services/org.freedesktop.RealtimeKit1.service" "${DELTA}/usr/share/dbus-1/system-services/" 2>/dev/null || true
  cp -a "${ROOTFS}/usr/share/dbus-1/system.d/org.freedesktop.RealtimeKit1.conf" "${DELTA}/usr/share/dbus-1/system.d/" 2>/dev/null || true
fi

# Preserve NVIDIA CUDA runtime libraries + alternatives + ld.so.cache
[ -d "${ROOTFS}/usr/lib/x86_64-linux-gnu/nvidia" ] && cp -a "${ROOTFS}/usr/lib/x86_64-linux-gnu/nvidia" "${DELTA}/usr/lib/x86_64-linux-gnu/"
[ -d "${ROOTFS}/usr/lib/nvidia" ] && cp -a "${ROOTFS}/usr/lib/nvidia" "${DELTA}/usr/lib/"
cp -a "${ROOTFS}/etc/alternatives/"*cuda* "${DELTA}/etc/alternatives/" 2>/dev/null || true
cp -a "${ROOTFS}/etc/alternatives/"*nvidia* "${DELTA}/etc/alternatives/" 2>/dev/null || true
cp -a "${ROOTFS}/etc/ld.so.conf.d/"* "${DELTA}/etc/ld.so.conf.d/" 2>/dev/null || true
for libpat in "libcuda.so*" "libnvcuvid.so*" "libnvidia-ptxjitcompiler.so*" "libnvidia-nvvm.so*" "libnvidia-pkcs11*"; do
  find "${ROOTFS}/usr/lib/x86_64-linux-gnu" -maxdepth 1 -name "$libpat" -exec cp -a {} "${DELTA}/usr/lib/x86_64-linux-gnu/" \; 2>/dev/null || true
done
cp -a "${ROOTFS}/etc/ld.so.cache" "${DELTA}/etc/ld.so.cache"

# Copy installer & partition tools into delta so live-boot has xhost, gparted, ntfsresize, parted, grub-install, efibootmgr!
for tool in /usr/sbin/grub-install /usr/bin/grub-mkstandalone /usr/bin/grub-mkimage /usr/bin/efibootmgr /usr/bin/rsync /usr/bin/btrfs /usr/sbin/mkfs.btrfs /usr/bin/blueman-manager /usr/bin/xhost /usr/sbin/ntfsresize /usr/sbin/parted /usr/sbin/partprobe /usr/sbin/gpartedbin /usr/sbin/gparted; do
  if [ -e "${ROOTFS}${tool}" ]; then
    mkdir -p "${DELTA}$(dirname "$tool")"
    cp -a "${ROOTFS}${tool}" "${DELTA}${tool}"
  fi
done
[ -d "${ROOTFS}/usr/lib/grub" ] && { mkdir -p "${DELTA}/usr/lib"; cp -a "${ROOTFS}/usr/lib/grub" "${DELTA}/usr/lib/"; }
[ -d "${ROOTFS}/usr/share/grub" ] && { mkdir -p "${DELTA}/usr/share"; cp -a "${ROOTFS}/usr/share/grub" "${DELTA}/usr/share/"; }

# Binaries & scripts
for b in vibe-session koda-bar koda-panel vetra-ai-studio vetra-install-gui koda-desktop-start koda-lock koda-osd vetra-brightness vetra-audio-init vetra-ollama-chat vetra-update vetra-db vetra-https vetra-env vetra-gparted vetra-prep-disk koda-fetch koda-installer koda-snip koda-colorpick koda-focus koda-drop vibe-doctor; do
  cp "/workspace/os/mkosi.extra/usr/local/bin/${b}" "${DELTA}/usr/local/bin/${b}"
  chmod +x "${DELTA}/usr/local/bin/${b}"
done
for sc in koda-desktop-start koda-lock koda-osd vetra-brightness vetra-audio-init vetra-ollama-chat vetra-update vetra-db vetra-https vetra-env vetra-gparted vetra-prep-disk koda-fetch koda-installer koda-snip koda-colorpick koda-focus koda-drop vibe-doctor; do
  sed -i 's/\r$//' "${DELTA}/usr/local/bin/${sc}"
done

# Clean vetra-* symlinks
for pair in \
  "koda-fetch:vetra-fetch" \
  "koda-installer:vetra-installer" \
  "vetra-install-gui:vetra-setup" \
  "koda-snip:vetra-snip" \
  "koda-colorpick:vetra-colorpick" \
  "koda-focus:vetra-focus" \
  "koda-lock:vetra-lock" \
  "koda-drop:vetra-drop" \
  "koda-winbridge:vetra-winbridge" \
  "koda-wallpaper:vetra-wallpaper" \
  "vetra-audio-init:vetra-audio-fix" \
  "vetra-ollama-chat:vetra-ai" \
  "vibe-doctor:vetra-doctor" \
  "vibe-exe:vetra-exe" \
  "vibe-skills:vetra-skills" \
  "vibe-wizard:vetra-wizard" \
  "vibe-box:vetra-box" \
  "vibe-stack:vetra-stack" \
  "vibe-gpu:vetra-gpu"; do
  src="${pair%%:*}"
  dst="${pair##*:}"
  ln -sfn "$src" "${DELTA}/usr/local/bin/${dst}"
done

# User configs (including updated rc.xml, .gitconfig, starship.toml, mimeapps.list!)
for hb in "${DELTA}/etc/skel" "${DELTA}/home/vibe"; do
  cp /workspace/os/mkosi.extra/etc/skel/.bashrc "${hb}/.bashrc"
  cp /workspace/os/mkosi.extra/etc/skel/.gitconfig "${hb}/.gitconfig"
  cp /workspace/os/mkosi.extra/etc/skel/.config/starship.toml "${hb}/.config/starship.toml"
  cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/menu.xml "${hb}/.config/labwc/menu.xml"
  cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/rc.xml "${hb}/.config/labwc/rc.xml"
  cp /workspace/os/mkosi.extra/etc/skel/.config/alacritty/alacritty.toml "${hb}/.config/alacritty/alacritty.toml"
  cp /workspace/os/mkosi.extra/etc/skel/.config/mimeapps.list "${hb}/.config/mimeapps.list"
  sed -i 's/\r$//' "${hb}/.bashrc" "${hb}/.gitconfig" "${hb}/.config/starship.toml" "${hb}/.config/labwc/menu.xml" "${hb}/.config/labwc/rc.xml" "${hb}/.config/alacritty/alacritty.toml" "${hb}/.config/mimeapps.list"
done
mkdir -p "${DELTA}/home/vibe/.agents/skills/vetra-ui-vault"
cp "${DELTA}/usr/share/vibeos/skills/vetra-ui-vault/SKILL.md" "${DELTA}/home/vibe/.agents/skills/vetra-ui-vault/SKILL.md"
chown -R 1000:1000 "${DELTA}/home/vibe"

# Sync delta into cached rootfs too
cp -a "${DELTA}/." "${ROOTFS}/"

# Refresh desktop database in rootfs
chroot "$ROOTFS" update-desktop-database /usr/share/applications 2>/dev/null || true

rm -f /k_live/z-vetra-2.0.squashfs /k_live/z-koda-ui.squashfs
mksquashfs "$DELTA" /k_live/z-vetra-2.0.squashfs -comp zstd -Xcompression-level 1 -noappend >/dev/null
ls -lh /k_live/

echo "[5/5] Capturing live verification screenshots (Vetra AI Studio + VetraOS Installer GUI)..."
mount --bind /dev "${ROOTFS}/dev"
mount -t tmpfs tmpfs "${ROOTFS}/dev/shm"
mount -t proc proc "${ROOTFS}/proc"
mount -t sysfs sys "${ROOTFS}/sys"

chroot "$ROOTFS" su - vibe -c '
  export XDG_RUNTIME_DIR=/tmp/vt-21
  mkdir -p /tmp/vt-21 && chmod 700 /tmp/vt-21
  export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 ICED_BACKEND=tiny-skia
  labwc >/tmp/vl21.log 2>&1 &
  LPID=$!
  sleep 1
  export WAYLAND_DISPLAY=$(ls /tmp/vt-21/wayland-* 2>/dev/null | grep -v lock | head -n1 | xargs -r basename)
  /usr/local/bin/koda-wallpaper obsidian &
  /usr/local/bin/koda-bar >/tmp/vb21.log 2>&1 &
  BPID=$!
  sleep 1

  # Screenshot 1: Vetra AI Studio (two-sided Agentic workspace)
  /usr/local/bin/vetra-ai-studio >/tmp/va21.log 2>&1 &
  APID=$!
  sleep 2
  grim /tmp/vetra21-ai-studio.png
  kill $APID 2>/dev/null || true
  sleep 0.5

  # Screenshot 2: VetraOS 2.0 Graphical Dual-Boot Setup Wizard
  /usr/local/bin/vetra-install-gui >/tmp/vi21.log 2>&1 &
  IPID=$!
  sleep 2
  grim /tmp/vetra21-installer.png
  kill $IPID $BPID $LPID 2>/dev/null || true

  echo "=== AI STUDIO LOG ==="; cat /tmp/va21.log || true
  echo "=== INSTALLER LOG ==="; cat /tmp/vi21.log || true
  rm -rf /tmp/vt-21 /tmp/vl21.log /tmp/vb21.log /tmp/va21.log /tmp/vi21.log
'

cp "${ROOTFS}/tmp/vetra21-ai-studio.png" /workspace/build/vetra21-ai-studio.png
cp "${ROOTFS}/tmp/vetra21-installer.png" /workspace/build/vetra21-installer.png
rm -f "${ROOTFS}/tmp/vetra21-ai-studio.png" "${ROOTFS}/tmp/vetra21-installer.png"
echo "✓ VetraOS 2.1 (AI Studio + Graphical Dual-Boot NVMe Installer + App Store + MIME) READY!"
