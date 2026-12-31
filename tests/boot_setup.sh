#!/usr/bin/env bash
# vetra-boot-setup and vetra-snapshot with stand-ins for disks and firmware. Nothing real is touched.
set -u
FAILS=0; fail() { FAILS=1; echo "FAIL $*"; }
B="$(cd "$(dirname "$0")/.." && pwd)/os/mkosi.extra/usr/local/bin"
T=$(mktemp -d)
sed '/^CMD="/,$d' "$B/vetra-boot-setup" >"$T/boot.sh"
. "$T/boot.sh"; set +e; EFI="" YES=1

A=c0ffee00-1111-2222-3333-444455556666; O=deadbeef-1111-2222-3333-444455556666
# --- Only the entries of one EFI partition are ours to delete
efibootmgr() { cat <<EOF
BootCurrent: 0001
Boot0000* Windows Boot Manager	HD(1,GPT,$A,0x800,0x32000)/File(\EFI\Microsoft\Boot\bootmgfw.efi)
Boot0001* VetraOS	HD(1,GPT,$A,0x800,0x32000)/File(\EFI\VETRAOS\GRUBX64.EFI)
Boot0002* VetraOS	HD(1,GPT,$O,0x800,0x32000)/File(\EFI\VetraOS\grubx64.efi)
Boot0003* VetraOS	HD(1,MBR,0x1234abcd,0x800,0x32000)/File(\EFI\VetraOS\grubx64.efi)
EOF
}
lsblk() { case "$*" in
  *PARTUUID*p1) echo "$A" ;; *PARTUUID*q1) echo "$O" ;; *PARTUUID*m1) echo 1234abcd-01 ;; *PARTUUID*) echo ;;
  *PARTTYPE*) printf '/dev/%s c12a7328-f81f-11d2-ba4b-00a0c93ec93b\n' $ESPS ;;
  *PKNAME*usb1|*PKNAME*usb2) echo usb ;; *PKNAME*) echo disk ;;
  *FSTYPE*) printf '/dev/p1 vfat\n/dev/p2 ntfs\n/dev/p3 btrfs\n/dev/p4 btrfs\n/dev/p5 ext4\n' ;; esac; }
[ "$(our_boot_entries /dev/p1)" = 0001 ] || fail "entries of p1: $(our_boot_entries /dev/p1)"
[ "$(our_boot_entries /dev/q1)" = 0002 ] || fail "entries of q1"
[ "$(our_boot_entries /dev/m1)" = 0003 ] || fail "entries on an MBR disk"
[ -z "$(our_boot_entries /dev/x1)" ] || fail "a partition without an id matches everything"

# --- Other installed systems are found and get into the menu
sys() { mkdir -p "$T/$1/usr/local/bin" "$T/$1/etc" "$T/$1/boot/grub"; echo "#!/bin/sh" >"$T/$1/usr/local/bin/vibe-session"; chmod +x "$T/$1/usr/local/bin/vibe-session"
  echo "$2" >"$T/$1/etc/vetraos-version"; printf '# /boot/efi was here\nUUID=ESP-%s /boot/efi vfat umask=0077 0 1\n' "$1" >"$T/$1/etc/fstab"; }
sys p3 "2.7.2 Obsidian"; echo entry >"$T/p3/boot/grub/vetra.cfg"; sys p4 "2.7.1 Obsidian"; mkdir -p "$T/p5/etc"
findmnt() { [ "$*" = "-no SOURCE /" ] && echo "${RUNNING:-/dev/live}"; }
mount() { local d=${*: -2:1} t=${*: -1}; cp -r "$T/$(basename "$d")/." "$t/"; }
umount() { find "$1" -mindepth 1 -delete; }
blkid() { case "$*" in *UUID*) echo "ID-$(basename "${*: -1}")" ;; *TYPE*) echo vfat ;; esac; }
want=$(printf '/dev/p3\t2.7.2 Obsidian\tID-p3\tbtrfs\tESP-p3\tyes\n/dev/p4\t2.7.1 Obsidian\tID-p4\tbtrfs\tESP-p4\tno')
[ "$(find_systems)" = "$want" ] || fail "systems: $(find_systems)"
[ "$(find_systems /dev/p3 | cut -f1)" = /dev/p4 ] || fail "the partition that is erased is listed"
[ "$(RUNNING='/dev/p4[/@]' find_systems | cut -f1)" = /dev/p3 ] || fail "the running system is listed"
menu="$(other_systems /dev/p9)"
grep -qF 'if [ -s ($other1)/@/boot/grub/vetra.cfg ]; then' <<<"$menu" && grep -q -- '--set=other_root ID-p3' <<<"$menu" || fail "menu: $menu"
grep -q ID-p4 <<<"$menu" && fail "a system without a menu of its own cannot be started this way"
[ -z "$(other_systems /dev/p3)" ] || fail "the system lists itself"

# --- Repair finds an EFI partition that Windows has made again
findfs() { [ "$1" = UUID=known ] && echo /dev/known; }
ROOT=/dev/p3; ESPS="p1"
[ "$(choose_efi UUID=known 2>/dev/null)" = /dev/known ] || fail "the system's own EFI partition"
[ "$(choose_efi UUID=gone 2>/dev/null)" = /dev/p1 ] || fail "the only EFI partition"
ESPS="p1 q1"; choose_efi UUID=gone >/dev/null 2>&1 && fail "guesses between two"
[ "$(EFI=/dev/q1 choose_efi UUID=gone)" = /dev/q1 ] || fail "--efi is ignored"
ESPS="p1 usb1"; findmnt() { [ "$*" = "-no SOURCE /run/live/medium" ] && echo /dev/usb2; }
[ "$(choose_efi UUID=gone 2>/dev/null)" = /dev/p1 ] || fail "the USB stick counts"
printf '# /boot/efi comment\nUUID=r / btrfs x 0 0\nUUID=gone /boot/efi vfat umask=0077 0 1\n' >"$T/fstab"
write_efi_line "$T/fstab" NEW
[ "$(grep -c /boot/efi "$T/fstab")" = 2 ] && grep -qE '^UUID=NEW +/boot/efi +vfat +umask=0077,nofail' "$T/fstab" && grep -q '^UUID=r ' "$T/fstab" || fail "fstab: $(cat "$T/fstab")"

# --- The new boot program is in place before anything old goes
M=$T/new; mkdir -p "$M/boot/grub" "$M/boot/efi/$OURS" "$M/etc/kernel/postinst.d" "$M/usr/lib/grub/x86_64-efi"
: >"$M/boot/vmlinuz-6.1"; echo i >"$M/boot/initrd.img-6.1"
old_state() { echo old >"$M/etc/kernel/postinst.d/zz-vetra-efi-sync"; echo k >"$M/boot/efi/$OURS/vmlinuz"; echo old >"$M/boot/efi/$OURS/grubx64.efi"; }
unset -f lsblk; lsblk() { echo; }
chroot() { shift; [ "$1" != grub-mkstandalone ] || [ "$GRUB" = fails ] || echo menu >"$M/boot/grub/vetra-grubx64.efi"; [ "$GRUB" != fails ]; }
find_systems() { :; }; efibootmgr() { return 1; }; hardware_flags() { :; }; sync() { :; }
old_state; GRUB=fails; (set -e; install_boot "$M" /dev/p3 /dev/p1) >/dev/null 2>&1 && fail "a failed build went unnoticed"
[ -e "$M/etc/kernel/postinst.d/zz-vetra-efi-sync" ] && [ -e "$M/boot/efi/$OURS/vmlinuz" ] && [ "$(cat "$M/boot/efi/$OURS/grubx64.efi")" = old ] || fail "the old start-up is damaged after a failure"
old_state; GRUB=works; (set -e; install_boot "$M" /dev/p3 /dev/p1) >"$T/out" 2>&1 || fail "install: $(tail -n 3 "$T/out")"
[ ! -e "$M/etc/kernel/postinst.d/zz-vetra-efi-sync" ] && [ ! -e "$M/boot/efi/$OURS/vmlinuz" ] && [ "$(cat "$M/boot/efi/$OURS/grubx64.efi")" = menu ] || fail "the new start-up is not complete"
[ -e "$M/etc/kernel/postinst.d/zz-vetra-boot-menu" ] || fail "no kernel hook"
# Legacy BIOS: the menu comes before the program that needs it
blkid() { case "$*" in *UUID*) echo ID ;; *) echo ext4 ;; esac; }
mkdir -p "$M/etc/default"; ORDER=""; chroot() { shift; ORDER="$ORDER $1"; [ "$1" != update-grub ] || echo vmlinuz >"$M/boot/grub/grub.cfg"; }
install_boot "$M" /dev/p3 "" >/dev/null; [ "$ORDER" = " update-grub grub-install" ] || fail "BIOS order:$ORDER"
grep -q '^update-grub' "$M/etc/kernel/postinst.d/zz-vetra-boot-menu" || fail "new kernels never reach the BIOS menu"
unset -f mount umount findmnt blkid lsblk chroot sync efibootmgr findfs find_systems

# --- Saved states: the oldest make room, the newest stays
sed '/^case "\${1:-}" in/,$d' "$B/vetra-snapshot" >"$T/snap.sh"
. "$T/snap.sh"; set +e; DIR=$T/states; MENU=true
subvolume() { echo /@; }
btrfs() { case "$1 $2" in "subvolume snapshot") mkdir -p "$4/etc" ;; "subvolume delete") rm -rf "${*: -1}" ;; esac; }
timeout() { shift; "$@"; }
fill() { rm -rf "$DIR"; local n; for n in "$@"; do mkdir -p "$DIR/vetra-2026010$n-000000/etc"; done; }
free_kb() { [ "$(ls "$DIR" | wc -l)" -le "$ROOM" ] && echo 9000000 || echo 1000; }
fill 1 2 3; ROOM=1; (create test) >/dev/null || fail "no state although old ones could make room"
[ -d "$DIR/vetra-20260103-000000" ] && [ "$(ls "$DIR" | wc -l)" = 2 ] || fail "wrong states went: $(ls "$DIR")"
fill 1 2 3; ROOM=0; (create test) >/dev/null && fail "saved on a full disk"
[ "$(ls "$DIR")" = vetra-20260103-000000 ] || fail "the last state went too: $(ls "$DIR")"
fill 1 2 3; ROOM=99; (create test) >/dev/null; [ "$(ls "$DIR" | wc -l)" = 3 ] && [ ! -d "$DIR/vetra-20260101-000000" ] || fail "more than three states"
fill 1 2; (delete vetra-20260101-000000) >/dev/null || fail delete; [ "$(ls "$DIR")" = vetra-20260102-000000 ] || fail "deleted: $(ls "$DIR")"
(delete ../../etc) >/dev/null && fail "a path was accepted as a name"
subvolume() { echo /@snapshots/vetra-20260102-000000; }; (delete vetra-20260102-000000) >/dev/null && fail "the running state was deleted"

rm -rf "$T"; echo boot-setup-tests-done
exit "$FAILS"
