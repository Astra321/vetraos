#!/usr/bin/env bash
# Runs the desktop helper scripts with stand-ins for the programs that change the screen or the power state.
set -u
FAILS=0; fail() { FAILS=1; echo "FAIL $*"; }
B="$(cd "$(dirname "$0")/.." && pwd)/os/mkosi.extra/usr/local/bin"
T=$(mktemp -d); export XDG_RUNTIME_DIR=$T/run HOME=$T/home LOG=$T/log
mkdir -p "$T/bin" "$XDG_RUNTIME_DIR" "$HOME"
# Git keeps these scripts without the right to run them; the image and the updater add it
SOURCE=$B; B=$T/scripts; mkdir "$B"; cp "$SOURCE"/vetra-{display-try,power,clip-watch} "$B"; chmod +x "$B"/*
stub() { printf '#!/usr/bin/env bash\n%s\n' "$2" >"$T/bin/$1"; chmod +x "$T/bin/$1"; }
stub wlr-randr 'echo "$*" >>"$LOG"; case "$*" in *9999*) exit 1 ;; esac'
stub labwc 'echo "labwc $*" >>"$LOG"'
stub systemctl 'echo "systemctl $*" >>"$LOG"'
stub wl-paste 'echo "${TYPES:-image/png}"'
# Not part of Git for Windows
command -v flock >/dev/null || stub flock 'exit 0'
command -v setsid >/dev/null || stub setsid '[ "$1" = -f ] && shift; exec "$@"'
export PATH="$T/bin:$PATH"
until_gone() { local i; for i in $(seq 1 80); do [ -e "$1" ] || return 0; sleep 0.1; done; return 1; }

# --- A display change goes back by itself
export VETRA_DISPLAY_WAIT=2
"$B/vetra-display-try" eDP-1 mode 1920x1080@60 1920x1080@144.003 || fail "a good mode was refused"
[ "$(cut -f2,3 "$XDG_RUNTIME_DIR/vetra-display.pending")" = "$(printf 'eDP-1\t1920x1080@60')" ] || fail "no question is waiting"
until_gone "$XDG_RUNTIME_DIR/vetra-display.pending" || fail "the question never ends"
[ "$(tail -n 1 "$LOG")" = "--output eDP-1 --mode 1920x1080@144.003Hz" ] || fail "the old mode did not return: $(tail -n 1 "$LOG")"

# --- "Keep" leaves it, "back" does not wait for the end of the time
export VETRA_DISPLAY_WAIT=6; : >"$LOG"
"$B/vetra-display-try" eDP-1 scale 1.5 1.0 || fail scale
echo keep >"$XDG_RUNTIME_DIR/vetra-display.answer"
until_gone "$XDG_RUNTIME_DIR/vetra-display.pending" || fail "keep was not heard"
[ "$(cat "$LOG")" = "--output eDP-1 --scale 1.5" ] || fail "kept, but changed again: $(cat "$LOG")"
"$B/vetra-display-try" eDP-1 scale 2.0 1.5 || fail scale2
echo back >"$XDG_RUNTIME_DIR/vetra-display.answer"; start=$(date +%s)
until_gone "$XDG_RUNTIME_DIR/vetra-display.pending" || fail "back was not heard"
[ $(($(date +%s) - start)) -lt 4 ] || fail "back took too long"
[ "$(tail -n 1 "$LOG")" = "--output eDP-1 --scale 1.5" ] || fail "back did not restore"

# --- A refused mode asks nothing, and an unknown old mode uses the preferred one
"$B/vetra-display-try" eDP-1 mode 9999x1@1 Auto 2>/dev/null && fail "a refused mode was reported as good"
[ ! -e "$XDG_RUNTIME_DIR/vetra-display.pending" ] || fail "question after a refusal"
[ "$(tail -n 1 "$LOG")" = "--output eDP-1 --preferred" ] || fail "no way back after a refusal"
"$B/vetra-display-try" eDP-1 off x y 2>/dev/null && fail "an unknown setting was accepted"

# --- Suspend only with a locked screen (koda-lock does not exist here, so nothing locks)
: >"$LOG"; stub pgrep 'exit 1'
"$B/vetra-power" suspend 2>/dev/null && fail "suspend without a lock"
[ ! -s "$LOG" ] || fail "the computer would sleep unlocked"
stub pgrep 'exit 0'
"$B/vetra-power" suspend 2>/dev/null || fail suspend
[ "$(cat "$LOG")" = "systemctl suspend" ] || fail "no suspend after the lock"
"$B/vetra-power" logout || fail logout
[ -e "$XDG_RUNTIME_DIR/vetra-logout" ] && grep -q "labwc --exit" "$LOG" || fail "log out leaves no note"

# --- Copied pictures
printf 'picture' | "$B/vetra-clip-watch" --store
[ "$(cat "$XDG_RUNTIME_DIR"/vetra-clip/*.png)" = picture ] || fail "the picture did not arrive"
rm -f "$XDG_RUNTIME_DIR"/vetra-clip/*
printf 'secret' | CLIPBOARD_STATE=sensitive "$B/vetra-clip-watch" --store
printf 'cells' | TYPES=text/plain "$B/vetra-clip-watch" --store
printf '' | "$B/vetra-clip-watch" --store
head -c 20000002 /dev/zero | "$B/vetra-clip-watch" --store 2>/dev/null
[ -z "$(ls -A "$XDG_RUNTIME_DIR/vetra-clip")" ] || fail "something was stored that should not be: $(ls "$XDG_RUNTIME_DIR/vetra-clip")"

# --- `sudo` does not look in /usr/local/bin, so our own programs need their whole path
bad="$(grep -nE '^[^#]*\bsudo +(-[A-Za-z]+ +)*(vetra|vibe|koda)-' "$SOURCE"/* -I || true)"
[ -z "$bad" ] || fail "called through sudo without a path: $bad"

rm -rf "$T"; echo desktop-helper-tests-done
exit "$FAILS"
