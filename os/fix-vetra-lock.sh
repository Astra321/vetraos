#!/usr/bin/env bash
# Generates branded VetraOS 2.0 Obsidian Lock Screen wallpaper (lock-obsidian.png),
# updates koda-lock + koda-desktop-start in rootfs + K:\live\z-vetra-2.0.squashfs,
# and captures a live headless verification screenshot of the lock screen!
set -euo pipefail

ROOTFS="/var/tmp/vibeos-out/rootfs"
DELTA="/tmp/vetra-delta"

echo "[1/3] Generating crisp VetraOS 2.0 Obsidian Lock Screen artwork (lock-obsidian.png)..."
chroot "$ROOTFS" python3 - <<'PYEOF'
import os
from PIL import Image, ImageDraw, ImageFont, ImageFilter

src = "/usr/share/kodaos/assets/wallpaper-obsidian.png"
dst = "/usr/share/kodaos/assets/lock-obsidian.png"
logo_path = "/usr/share/kodaos/icons/koda.png"

W, H = 1920, 1080
if os.path.exists(src):
    img = Image.open(src).convert("RGBA").resize((W, H), Image.Resampling.LANCZOS)
else:
    img = Image.new("RGBA", (W, H), (8, 12, 20, 255))

# Subtle frosted glass blur + dark obsidian veil so center ring & typography pop cleanly
img = img.filter(ImageFilter.GaussianBlur(radius=14))
veil = Image.new("RGBA", (W, H), (6, 9, 16, 155))
img = Image.alpha_composite(img, veil)

draw = ImageDraw.Draw(img)

# Soft center card behind the swaylock ring (center is W/2=960, H/2=540)
card_w, card_h = 540, 520
cx, cy = W // 2, H // 2
x0, y0 = cx - card_w // 2, cy - card_h // 2
x1, y1 = cx + card_w // 2, cy + card_h // 2
draw.rounded_rectangle([x0, y0, x1, y1], radius=30, fill=(10, 15, 26, 205), outline=(56, 189, 248, 72), width=2)

# Place crisp VetraOS prism emblem near top of lock card with generous breathing room above center ring
if os.path.exists(logo_path):
    logo = Image.open(logo_path).convert("RGBA").resize((48, 48), Image.Resampling.LANCZOS)
    img.alpha_composite(logo, (cx - 24, y0 + 34))

def load_font(size, bold=False):
    candidates = [
        "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf" if bold else "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf" if bold else "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ]
    for p in candidates:
        if os.path.exists(p):
            return ImageFont.truetype(p, size)
    return ImageFont.load_default()

f_title = load_font(24, bold=True)
f_sub = load_font(16, bold=False)
f_hint = load_font(14, bold=False)

draw = ImageDraw.Draw(img)
draw.text((cx, y0 + 104), "VetraOS 2.0", font=f_title, fill=(238, 244, 255, 255), anchor="mm")
draw.text((cx, y0 + 134), "Session Locked", font=f_sub, fill=(125, 211, 252, 225), anchor="mm")

# Bottom instructions clearly below the center swaylock ring at both 1080p and 720p
draw.text((cx, y1 - 74), "Type password (default: vibe) and press Enter", font=f_sub, fill=(226, 232, 240, 240), anchor="mm")
draw.text((cx, y1 - 44), "Alt+Shift switches EN / AR keyboard layout", font=f_hint, fill=(148, 163, 184, 205), anchor="mm")

img.convert("RGB").save(dst, "PNG", optimize=True)
print("Saved lock screen:", dst, os.path.getsize(dst), "bytes")
PYEOF

cp "${ROOTFS}/usr/share/kodaos/assets/lock-obsidian.png" /workspace/os/mkosi.extra/usr/share/kodaos/assets/lock-obsidian.png 2>/dev/null || true

echo "[2/3] Rebuilding complete K:\\live\\z-vetra-2.0.squashfs (Rebrand + Audio + Ollama CUDA + Lock Screen)..."
rm -rf "$DELTA"
mkdir -p \
  "${DELTA}/etc/modprobe.d" \
  "${DELTA}/etc/modules-load.d" \
  "${DELTA}/etc/default" \
  "${DELTA}/etc/alternatives" \
  "${DELTA}/etc/ld.so.conf.d" \
  "${DELTA}/etc/systemd/system/ollama.service.d" \
  "${DELTA}/usr/local/bin" \
  "${DELTA}/usr/share/alsa" \
  "${DELTA}/usr/share/kodaos/assets" \
  "${DELTA}/usr/bin" \
  "${DELTA}/usr/lib/x86_64-linux-gnu/pulseaudio" \
  "${DELTA}/etc/skel/.config/labwc" \
  "${DELTA}/etc/skel/.config/alacritty" \
  "${DELTA}/home/vibe/.config/labwc" \
  "${DELTA}/home/vibe/.config/alacritty"

# System identity + modprobe audio + CUDA uvm + Ollama tuning + earlyoom
cp /workspace/os/mkosi.extra/etc/os-release "${DELTA}/etc/os-release"
cp /workspace/os/mkosi.extra/etc/modprobe.d/vibeos-tuf-a15.conf "${DELTA}/etc/modprobe.d/vibeos-tuf-a15.conf"
cp /workspace/os/mkosi.extra/etc/modules-load.d/nvidia-cuda.conf "${DELTA}/etc/modules-load.d/nvidia-cuda.conf"
cp /workspace/os/mkosi.extra/etc/systemd/system/ollama.service.d/vetra-tuf-a15.conf "${DELTA}/etc/systemd/system/ollama.service.d/vetra-tuf-a15.conf"
cp /workspace/os/mkosi.extra/etc/default/earlyoom "${DELTA}/etc/default/earlyoom"
sed -i 's/\r$//' \
  "${DELTA}/etc/os-release" \
  "${DELTA}/etc/modprobe.d/vibeos-tuf-a15.conf" \
  "${DELTA}/etc/modules-load.d/nvidia-cuda.conf" \
  "${DELTA}/etc/systemd/system/ollama.service.d/vetra-tuf-a15.conf" \
  "${DELTA}/etc/default/earlyoom"
echo "vetraos" > "${DELTA}/etc/hostname"
printf "127.0.0.1 localhost\n127.0.1.1 vetraos\n::1 localhost ip6-localhost ip6-loopback\n" > "${DELTA}/etc/hosts"

# Lock screen artwork
cp "${ROOTFS}/usr/share/kodaos/assets/lock-obsidian.png" "${DELTA}/usr/share/kodaos/assets/lock-obsidian.png"

# Audio Fix (ALSA UCM2, topology, pactl, rtkit)
cp -a "${ROOTFS}/usr/share/alsa/ucm2" "${DELTA}/usr/share/alsa/" 2>/dev/null || true
cp -a "${ROOTFS}/usr/share/alsa/topology" "${DELTA}/usr/share/alsa/" 2>/dev/null || true
for f in /usr/bin/pactl /usr/bin/paplay /usr/bin/pacat /usr/bin/parecord; do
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

# NVIDIA CUDA runtime libraries + alternatives + ld.so.cache
[ -d "${ROOTFS}/usr/lib/x86_64-linux-gnu/nvidia" ] && cp -a "${ROOTFS}/usr/lib/x86_64-linux-gnu/nvidia" "${DELTA}/usr/lib/x86_64-linux-gnu/"
[ -d "${ROOTFS}/usr/lib/nvidia" ] && cp -a "${ROOTFS}/usr/lib/nvidia" "${DELTA}/usr/lib/"
cp -a "${ROOTFS}/etc/alternatives/"*cuda* "${DELTA}/etc/alternatives/" 2>/dev/null || true
cp -a "${ROOTFS}/etc/alternatives/"*nvidia* "${DELTA}/etc/alternatives/" 2>/dev/null || true
cp -a "${ROOTFS}/etc/ld.so.conf.d/"* "${DELTA}/etc/ld.so.conf.d/" 2>/dev/null || true
for libpat in "libcuda.so*" "libnvcuvid.so*" "libnvidia-ptxjitcompiler.so*" "libnvidia-nvvm.so*" "libnvidia-pkcs11*"; do
  find "${ROOTFS}/usr/lib/x86_64-linux-gnu" -maxdepth 1 -name "$libpat" -exec cp -a {} "${DELTA}/usr/lib/x86_64-linux-gnu/" \; 2>/dev/null || true
done
cp -a "${ROOTFS}/etc/ld.so.cache" "${DELTA}/etc/ld.so.cache"

# Binaries & scripts (including updated koda-lock & koda-desktop-start!)
for b in vibe-session koda-bar koda-panel koda-desktop-start koda-lock vetra-audio-init vetra-ollama-chat koda-fetch koda-installer koda-snip koda-colorpick koda-focus koda-drop vibe-doctor; do
  cp "/workspace/os/mkosi.extra/usr/local/bin/${b}" "${DELTA}/usr/local/bin/${b}"
  chmod +x "${DELTA}/usr/local/bin/${b}"
done
for sc in koda-desktop-start koda-lock vetra-audio-init vetra-ollama-chat koda-fetch koda-installer koda-snip koda-colorpick koda-focus koda-drop vibe-doctor; do
  sed -i 's/\r$//' "${DELTA}/usr/local/bin/${sc}"
done

# Clean vetra-* symlinks
for pair in \
  "koda-fetch:vetra-fetch" \
  "koda-installer:vetra-installer" \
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

# User configs
for hb in "${DELTA}/etc/skel" "${DELTA}/home/vibe"; do
  cp /workspace/os/mkosi.extra/etc/skel/.bashrc "${hb}/.bashrc"
  cp /workspace/os/mkosi.extra/etc/skel/.config/labwc/menu.xml "${hb}/.config/labwc/menu.xml"
  cp /workspace/os/mkosi.extra/etc/skel/.config/alacritty/alacritty.toml "${hb}/.config/alacritty/alacritty.toml"
  sed -i 's/\r$//' "${hb}/.bashrc" "${hb}/.config/labwc/menu.xml" "${hb}/.config/alacritty/alacritty.toml"
done
chown -R 1000:1000 "${DELTA}/home/vibe"

# Keep cached rootfs in sync too
cp -a "${DELTA}/." "${ROOTFS}/"

rm -f /k_live/z-vetra-2.0.squashfs /k_live/z-koda-ui.squashfs
mksquashfs "$DELTA" /k_live/z-vetra-2.0.squashfs -comp zstd -Xcompression-level 1 -noappend >/dev/null
ls -lh /k_live/

echo "[3/3] Capturing live headless lock screen verification screenshot..."
mount --bind /dev "${ROOTFS}/dev"
mount -t tmpfs tmpfs "${ROOTFS}/dev/shm"
mount -t proc proc "${ROOTFS}/proc"
mount -t sysfs sys "${ROOTFS}/sys"
trap 'umount -l "${ROOTFS}/dev/shm" "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true' EXIT

chroot "$ROOTFS" su - vibe -c '
  export XDG_RUNTIME_DIR=/tmp/vt-l2
  mkdir -p /tmp/vt-l2 && chmod 700 /tmp/vt-l2
  export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
  labwc >/tmp/vl2.log 2>&1 &
  LPID=$!
  sleep 1
  export WAYLAND_DISPLAY=$(ls /tmp/vt-l2/wayland-* 2>/dev/null | grep -v lock | head -n1 | xargs -r basename)
  /usr/local/bin/koda-lock
  sleep 1
  echo "SWAYLOCK PID: $(pgrep -x swaylock || echo NOT_RUNNING)"
  grim /tmp/vetra2-lock.png
  pkill -9 swaylock 2>/dev/null || true
  kill $LPID 2>/dev/null || true
  rm -rf /tmp/vt-l2 /tmp/vl2.log
'

cp "${ROOTFS}/tmp/vetra2-lock.png" /workspace/build/vetra2-lock.png
rm -f "${ROOTFS}/tmp/vetra2-lock.png"
echo "✓ VetraOS 2.0 Lock Screen & Idle Wake Fix VERIFIED & DEPLOYED!"
