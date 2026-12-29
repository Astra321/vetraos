#!/usr/bin/env bash
# Builds a sleek Obsidian Glass Graphical GRUB2 Theme + Fixed Windows 11 Dual-Boot standalone grubx64.efi
set -euo pipefail

OUT_DIR="${OUT_DIR:-/workspace/build/vetra-nvme}"
[ -d /workspace ] || OUT_DIR="$HOME/Projects/VetraOS/build/vetra-nvme"
THEME_DIR="${OUT_DIR}/theme"
ICON_DIR="${THEME_DIR}/icons"
rm -rf "$THEME_DIR"
mkdir -p "$ICON_DIR"

echo "[1/3] Generating Obsidian Glass GRUB2 Theme assets (1920x1080 backdrop, glass card, cyan selection pill, icons)..."
PY_SCRIPT="${OUT_DIR}/gen-theme.py"
cat > "$PY_SCRIPT" <<'PYEOF'
import os, sys
from PIL import Image, ImageDraw, ImageFont, ImageFilter

theme_dir = sys.argv[1]
src_bg = sys.argv[2]
logo_path = sys.argv[3]
icon_dir = os.path.join(theme_dir, "icons")
os.makedirs(icon_dir, exist_ok=True)

# 1. 1920x1080 Obsidian Glass Background with subtle centered Double-Bezel boot card
W, H = 1920, 1080
if os.path.exists(src_bg):
    bg = Image.open(src_bg).convert("RGBA").resize((W, H), Image.Resampling.LANCZOS)
else:
    bg = Image.new("RGBA", (W, H), (7, 10, 18, 255))

bg = bg.filter(ImageFilter.GaussianBlur(radius=10))
bg = Image.alpha_composite(bg, Image.new("RGBA", (W, H), (5, 8, 15, 165)))
draw = ImageDraw.Draw(bg)

# Outer & inner double-bezel card centered around GRUB boot menu region
cx, cy = W // 2, H // 2
cw, ch = 880, 540
x0, y0, x1, y1 = cx - cw // 2, cy - ch // 2, cx + cw // 2, cy + ch // 2
draw.rounded_rectangle([x0, y0, x1, y1], radius=26, fill=(9, 13, 24, 215), outline=(56, 189, 248, 85), width=2)
draw.rounded_rectangle([x0 + 6, y0 + 6, x1 - 6, y1 - 6], radius=20, fill=(12, 17, 30, 190), outline=(255, 255, 255, 16), width=1)

# Top brand header inside the card
if os.path.exists(logo_path):
    logo = Image.open(logo_path).convert("RGBA").resize((46, 46), Image.Resampling.LANCZOS)
    bg.alpha_composite(logo, (x0 + 38, y0 + 30))

def get_font(sz, bold=False):
    for p in [
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf" if bold else "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf" if bold else "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    ]:
        if os.path.exists(p):
            return ImageFont.truetype(p, sz)
    return ImageFont.load_default()

draw = ImageDraw.Draw(bg)
draw.text((x0 + 98, y0 + 34), "VetraOS 2.2", font=get_font(24, True), fill=(240, 246, 255, 255))
draw.text((x0 + 98, y0 + 64), "Obsidian Boot Manager  ·  ASUS TUF A15 NVMe", font=get_font(13, False), fill=(125, 211, 252, 210))
draw.line([(x0 + 36, y0 + 96), (x1 - 36, y0 + 96)], fill=(255, 255, 255, 22), width=1)
draw.text((cx, y1 - 28), "Use Up / Down arrows to choose OS   ·   Enter to boot   ·   E to edit", font=get_font(13, False), fill=(148, 163, 184, 210), anchor="mm")

bg.convert("RGB").save(os.path.join(theme_dir, "background.png"), "PNG", optimize=True)

# 2. Selection highlight 9-slice pill (glowing Obsidian Cobalt/Cyan bar)
def make_slice(name, size, color, border=None):
    im = Image.new("RGBA", size, color)
    if border:
        d = ImageDraw.Draw(im)
        d.rectangle([0, 0, size[0]-1, size[1]-1], outline=border)
    im.save(os.path.join(theme_dir, name), "PNG")

sel = Image.new("RGBA", (64, 52), (0, 0, 0, 0))
sd = ImageDraw.Draw(sel)
sd.rounded_rectangle([0, 2, 63, 49], radius=12, fill=(28, 78, 152, 210), outline=(56, 189, 248, 190), width=2)
# Slice into c, w, e for GRUB selected_item_pixmap_style="select_*.png"
sel.crop((0, 0, 14, 52)).save(os.path.join(theme_dir, "select_w.png"))
sel.crop((14, 0, 50, 52)).save(os.path.join(theme_dir, "select_c.png"))
sel.crop((50, 0, 64, 52)).save(os.path.join(theme_dir, "select_e.png"))

# 3. Crisp 32x32 OS class icons (vetraos.png, windows.png, recovery.png, bios.png)
if os.path.exists(logo_path):
    Image.open(logo_path).convert("RGBA").resize((32, 32), Image.Resampling.LANCZOS).save(os.path.join(icon_dir, "vetraos.png"))

# Windows 11 4-pane blue fluent logo
win = Image.new("RGBA", (32, 32), (0, 0, 0, 0))
wd = ImageDraw.Draw(win)
for rx, ry in [(4, 4), (17, 4), (4, 17), (17, 17)]:
    wd.rounded_rectangle([rx, ry, rx + 11, ry + 11], radius=2, fill=(56, 189, 248, 255))
win.save(os.path.join(icon_dir, "windows.png"))

# Safe/Debug shield icon
rec = Image.new("RGBA", (32, 32), (0, 0, 0, 0))
rd = ImageDraw.Draw(rec)
rd.rounded_rectangle([5, 5, 27, 27], radius=7, fill=(30, 41, 59, 255), outline=(251, 191, 36, 235), width=2)
rd.rectangle([14, 10, 18, 18], fill=(251, 191, 36, 255))
rd.ellipse([14, 20, 18, 24], fill=(251, 191, 36, 255))
rec.save(os.path.join(icon_dir, "recovery.png"))

# BIOS gear/chip icon
bio = Image.new("RGBA", (32, 32), (0, 0, 0, 0))
bd = ImageDraw.Draw(bio)
bd.rounded_rectangle([7, 7, 25, 25], radius=5, fill=(30, 41, 59, 255), outline=(148, 163, 184, 235), width=2)
bd.ellipse([12, 12, 20, 20], fill=(148, 163, 184, 235))
bio.save(os.path.join(icon_dir, "bios.png"))

print("Generated Obsidian Glass GRUB theme & OS icons!")
PYEOF

if python3 -c "import PIL" 2>/dev/null; then
  BG_SRC="/usr/share/kodaos/assets/wallpaper-obsidian.png"
  LOGO_SRC="/usr/share/kodaos/icons/koda.png"
  [ -f "$BG_SRC" ] || BG_SRC="/workspace/os/mkosi.extra/usr/share/kodaos/assets/wallpaper-obsidian.png"
  [ -f "$LOGO_SRC" ] || LOGO_SRC="/workspace/os/mkosi.extra/usr/share/kodaos/icons/koda.png"
  python3 "$PY_SCRIPT" "$THEME_DIR" "$BG_SRC" "$LOGO_SRC"
else
  # Inside Docker builder: run Pillow inside cached VetraOS rootfs
  ROOTFS="/var/tmp/vibeos-out/rootfs"
  mkdir -p "${ROOTFS}/tmp/grub-theme"
  cp "$PY_SCRIPT" "${ROOTFS}/tmp/gen-theme.py"
  chroot "$ROOTFS" python3 /tmp/gen-theme.py /tmp/grub-theme /usr/share/kodaos/assets/wallpaper-obsidian.png /usr/share/kodaos/icons/koda.png
  cp -a "${ROOTFS}/tmp/grub-theme/." "$THEME_DIR/"
  rm -rf "${ROOTFS}/tmp/grub-theme" "${ROOTFS}/tmp/gen-theme.py"
fi

echo "[2/3] Generating crisp anti-aliased GRUB .pf2 fonts..."
FONT_TTF=""
FONT_BOLD=""
for p in \
  /usr/share/fonts/truetype/dejavu/DejaVuSans.ttf \
  /var/tmp/vibeos-out/rootfs/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf \
  /var/tmp/vibeos-out/rootfs/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf; do
  [ -f "$p" ] && FONT_TTF="$p" && break
done
for p in \
  /usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf \
  /var/tmp/vibeos-out/rootfs/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf \
  /var/tmp/vibeos-out/rootfs/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf; do
  [ -f "$p" ] && FONT_BOLD="$p" && break
done
if [ -n "$FONT_TTF" ] && command -v grub-mkfont >/dev/null 2>&1; then
  grub-mkfont -s 20 -o "${THEME_DIR}/vetra-20.pf2" "$FONT_TTF"
  grub-mkfont -s 16 -o "${THEME_DIR}/vetra-16.pf2" "$FONT_TTF"
  [ -n "$FONT_BOLD" ] && grub-mkfont -s 22 -o "${THEME_DIR}/vetra-bold-22.pf2" "$FONT_BOLD" || cp "${THEME_DIR}/vetra-20.pf2" "${THEME_DIR}/vetra-bold-22.pf2"
fi

cat > "${THEME_DIR}/theme.txt" <<'EOF'
# VetraOS 2.2 Obsidian Glass GRUB2 Theme
desktop-image: "background.png"
desktop-color: "#060912"
title-text: ""
terminal-font: "DejaVu Sans Regular 16"
terminal-left: "12%"
terminal-top: "14%"
terminal-width: "76%"
terminal-height: "72%"

+ boot_menu {
  left = 50%-390
  top = 50%-145
  width = 780
  height = 310
  item_font = "DejaVu Sans Regular 20"
  selected_item_font = "DejaVu Sans Bold 22"
  item_color = "#cbd5e1"
  selected_item_color = "#f8fafc"
  icon_width = 32
  icon_height = 32
  item_icon_space = 16
  item_height = 54
  item_padding = 12
  item_spacing = 10
  selected_item_pixmap_style = "select_*.png"
  scrollbar = false
}

+ label {
  id = "__timeout__"
  left = 50%-390
  top = 50%+182
  width = 780
  align = "center"
  font = "DejaVu Sans Regular 16"
  color = "#7dd3fc"
  text = "Booting highlighted OS in %d seconds..."
}
EOF

echo "[3/3] Writing grub.cfg (FIXED Windows 11 EFI chainloader + Obsidian Theme) & building standalone grubx64.efi..."
cat > "${OUT_DIR}/grub.cfg" <<'EOF'
insmod part_gpt
insmod part_msdos
insmod fat
insmod ntfs
insmod btrfs
insmod ext2
insmod search
insmod search_fs_uuid
insmod search_fs_file
insmod test
insmod normal
insmod linux
insmod chain
insmod all_video
insmod efi_gop
insmod efi_uga
insmod gfxterm
insmod gfxmenu
insmod png
insmod font

set timeout=6
set default=0
set gfxmode=1920x1080,auto
set gfxpayload=keep

loadfont (memdisk)/boot/grub/themes/vetra/vetra-16.pf2
loadfont (memdisk)/boot/grub/themes/vetra/vetra-20.pf2
loadfont (memdisk)/boot/grub/themes/vetra/vetra-bold-22.pf2

terminal_output gfxterm
set theme=(memdisk)/boot/grub/themes/vetra/theme.txt
export theme

menuentry "VetraOS 2.2 Obsidian (Persistent NVMe)" --class vetraos {
    insmod part_gpt
    insmod fat
    search --no-floppy --fs-uuid --set=root 7C3C-C9B5
    linux /EFI/VetraOS/vmlinuz root=UUID=328f5242-1783-4166-a4e2-2127e09dbb0d rootflags=subvol=@ rw quiet loglevel=3 rd.udev.log_level=3 systemd.show_status=error vt.global_cursor_default=0 amd_pstate=active acpi_backlight=native nvidia-drm.modeset=1 nvidia-drm.fbdev=1 pcie_aspm=off
    initrd /EFI/VetraOS/initrd.img
}

menuentry "Windows 11" --class windows {
    insmod part_gpt
    insmod fat
    insmod chain
    search --no-floppy --fs-uuid --set=root 7C3C-C9B5
    chainloader /EFI/Microsoft/Boot/bootmgfw.efi
    boot
}

menuentry "VetraOS 2.2 — Safe Graphics Mode" --class recovery {
    insmod part_gpt
    insmod fat
    search --no-floppy --fs-uuid --set=root 7C3C-C9B5
    linux /EFI/VetraOS/vmlinuz root=UUID=328f5242-1783-4166-a4e2-2127e09dbb0d rootflags=subvol=@ rw nomodeset pcie_aspm=off
    initrd /EFI/VetraOS/initrd.img
}

menuentry "VetraOS 2.2 — Verbose Debug Boot" --class recovery {
    insmod part_gpt
    insmod fat
    search --no-floppy --fs-uuid --set=root 7C3C-C9B5
    linux /EFI/VetraOS/vmlinuz root=UUID=328f5242-1783-4166-a4e2-2127e09dbb0d rootflags=subvol=@ rw amd_pstate=active acpi_backlight=native nvidia-drm.modeset=1 nvidia-drm.fbdev=1 pcie_aspm=off
    initrd /EFI/VetraOS/initrd.img
}

menuentry "UEFI Firmware Settings (BIOS)" --class bios {
    fwsetup
}
EOF

# Embed grub.cfg AND the entire Obsidian Glass theme directly inside (memdisk) so boot theme loads instantaneously!
grub-mkstandalone \
  --format=x86_64-efi \
  --output="${OUT_DIR}/grubx64.efi" \
  --locales="" \
  --fonts="unicode" \
  "boot/grub/grub.cfg=${OUT_DIR}/grub.cfg" \
  "boot/grub/themes/vetra/theme.txt=${THEME_DIR}/theme.txt" \
  "boot/grub/themes/vetra/background.png=${THEME_DIR}/background.png" \
  "boot/grub/themes/vetra/select_w.png=${THEME_DIR}/select_w.png" \
  "boot/grub/themes/vetra/select_c.png=${THEME_DIR}/select_c.png" \
  "boot/grub/themes/vetra/select_e.png=${THEME_DIR}/select_e.png" \
  "boot/grub/themes/vetra/vetra-16.pf2=${THEME_DIR}/vetra-16.pf2" \
  "boot/grub/themes/vetra/vetra-20.pf2=${THEME_DIR}/vetra-20.pf2" \
  "boot/grub/themes/vetra/vetra-bold-22.pf2=${THEME_DIR}/vetra-bold-22.pf2" \
  "boot/grub/themes/vetra/icons/vetraos.png=${ICON_DIR}/vetraos.png" \
  "boot/grub/themes/vetra/icons/windows.png=${ICON_DIR}/windows.png" \
  "boot/grub/themes/vetra/icons/recovery.png=${ICON_DIR}/recovery.png" \
  "boot/grub/themes/vetra/icons/bios.png=${ICON_DIR}/bios.png"

ls -lh "${OUT_DIR}/grubx64.efi" "${THEME_DIR}/background.png"
echo "✓ Obsidian Glass GRUB2 Theme + Fixed Windows 11 Dual-Boot grubx64.efi READY!"
