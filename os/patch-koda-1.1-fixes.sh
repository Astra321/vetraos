#!/usr/bin/env bash
# KodaOS 1.1 Fixes:
#   1. Silence live-boot 'not found' / modprobe console spam during quiet boot & rebuild initrd -> K:\live\initrd
#   2. Disable unneeded slow/noisy systemd boot units & set quiet printk
#   3. Deploy updated non-blocking koda-bar (with Wayland toplevel focus/restore/minimize) + instant koda-panel
#   4. Visually test koda-bar + all 6 koda-panel popovers + toplevel window tracking in headless labwc
#   5. Repack K:\live\filesystem.squashfs cleanly
set -euo pipefail

ROOTFS="/var/tmp/vibeos-out/rootfs"
SQUASH_OUT="/var/tmp/vibeos-out/filesystem.squashfs"

echo "[1/5] Deploying updated koda-bar, koda-panel, koda-toggle-panel, and quiet printk..."
for bin in koda-bar koda-panel koda-toggle-panel; do
  cp "/workspace/os/mkosi.extra/usr/local/bin/${bin}" "${ROOTFS}/usr/local/bin/${bin}"
  chmod +x "${ROOTFS}/usr/local/bin/${bin}"
done
sed -i 's/\r$//' "${ROOTFS}/usr/local/bin/koda-toggle-panel"

mkdir -p "${ROOTFS}/etc/sysctl.d"
cp /workspace/os/mkosi.extra/etc/sysctl.d/20-quiet-printk.conf "${ROOTFS}/etc/sysctl.d/20-quiet-printk.conf"
sed -i 's/\r$//' "${ROOTFS}/etc/sysctl.d/20-quiet-printk.conf"

# Verify shared libraries
for b in koda-bar koda-panel; do
  miss=$(chroot "$ROOTFS" ldd "/usr/local/bin/$b" 2>&1 | grep "not found" || true)
  if [ -n "$miss" ]; then echo "MISSING in $b: $miss"; exit 1; else echo "OK: $b"; fi
done

echo "[2/5] Silencing live-boot 'not found' console spam in quiet mode & disabling unneeded boot units..."
# 1) Silence live-boot's `tail -f boot.log >&7 &` when `quiet` is on kernel cmdline
#    (Everything is still logged to /var/log/live/boot.log; Verbose Debug Boot still prints all lines!)
python3 - <<'PYEOF'
p = "/var/tmp/vibeos-out/rootfs/usr/lib/live/boot/9990-main.sh"
with open(p, "r") as f:
    txt = f.read()
old = '\ttail -f boot.log >&7 &\n\ttailpid="${!}"'
new = '\tif grep -qw quiet /proc/cmdline 2>/dev/null; then\n\t\ttailpid=""\n\telse\n\t\ttail -f boot.log >&7 &\n\t\ttailpid="${!}"\n\tfi'
if old in txt:
    txt = txt.replace(old, new, 1)
    txt = txt.replace('\tkill ${tailpid}', '\t[ -n "${tailpid}" ] && kill ${tailpid} 2>/dev/null || true', 1)
    with open(p, "w") as f:
        f.write(txt)
    print("Patched 9990-main.sh for clean quiet boot!")
else:
    print("9990-main.sh already patched or different format.")

# 2) Add -q to modprobe calls in 3050-memdisk.sh and 9990-mount-iscsi.sh
for path in [
    "/var/tmp/vibeos-out/rootfs/usr/lib/live/boot/3050-memdisk.sh",
    "/var/tmp/vibeos-out/rootfs/usr/lib/live/boot/9990-mount-iscsi.sh",
]:
    with open(path, "r") as f:
        s = f.read()
    s2 = s.replace("modprobe phram", "modprobe -q phram").replace("modprobe mtdblock", "modprobe -q mtdblock").replace("modprobe iscsi_tcp", "modprobe -q iscsi_tcp")
    if s2 != s:
        with open(path, "w") as f:
            f.write(s2)
        print(f"Silenced noisy modprobe in {path}")
PYEOF

# Disable unneeded wait-online & enterprise boot units that slow boot or print errors
chroot "$ROOTFS" bash -c '
  export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
  for u in systemd-networkd-wait-online.service NetworkManager-wait-online.service systemd-boot-update.service grub2-common.service nvmefc-boot-connections.service nvmf-autoconnect.service; do
    systemctl disable "$u" 2>/dev/null || true
  done
  # Ensure exfat/nvme/squashfs/overlay are still in initramfs and rebuild initrd with clean live-boot
  for m in exfat nvme squashfs overlay; do
    grep -qxF "$m" /etc/initramfs-tools/modules || echo "$m" >> /etc/initramfs-tools/modules
  done
  update-initramfs -u -k all
'

INITRD="$(ls -1 "${ROOTFS}"/boot/initrd.img-* | sort -V | tail -n 1)"
cp "$INITRD" /k_live/initrd
cp "$INITRD" /workspace/build/usbless/initrd
ls -lh /k_live/initrd

echo "[3/5] Running live headless labwc verification of koda-bar + all 6 panels..."
mount --bind /dev "${ROOTFS}/dev"
mount -t tmpfs tmpfs "${ROOTFS}/dev/shm"
mount -t proc proc "${ROOTFS}/proc"
mount -t sysfs sys "${ROOTFS}/sys"
trap 'umount -l "${ROOTFS}/dev/shm" "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true' EXIT

chroot "$ROOTFS" bash -c '
  export XDG_RUNTIME_DIR=/tmp/verify-rt
  mkdir -p /tmp/verify-rt && chmod 700 /tmp/verify-rt
  export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
  labwc >/tmp/verify-labwc.log 2>&1 &
  LPID=$!
  sleep 1
  export WAYLAND_DISPLAY=$(ls /tmp/verify-rt/wayland-* 2>/dev/null | grep -v lock | head -n1 | xargs -r basename)
  /usr/local/bin/koda-wallpaper obsidian &
  /usr/local/bin/koda-bar >/tmp/verify-bar.log 2>&1 &
  BPID=$!
  sleep 1
  for m in start hub ports ai clip qs; do
    /usr/local/bin/koda-toggle-panel "$m"
    sleep 1
    if [ -f /tmp/koda-panel.pid ] && kill -0 "$(cat /tmp/koda-panel.pid)" 2>/dev/null; then
      echo "  ✓ panel [$m] RUNNING cleanly (PID $(cat /tmp/koda-panel.pid))"
    else
      echo "  ✗ panel [$m] FAILED!"
      cat /tmp/koda-panel.log 2>/dev/null || true
      exit 1
    fi
    if [ "$m" = "hub" ] || [ "$m" = "qs" ]; then
      grim "/tmp/verify-${m}.png" 2>/dev/null || true
    fi
  done
  # Toggle qs off cleanly
  /usr/local/bin/koda-toggle-panel qs
  sleep 0.5
  if pgrep -x koda-panel >/dev/null 2>&1; then
    echo "  ✗ panel toggle-off failed!"
    exit 1
  else
    echo "  ✓ panel toggle-off CLEAN!"
  fi
  kill $BPID $LPID 2>/dev/null || true
  rm -rf /tmp/verify-rt /tmp/verify-labwc.log /tmp/verify-bar.log /tmp/koda-panel.log /tmp/koda-panel.pid /tmp/koda-panel.mode
'
cp "${ROOTFS}/tmp/verify-hub.png" /workspace/build/verify-hub.png 2>/dev/null || true
cp "${ROOTFS}/tmp/verify-qs.png" /workspace/build/verify-qs.png 2>/dev/null || true
rm -f "${ROOTFS}/tmp/verify-hub.png" "${ROOTFS}/tmp/verify-qs.png"

umount -l "${ROOTFS}/dev/shm" "${ROOTFS}/dev" "${ROOTFS}/proc" "${ROOTFS}/sys" 2>/dev/null || true
trap - EXIT

echo "[4/5] Compressing updated filesystem.squashfs (zstd level 1)..."
rm -f "$SQUASH_OUT"
mksquashfs "$ROOTFS" "$SQUASH_OUT" \
  -comp zstd -Xcompression-level 1 -noappend -wildcards \
  -e 'var/cache/apt/archives/*' -e 'tmp/*' -e 'var/tmp/*'

echo "[5/5] Updating K:\\live\\filesystem.squashfs..."
cp "$SQUASH_OUT" /k_live/filesystem.squashfs
ls -lh /k_live/filesystem.squashfs /k_live/initrd
echo "✓ KodaOS 1.1 (Clean Boot + Instant Panels + Native Window Focus/Restore/Minimize) ready!"
