#!/usr/bin/env python3
"""Installs VetraOS from an ISO on a virtual disk next to a pretend Windows, and starts it.

    python3 tests/vm/install_test.py build/vetraos-2.8.0-universal-amd64.iso [--bios] [--fs ext4]

Nothing outside the work folder is written, and the machine has no network. The disk needs about
12 GB. Everything the test does to the virtual disk happens inside the virtual machine.
"""
import argparse, os, shutil, subprocess, sys, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from machine import Machine, pack, tool

REPO = Path(__file__).resolve().parents[2]
SCRIPTS = REPO / "os/mkosi.extra/usr/local/bin"

# Prepares the disk like a computer with Windows on it, and remembers what must not change
PREPARE = r"""
set -e
if [ -d /sys/firmware/efi ]; then
  sgdisk -n1:0:+260M -t1:ef00 -n2:0:+16M -t2:0c01 -n3:0:+1G -t3:0700 -n4:0:0 -t4:8300 /dev/vda
else
  sgdisk -n1:0:+1M -t1:ef02 -n2:0:+16M -t2:0c01 -n3:0:+1G -t3:0700 -n4:0:0 -t4:8300 /dev/vda
fi
udevadm settle
mkntfs -Q -L Windows /dev/vda3
sha256sum < /dev/vda3 > /root/windows.sum
if [ -d /sys/firmware/efi ]; then
  mkfs.vfat -F32 /dev/vda1
  mount --mkdir /dev/vda1 /w
  mkdir -p /w/EFI/Microsoft/Boot
  head -c 2M /dev/urandom > /w/EFI/Microsoft/Boot/bootmgfw.efi
  echo settings > /w/EFI/Microsoft/Boot/BCD
  (cd /w && find EFI/Microsoft -type f | sort | xargs sha256sum) > /root/efi.sum
  umount /w
fi
"""

COMPARE = r"""
set -e
sha256sum < /dev/vda3 | diff - /root/windows.sum
if [ -d /sys/firmware/efi ]; then
  mount --mkdir /dev/vda1 /w
  (cd /w && find EFI/Microsoft -type f | sort | xargs sha256sum) | diff - /root/efi.sum
  test -s /w/EFI/VetraOS/grubx64.efi
  umount /w
fi
"""

# A console for the test on the installed system, which itself has none on the serial line
CONSOLE = r"""
set -e
mount --mkdir -o "$OPT" /dev/vda4 /i
u=/i/etc/systemd/system
printf '[Unit]\nDefaultDependencies=no\nConflicts=shutdown.target\n[Service]\nExecStart=/bin/bash --norc\nStandardInput=tty-force\nStandardOutput=inherit\nTTYPath=/dev/ttyS0\nRestart=always\nEnvironment="PS1=# " TERM=dumb\n' > $u/vm-test-console.service
mkdir -p $u/sysinit.target.wants
ln -sf ../vm-test-console.service $u/sysinit.target.wants/
ln -sf /dev/null $u/serial-getty@ttyS0.service
umount /i
"""


def check_installed(m, work, fs):
    """Everything about the system that was started from the disk. Returns what failed."""
    checks = {
        "computer name": ("hostname", "testpc"),
        "time zone": ("timedatectl show -p Timezone --value", "Africa/Cairo"),
        "language": ("cat /etc/default/locale /etc/locale.conf 2>/dev/null | grep -m1 ^LANG=", "LANG=ar_EG.UTF-8"),
        "failed services": ("systemctl --failed --no-legend --plain", ""),
        "live user is gone": ("getent passwd vibe | wc -l", "0"),
        "root cannot sign in": ("getent shadow root | cut -d: -f2 | cut -c1", "!"),
        "asks for a password at the start": ("systemctl cat getty@tty1 | grep -c -- '^ExecStart=.*--autologin'", "0"),
        "install log": ("test -s /var/log/vetra-install.log && grep -c Test-pass1 /var/log/vetra-install.log", "0"),
    }
    failed = []
    for what, (command, wanted) in checks.items():
        got = m.run(command, 60, ok=False)
        print(f"   {'ok  ' if got == wanted else 'FAIL'} {what}" + ("" if got == wanted else f": {got!r}"))
        if got != wanted:
            failed.append(what)

    print("7. Sign in with the password and reach the desktop")
    m.run("systemctl stop getty@tty1; systemd-run -q --unit=vm-desktop -p PAMName=su-l -p User=sara -p TTYPath=/dev/tty1 -p StandardInput=tty-force"
          " --setenv=XDG_SEAT=seat0 --setenv=XDG_VTNR=1 --setenv=WLR_RENDERER=pixman --setenv=ICED_BACKEND=tiny-skia bash -lc /usr/local/bin/vibe-session", 60)
    ok = m.run("for i in $(seq 60); do pgrep -u sara -x koda-bar && exit 0; sleep 1; done; exit 1", 90, ok=False)
    # The password itself: the same check that the sign-in makes
    right = m.run("python3 - <<'PY'\nimport ctypes, subprocess\ncrypt = ctypes.CDLL('libcrypt.so.1').crypt\ncrypt.restype = ctypes.c_char_p\n"
                  "h = subprocess.run(['getent', 'shadow', 'sara'], capture_output=True, text=True).stdout.split(':')[1].encode()\n"
                  "print(crypt(b'Test-pass1', h) == h, crypt(b'wrong', h) == h)\nPY", 30, ok=False)
    m.picture(work / "desktop.png")
    if not ok.strip():
        failed.append("desktop: " + m.run("journalctl -u vm-desktop --no-pager -n 30; tail -n 30 /run/user/1000/koda-bar.log", 30, ok=False))
    if right != "True False":
        failed.append(f"password: {right}")
    if fs == "btrfs":
        print("8. Save the state, break the system, go back")
        state = m.run("vetra-snapshot create 'before an update' | tail -n 1", 120)
        m.run("echo broken > /etc/vm-broken; mv /usr/bin/jq /usr/bin/jq.gone; echo mine > /home/sara/vm-mine; sync", 30)
        said = m.run(f"vetra-snapshot restore {state}", 120, ok=False)
        if "Done." not in said:
            failed.append(f"going back: {said}")
    return failed


def check_after_going_back(m):
    ok = m.run("[ ! -e /etc/vm-broken ] && [ -x /usr/bin/jq ] && [ \"$(cat /home/sara/vm-mine)\" = mine ] && findmnt -no SOURCE / | grep -q '/@\\]' && echo yes", 30, ok=False)
    return [] if ok == "yes" else ["the saved state was not used after the restart"]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("iso", type=Path)
    ap.add_argument("--bios", action="store_true", help="Legacy BIOS instead of UEFI")
    ap.add_argument("--fs", default="btrfs", choices=["btrfs", "ext4"])
    ap.add_argument("--work", type=Path, default=Path("vm-work"))
    ap.add_argument("--ram", type=int, default=3072)
    a = ap.parse_args()
    a.work.mkdir(parents=True, exist_ok=True)
    work = a.work.resolve()
    disk = work / "disk.qcow2"
    if disk.exists():
        disk.unlink()
    subprocess.run([tool("qemu-img"), "create", "-q", "-f", "qcow2", str(disk), "64G"], check=True)
    # The scripts of this source tree, so that the test shows the current state and not that of the ISO
    pack(work / "scripts.tar", {p.name: p for p in SCRIPTS.iterdir() if p.is_file() and p.read_bytes()[:4] != b"\x7fELF"})
    if shutil.which("xorriso"):
        extract = ["xorriso", "-osirrox", "on", "-indev", str(a.iso), "-extract", "/live/vmlinuz", str(work / "vmlinuz"),
                   "-extract", "/live/initrd", str(work / "initrd")]
    else:
        extract = [tool("7z"), "e", "-y", f"-o{work}", str(a.iso), "live/vmlinuz", "live/initrd"]
    subprocess.run(extract, check=True, capture_output=True)
    for name in ("vmlinuz", "initrd"):
        os.chmod(work / name, 0o600)
    drives = ["-drive", f"file={disk},if=virtio,format=qcow2,discard=unmap"]

    print("1. Start the live system")
    m = Machine(work, ["-kernel", work / "vmlinuz", "-initrd", work / "initrd", "-cdrom", a.iso.resolve(), *drives,
                       "-append", "boot=live components console=tty0 console=ttyS0 quiet loglevel=1 audit=0 " + Machine.RESCUE,
                       "-drive", f"file={work / 'scripts.tar'},if=virtio,format=raw,readonly=on"], uefi=not a.bios, ram=a.ram)
    m.rescue(300)
    m.run("mkdir -p /root/s && tar -xf /dev/vdb -C /root/s && timeout 90 systemctl is-system-running --wait; true", 240)

    print("2. Prepare a disk with Windows on it")
    m.run(PREPARE, 180)

    print("3. Refuse everything that is not the empty partition")
    efi = "" if a.bios else "--efi /dev/vda1"
    ask = f"printf 'Test-pass1' > /root/pw; /root/s/koda-installer --auto {efi} --user sara --password-file /root/pw"
    for target, reason in [("/dev/vda", "is not a partition"), ("/dev/vda3", "protected 'ntfs'"), ("/dev/vda2", "Microsoft reserved")]:
        answer = m.run(f"{ask} --root {target}", 60, ok=False)
        assert reason in answer and "Nothing on your disk was changed" in answer, answer
    m.run(COMPARE.replace("test -s /w/EFI/VetraOS/grubx64.efi", ""), 60)

    print("4. Install (some minutes)")
    began = time.time()
    m.run(f"{ask} --root /dev/vda4 --hostname testpc --fs {a.fs} --tz Africa/Cairo --lang ar_EG.UTF-8 --keyboard us,ara"
          " > /root/install.log 2>&1 || { tail -n 40 /root/install.log; false; }", 3600)
    print(f"   {time.time() - began:.0f} s")

    print("5. Windows is the same as before")
    m.run(COMPARE, 120)
    m.run(f"OPT={'subvol=@' if a.fs == 'btrfs' else 'defaults'}\n" + CONSOLE, 30)
    m.switch_off()

    print("6. Start from the disk")
    m = Machine(work, drives, uefi=not a.bios, ram=a.ram, screen=True)
    m.rescue(300)
    m.run("timeout 90 systemctl is-system-running --wait; true", 240)
    failed = check_installed(m, work, a.fs)
    m.switch_off()

    if a.fs == "btrfs":
        print("9. Start again: the saved state is used, personal files are kept")
        m = Machine(work, drives, uefi=not a.bios, ram=a.ram, screen=True)
        m.rescue(300)
        failed += check_after_going_back(m)
        if not a.bios:
            print("10. Write the boot menu again from the running system, then take it away")
            m.run("vetra-boot-setup repair --yes && test -s /boot/efi/EFI/VetraOS/grubx64.efi && test -s /boot/efi/EFI/Microsoft/Boot/bootmgfw.efi && ! findmnt /mnt/vetraos-repair", 300)
            m.run("vetra-boot-setup remove --yes", 60)
            left = m.run("ls /boot/efi/EFI; efibootmgr -v", 30, ok=False)
            if "VetraOS" in left or "bootmgfw.efi" not in left:
                failed.append(f"removing: {left}")
        m.switch_off()

    if failed:
        print("FAILED:\n" + "\n".join(failed))
        return 1
    print("vm-install-test-done")


if __name__ == "__main__":
    sys.exit(main())
