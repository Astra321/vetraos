"""A virtual machine without network, driven over its serial console. Works on Linux and Windows."""
import atexit, io, os, re, shutil, socket, subprocess, tarfile, time
from pathlib import Path

WINDOWS = os.name == "nt"


def tool(name):
    found = shutil.which(name) or (WINDOWS and shutil.which(name, path=r"C:\Program Files\qemu"))
    if not found:
        raise SystemExit(f"{name} is missing. On Debian: apt install qemu-system-x86 qemu-utils ovmf")
    return str(found)


def firmware():
    """UEFI firmware and an empty store for its settings."""
    share = Path(tool("qemu-system-x86_64")).parent / "share"
    for code, settings in [
        ("/usr/share/OVMF/OVMF_CODE_4M.fd", "/usr/share/OVMF/OVMF_VARS_4M.fd"),
        ("/usr/share/OVMF/OVMF_CODE.fd", "/usr/share/OVMF/OVMF_VARS.fd"),
        (share / "edk2-x86_64-code.fd", share / "edk2-i386-vars.fd"),
    ]:
        if Path(code).exists():
            return Path(code), Path(settings)
    raise SystemExit("No UEFI firmware found (package ovmf).")


def pack(target, files):
    """An archive that the machine reads straight from a drive: {name in the machine: path or bytes}."""
    with tarfile.open(target, "w") as tar:
        for name, source in files.items():
            data = source if isinstance(source, bytes) else Path(source).read_bytes()
            info = tarfile.TarInfo(name)
            info.size, info.mode = len(data), 0o755
            tar.addfile(info, io.BytesIO(data))
    with open(target, "ab") as f:
        f.write(b"\0" * 1048576)


class Machine:
    def __init__(self, work, args, uefi=True, ram=2560, port=4555, screen=False):
        self.work, self.port, self.log = Path(work), port, open(Path(work) / "serial.log", "ab")
        # A PC of today. On QEMU's default from 1996, Linux 7.3 with UEFI gets no answer from the disc drive.
        cmd = [tool("qemu-system-x86_64"), "-machine", "q35", "-m", str(ram), "-smp", str(min(4, os.cpu_count() or 2)), "-nic", "none",
               "-serial", f"tcp:127.0.0.1:{port},server=on,wait=on", "-qmp", f"tcp:127.0.0.1:{port + 1},server=on,wait=off",
               "-display", "none", "-vga", "virtio" if screen else "std"]
        if WINDOWS:
            cmd += ["-accel", "whpx,kernel-irqchip=off", "-accel", "tcg"]
        else:
            cmd += ["-accel", "kvm", "-accel", "tcg"]
        if uefi:
            code, settings = firmware()
            # Without a template: empty flash memory, which the firmware fills itself
            empty = settings.read_bytes() if settings.exists() else b"\xff" * 540672
            store = self.work / "uefi-settings.fd"
            if WINDOWS:
                # Hyper-V cannot run code from flash memory. As plain memory it works, but the
                # firmware then forgets its boot entries when the machine is switched off.
                store.write_bytes(empty + code.read_bytes())
                cmd += ["-bios", str(store)]
            else:
                if not store.exists():
                    store.write_bytes(empty)
                cmd += ["-drive", f"if=pflash,format=raw,unit=0,readonly=on,file={code}",
                        "-drive", f"if=pflash,format=raw,unit=1,file={store}"]
        self.process = subprocess.Popen([*cmd, *map(str, args)], stdout=open(self.work / "qemu.log", "ab"), stderr=subprocess.STDOUT)
        # Also after an error: the next test would otherwise talk to this machine
        atexit.register(self.process.kill)
        self.console = self.connect(port)
        self.text = ""

    def connect(self, port):
        for _ in range(100):
            if self.process.poll() is not None:
                raise SystemExit("QEMU stopped: " + (self.work / "qemu.log").read_text(errors="replace")[-600:])
            try:
                return socket.create_connection(("127.0.0.1", port), timeout=2)
            except OSError:
                time.sleep(0.1)
        raise SystemExit("QEMU does not answer.")

    def send(self, line):
        self.console.sendall(line.encode() + b"\n")

    def wait_for(self, pattern, seconds):
        """Everything up to the pattern; the rest stays for the next call."""
        end = time.time() + seconds
        while True:
            hit = re.search(pattern, self.text)
            if hit:
                before, self.text = self.text[: hit.start()], self.text[hit.end():]
                return before, hit
            if time.time() > end:
                raise TimeoutError(f"{seconds} s without {pattern!r}. Last output:\n{self.text[-1500:]}")
            self.console.settimeout(1)
            try:
                data = self.console.recv(65536)
            except socket.timeout:
                continue
            if not data:
                raise SystemExit("The machine switched itself off.\n" + self.text[-1500:])
            self.log.write(data)
            self.log.flush()
            self.text += re.sub(r"\x1b\[[0-9;?]*[A-Za-z]|\r", "", data.decode("utf-8", "replace"))

    def login(self, user, password, seconds=240):
        self.wait_for(r"\n[\w.-]+ login: ", seconds)
        # Early input can be lost while the console is still being set up
        for left in (2, 1, 0):
            self.send(user)
            try:
                self.wait_for(r"[Pp]assword:", 15)
                break
            except TimeoutError:
                if not left:
                    raise
        self.send(password)
        self.wait_for(r"[$#] ", 60)
        self.quiet_shell()

    # Kernel options that put a root console on the serial line, before and without any sign-in
    RESCUE = "systemd.debug_shell=1 systemd.default_debug_tty=ttyS0 systemd.mask=serial-getty@ttyS0.service"

    def rescue(self, seconds=240):
        self.wait_for(r"# ", seconds)
        self.quiet_shell()

    def quiet_shell(self):
        # No echo, no line editing, no paging: only the answers of the commands come back
        self.send("exec env PS1= PS2= TERM=dumb SYSTEMD_PAGER= bash --norc --noediting")
        self.send("stty -echo cols 200; echo rea''dy")
        self.wait_for(r"ready\n", 20)

    def run(self, command, seconds=60, ok=True):
        # The markers are written in two pieces, so that an echo of the command is not taken for them
        self.send("{ echo '@<''@'\n" + command + "\n} </dev/null 2>&1; echo '@@'$?'@@'")
        out, hit = self.wait_for(r"@@(\d+)@@\n", seconds)
        out = out.split("@<@\n")[-1]
        if ok and hit.group(1) != "0":
            raise AssertionError(f"exit {hit.group(1)}: {command}\n{out[-3000:]}")
        return out.strip()

    def switch_off(self, seconds=90):
        """The orderly way, as from the menu."""
        self.send("systemctl poweroff || sudo systemctl poweroff")
        try:
            self.process.wait(seconds)
        except subprocess.TimeoutExpired:
            self.kill()
            raise AssertionError("The machine did not switch off.")

    def kill(self):
        self.process.kill()
        self.process.wait()

    def picture(self, target):
        import json
        with self.connect(self.port + 1) as s:
            f = s.makefile("rw")
            f.readline()
            for c in [{"execute": "qmp_capabilities"}, {"execute": "screendump", "arguments": {"filename": str(target), "format": "png"}}]:
                f.write(json.dumps(c) + "\n")
                f.flush()
                f.readline()
        time.sleep(1)
