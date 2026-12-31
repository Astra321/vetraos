#!/usr/bin/env bash
# Opens every desktop program on an invisible screen and takes a picture of it.
# A program that stops, or draws nothing, fails. Needs labwc, grim, python3 and a font.
# Usage: tests/gui/smoke.sh <folder with the programs> [folder for the pictures]
set -uo pipefail

if [ "${1:-}" != "--inside" ]; then
  BIN="$(readlink -f "${1:?folder with the programs}")"
  mkdir -p "${2:-gui-pictures}"
  OUT="$(readlink -f "${2:-gui-pictures}")"
  for p in labwc grim python3; do command -v "$p" >/dev/null || { echo "$p is missing"; exit 2; }; done
  T="$(mktemp -d)"
  mkdir -m 0700 "$T/run" "$T/home" "$T/config"
  rm -f "$OUT/result.txt"
  # A home folder of its own: the programs write settings, and must not touch real ones.
  # setsid: everything that was started ends with the test.
  HOME="$T/home" XDG_RUNTIME_DIR="$T/run" XDG_CONFIG_HOME="$T/home/.config" \
    WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 ICED_BACKEND=tiny-skia \
    XDG_SESSION_TYPE=wayland LANG=C.UTF-8 WAYLAND_DISPLAY="" DISPLAY="" \
    setsid timeout -k 5 "${GUI_TIME_LIMIT:-300}" labwc -C "$T/config" -s "bash '$(readlink -f "$0")' --inside '$BIN' '$OUT'" >"$OUT/labwc.log" 2>&1 &
  LAB=$!
  while kill -0 "$LAB" 2>/dev/null && [ ! -f "$OUT/result.txt" ]; do sleep 0.3; done
  kill -- "-$LAB" 2>/dev/null
  wait "$LAB" 2>/dev/null
  rm -rf "$T"
  [ -f "$OUT/result.txt" ] || { echo "FAIL: the window manager stopped"; tail -20 "$OUT/labwc.log"; exit 1; }
  cat "$OUT/result.txt"
  ! grep -q '^FAIL' "$OUT/result.txt"
  exit
fi

BIN=$2 OUT=$3
R="$OUT/result.part"
: >"$R"

# How much of the picture differs from the empty screen, in tenths of a percent
changed() {
  python3 - "$1" "$2" <<'PY'
import sys
def pixels(path):
    data = open(path, "rb").read()
    head, pos = [], 0
    while len(head) < 4:
        end = min(i for i in (data.find(b" ", pos), data.find(b"\n", pos)) if i >= 0)
        head.append(data[pos:end]); pos = end + 1
    return head[1:3], data[pos:]
(a_size, a), (b_size, b) = pixels(sys.argv[1]), pixels(sys.argv[2])
if a_size != b_size:
    print(1000)
else:
    total = len(a) // 3
    print(sum(a[i:i + 3] != b[i:i + 3] for i in range(0, total * 3, 3)) * 1000 // total)
PY
}

grim -t ppm "$OUT/empty.ppm" || { echo "FAIL: no picture of the empty screen" >"$OUT/result.txt"; exit 1; }

try() {
  local name="$1" least="$2" pid part=0
  shift 2
  "$BIN/$1" "${@:2}" >"$OUT/$name.log" 2>&1 </dev/null &
  pid=$!
  # Slow machines draw late: look again for a while before calling it empty
  for _ in $(seq "${GUI_TRIES:-20}"); do
    sleep 0.7
    kill -0 "$pid" 2>/dev/null || break
    grim -t ppm "$OUT/$name.ppm" 2>/dev/null || continue
    part="$(changed "$OUT/empty.ppm" "$OUT/$name.ppm")"
    [ "$part" -ge "$least" ] && break
  done
  sleep 1
  if ! kill -0 "$pid" 2>/dev/null; then
    wait "$pid"
    echo "FAIL $name stopped (code $?): $(tail -n 3 "$OUT/$name.log" | tr '\n' ' ')" >>"$R"
  elif [ "$part" -lt "$least" ]; then
    echo "FAIL $name drew almost nothing ($part of 1000)" >>"$R"
  else
    grim "$OUT/$name.png" 2>/dev/null
    echo "ok   $name ($part of 1000)" >>"$R"
  fi
  rm -f "$OUT/$name.ppm"
  kill "$pid" 2>/dev/null
  for _ in 1 2 3 4 5 6 7 8 9 10; do kill -0 "$pid" 2>/dev/null || break; sleep 0.2; done
  kill -9 "$pid" 2>/dev/null
  wait "$pid" 2>/dev/null
}

try dock 5 koda-bar
for mode in start winx settings settings:sound settings:input settings:region settings:network settings:power settings:shortcuts settings:system update hub ports ai clip qs notices; do
  try "panel-${mode/:/-}" 20 koda-panel "$mode"
done
try files 50 vetra-files
try studio 50 vetra-ai-studio
try voice 5 vetra-jarvis-hud
try installer 50 vetra-install-gui
rm -f "$OUT/empty.ppm"
mv "$R" "$OUT/result.txt"
