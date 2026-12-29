import os
import sys
import tarfile

src = sys.argv[1]
out = sys.argv[2]

SKIP_DIRS = {".git", "node_modules", "__pycache__", ".venv"}
count = 0
skipped = 0

with tarfile.open(out, "w") as tf:
    for root, dirs, files in os.walk(src):
        dirs[:] = [d for d in dirs if d not in SKIP_DIRS]
        for name in files:
            full = os.path.join(root, name)
            rel = os.path.relpath(full, src).replace("\\", "/")
            try:
                if os.path.islink(full) and not os.path.exists(full):
                    skipped += 1
                    continue
                tf.add(full, arcname=rel, recursive=False)
                count += 1
            except OSError:
                skipped += 1

size_mb = os.path.getsize(out) / (1024 * 1024)
print(f"Packed {count} files ({size_mb:.1f} MB, skipped {skipped} unreadable/broken links) -> {out}")
