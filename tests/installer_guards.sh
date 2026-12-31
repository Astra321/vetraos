#!/usr/bin/env bash
# Runs only the checks of koda-installer (up to "Install Plan") against simulated disks
set -u
SRC=${1:-os/mkosi.extra/usr/local/bin/koda-installer}; T=$(mktemp -d); mkdir -p "$T/efi" "$T/boot" "$T/dev" "$T/zone/Africa"; : > "$T/zone/Africa/Cairo"
printf "en_US.UTF-8 UTF-8\nar_EG.UTF-8 UTF-8\n" > "$T/supported"; printf '! layout\n  us  English (US)\n  ara  Arabic\n! variant\n  dvorak  us: x\n' > "$T/base.lst"
head -c 100000 /dev/zero > "$T/boot/vmlinuz-1"; head -c 100000 /dev/zero > "$T/boot/initrd.img-1"
mkdir -p "$T/sys/usr/bin" "$T/sys/usr/sbin" "$T/sys/usr/lib/grub/x86_64-efi"
for f in bin/rsync sbin/mkfs.btrfs sbin/mkfs.ext4 sbin/locale-gen sbin/update-initramfs bin/grub-mkstandalone lib/grub/x86_64-efi/modinfo.sh; do : > "$T/sys/usr/$f"; done
: > "$T/sys/usr/bin/login"
stand_in() { echo '[ "$1" != systems ] || printf "%b" "${OTHER:-}"' > "$T/vetra-boot-setup"; }
stand_in  # the installer looks for it beside itself
for d in disk p1 p2 p3 p4 p5 p6 p7 p8 p9; do : > "$T/dev/$d"; done
{ echo 'set -euo pipefail'
  cat <<'S'
d() { basename "$1"; }
lsblk() { local f=$2 n; [ $# -ge 3 ] || { printf 'ext4\n%s\n' "${OTHERFS:-ntfs}"; return; }; n=$(d "$3"); case "$f:$n" in
  TYPE:disk) echo disk;; TYPE:*) echo part;; PKNAME:*) echo disk;; PTTYPE:*) echo gpt;;
  PARTTYPE:p1) echo C12A7328-F81F-11D2-BA4B-00A0C93EC93B;; PARTTYPE:p3) echo de94bba4-06d1-4d40-a16a-bfd50179d6ac;;
  PARTTYPE:*) echo 0fc63daf-8483-4772-8e79-3d69d8477de4;;
  FSTYPE:p1) echo vfat;; FSTYPE:p2) echo ntfs;; FSTYPE:p4) echo crypto_LUKS;; FSTYPE:p5) echo ext4;; FSTYPE:*) echo;;
  MOUNTPOINTS:p5) echo /;; MOUNTPOINTS:*) echo;; esac; }
blkid() { case "$(d "${@: -1}")" in p1) echo vfat;; p7) return 8;; *) return 2;; esac; }
blockdev() { [ "$(d "$2")" = p6 ] && echo 1000000000 || echo 50000000000; }
mount() { :; }; umount() { :; }; id() { case "$*" in "-u") echo 0;; "-u daemon") echo 1;; "-gn 1000") echo vibe;; *) return 1;; esac; }
getent() { [ "$2" = audio ] && echo audio:x:29: || return 2; }
df() { printf 'h\nx 1 1 %s 1 x\n' "${ESPFREE:-900000}"; }
S
  sed -n '1,/^echo "Install Plan:"/p' "$SRC" | sed '1d;$d' | sed -E -e 's/\[ -b /[ -e /g' -e "s#/sys/firmware/efi#$T/efi#g; s#/usr/share/zoneinfo#$T/zone#g; s#/usr/share/i18n/SUPPORTED#$T/supported#g; s#/usr/share/X11/xkb/rules/base.lst#$T/base.lst#g; s#(/usr/s?bin/|/usr/lib/grub/)#$T/sys\\1#g; s#/var/log#\$LOGDIR#g; s#/boot/vmlinuz#$T/boot/vmlinuz#g; s#/boot/initrd#$T/boot/initrd#g"
  echo 'STAGE=done; echo ACCEPTED'; } > "$T/i.sh"
# Every case gets its own folder and runs beside the others: they do nothing but wait for small programs
N=0
run() { N=$((N+1)); mkdir -p "$T/case$N"; one "$T/case$N" "$@" > "$T/case$N/result" 2>&1 & [ $((N % 8)) -ne 0 ] || wait; }
one() { local dir=$1 want=$2 name=$3 out; shift 3; printf 'pw\n' > "$dir/pw"
  out=$(LOGDIR="$dir" bash "$T/i.sh" --auto --password-file "$dir/pw" "$@" 2>&1)
  if grep -qF "$want" <<<"$out"; then echo "ok   $name"; else echo "FAIL $name: $(tail -8 <<<"$out")"; fi
  [ "$name" = "argv password" ] || [ ! -e "$dir/pw" ] || echo "FAIL pw file kept"
  [ ! -e "$dir/vetra-install.log" ] || ! grep -q "^pw$" "$dir/vetra-install.log" || echo "FAIL password in the log"; }
D=$T/dev; ok="--efi $D/p1 --user tester"
run ACCEPTED "empty partition" --root $D/p8 $ok
run "not a partition" "whole disk" --root $D/disk $ok
run "protected 'ntfs'" "Windows" --root $D/p2 $ok
run "recovery" "WinRE" --root $D/p3 $ok
run "crypto_luks" "LUKS" --root $D/p4 $ok
run "in use by the running" "active root" --root $D/p5 $ok
run "too small" "small" --root $D/p6 $ok
run "several filesystems" "ambiguous" --root $D/p7 $ok
run "protected 'vfat'" "ESP as root" --root $D/p1 --efi $D/p9 --user tester; run "cannot be the same" "same" --root $D/p1 $ok
run "not FAT32" "bad ESP" --root $D/p8 --efi $D/p9 --user tester
run "Invalid username" "root user" --root $D/p8 --efi $D/p1 --user root
run "reserved" "system user" --root $D/p8 --efi $D/p1 --user daemon
run "reserved" "system group" --root $D/p8 --efi $D/p1 --user audio
run "Unknown timezone" "tz" --root $D/p8 $ok --tz ../../etc/passwd
run "Use --password-file" "argv password" --root $D/p8 $ok --password x
ESPFREE=100 run "needs" "full ESP" --root $D/p8 $ok
ESPFREE=16000 run "needs" "ESP just too full" --root $D/p8 $ok
ESPFREE=17000 run ACCEPTED "nearly full ESP, only the menu goes there" --root $D/p8 $ok
run ACCEPTED "Arabic, two layouts" --root $D/p8 $ok --lang ar_EG.UTF-8 --keyboard us,ara
run "Unknown language" "language" --root $D/p8 $ok --lang "xx_XX.UTF-8"
run "Unknown keyboard" "keyboard" --root $D/p8 $ok --keyboard us,dvorak
run "Unknown keyboard" "keyboard with a quote" --root $D/p8 $ok --keyboard "us';id"
run "Latin letters" "only an Arabic keyboard" --root $D/p8 $ok --keyboard ara
run "yes or no" "autologin" --root $D/p8 $ok --autologin maybe
OTHERFS=BitLocker run "recovery key" "BitLocker without confirmation" --root $D/p8 $ok
OTHERFS=BitLocker run ACCEPTED "BitLocker confirmed" --root $D/p8 $ok --recovery-key-ready
OTHER='/dev/x5\t2.7.1 Obsidian\tU\tbtrfs\tvfat\tno\n' run "could not be started any more" "an old VetraOS on the same EFI partition" --root $D/p8 $ok
OTHER='/dev/x5\t2.7.1 Obsidian\tU\tbtrfs\telsewhere\tno\n' run ACCEPTED "an old VetraOS on another disk" --root $D/p8 $ok
OTHER='/dev/x5\t2.7.2 Obsidian\tU\tbtrfs\tvfat\tyes\n' run "gets an entry in the boot menu" "a newer VetraOS beside this one" --root $D/p8 $ok

wait
rm "$T/vetra-boot-setup"
run "incomplete: " "no boot menu program" --root $D/p8 $ok
wait
stand_in
rm "$T/sys/usr/bin/login"
run "incomplete: " "no login program" --root $D/p8 $ok
run ACCEPTED "no login program, automatic sign-in" --root $D/p8 $ok --autologin yes
wait
for i in $(seq "$N"); do cat "$T/case$i/result"; done | tee "$T/results"
if grep -q ^FAIL "$T/results" || [ "$(grep -c ^ok "$T/results")" -ne "$N" ]; then FAILS=1; fi
grep -q "Bare-Metal" "$T/case1/vetra-install.log" || { FAILS=1; echo "FAIL no log"; }

# ---- Language, keyboard and sign-in, written into a folder that stands for the new system ----
fail() { FAILS=1; echo "FAIL $*"; }
M=$T/new; mkdir -p "$M/etc/default" "$M/etc/systemd/system/getty@tty1.service.d" "$M/home/sara/.vibeos"
printf '# en_US.UTF-8 UTF-8\n# ar_EG.UTF-8 UTF-8\n# de_DE.UTF-8 UTF-8\n' > "$M/etc/locale.gen"
printf "export API_KEY='k=1'\nXKB_DEFAULT_LAYOUT=de\n" > "$M/home/sara/.vibeos/env"
echo "--autologin vibe" > "$M/etc/systemd/system/getty@tty1.service.d/autologin.conf"
( set -euo pipefail; CALLS=""; chroot() { shift; echo "$*" >> "$T/calls"; }; chown() { :; }
  . <(sed -n '/^apply_region() {/,/^}/p' "$SRC"); . <(sed -n '/^apply_sign_in() {/,/^}/p' "$SRC")
  MNT=$M TARGET_USER=sara TARGET_LANG=ar_EG.UTF-8 TARGET_KEYBOARD=us,ara AUTOLOGIN=no
  apply_region; apply_sign_in ) || fail "region: stopped"
grep -qx "ar_EG.UTF-8 UTF-8" "$M/etc/locale.gen" && grep -qx "en_US.UTF-8 UTF-8" "$M/etc/locale.gen" && grep -qx "# de_DE.UTF-8 UTF-8" "$M/etc/locale.gen" || fail "locale.gen"
grep -qx "locale-gen" "$T/calls" && grep -qx "update-locale LANG=ar_EG.UTF-8" "$T/calls" || fail "locale calls"
grep -qx "export API_KEY='k=1'" "$M/home/sara/.vibeos/env" && [ "$(grep -c XKB_DEFAULT_LAYOUT "$M/home/sara/.vibeos/env")" = 1 ] && grep -qx "export XKB_DEFAULT_LAYOUT='us,ara'" "$M/home/sara/.vibeos/env" || fail "keyboard of the desktop"
grep -qx 'XKBLAYOUT="us,ara"' "$M/etc/default/keyboard" || fail "keyboard of the console"
[ ! -e "$M/etc/systemd/system/getty@tty1.service.d/autologin.conf" ] || fail "still signs in by itself"
( . <(sed -n '/^apply_sign_in() {/,/^}/p' "$SRC"); MNT=$M TARGET_USER=sara AUTOLOGIN=yes; apply_sign_in )
grep -q -- "--autologin sara --noclear %I \$TERM" "$M/etc/systemd/system/getty@tty1.service.d/autologin.conf" || fail "automatic sign-in"
rm -rf "$T"
exit "${FAILS:-0}"
