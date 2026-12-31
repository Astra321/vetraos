import os
import sys
import tarfile

# Usage: pack-stage.py <os folder> <output.tar> [--include-my-skills]

src = sys.argv[1]
out = sys.argv[2]
# Personal skills copied from this PC stay out of the image unless asked for
SKIP_PATHS = set() if "--include-my-skills" in sys.argv[3:] else {"mkosi.extra/usr/share/vibeos/skills/local"}

SKIP_DIRS = {".git", "node_modules", "__pycache__", ".venv"}


def as_root(info):
    """Windows user ids mean nothing inside the image."""
    info.uid = info.gid = 0
    info.uname = info.gname = "root"
    return info


count = 0
skipped = 0

with tarfile.open(out, "w") as tf:
    for root, dirs, files in os.walk(src):
        here = os.path.relpath(root, src).replace("\\", "/")
        dirs[:] = [d for d in dirs if d not in SKIP_DIRS and f"{here}/{d}" not in SKIP_PATHS]
        for name in files:
            full = os.path.join(root, name)
            rel = os.path.relpath(full, src).replace("\\", "/")
            try:
                if os.path.islink(full) and not os.path.exists(full):
                    skipped += 1
                    continue
                tf.add(full, arcname=rel, recursive=False, filter=as_root)
                count += 1
            except OSError as e:
                print(f"warning: not packed: {rel} ({e})", file=sys.stderr)
                skipped += 1

size_mb = os.path.getsize(out) / (1024 * 1024)
print(f"Packed {count} files ({size_mb:.1f} MB, skipped {skipped} unreadable/broken links) -> {out}")
