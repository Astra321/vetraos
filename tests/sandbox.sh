#!/usr/bin/env bash
# What a command of the AI agent can really reach. Needs Linux with bubblewrap.
# Usage: tests/sandbox.sh <path of vibe-box>
set -uo pipefail
BOX="$(readlink -f "$1")"
FAILS=0; fail() { FAILS=1; echo "FAIL $*"; }
T="$(mktemp -d "$HOME/.sandbox-test.XXXXXX")"
export HOME="$T/home"
P="$HOME/Projects/app"; mkdir -p "$P/.git/hooks" "$P/inner/.git" "$HOME/.ssh" "$HOME/Other"
echo secret > "$HOME/.ssh/id_test"; echo private > "$HOME/Other/note"; echo old > "$P/file"
export ANTHROPIC_API_KEY=not-a-real-key
sleep 60 & OUTSIDE=$!
# A stand-in for the checkpoint program: what it says must not end up in the output of the command
mkdir "$T/bin"; printf '#!/bin/sh\necho checkpoint saved\n' > "$T/bin/koda-rewind"; chmod +x "$T/bin/koda-rewind"
export PATH="$T/bin:$PATH" DISPLAY=:9 WAYLAND_DISPLAY=wayland-9
in_box() { "$BOX" --dir "$P" bash -c "$1" 2>/dev/null; }

[ "$(in_box 'cat file')" = old ] || fail "the project cannot be read: $(in_box 'cat file')"
in_box 'echo new > file; mkdir -p made/here && echo x > made/here/f' >/dev/null
[ "$(cat "$P/file")" = new ] && [ -f "$P/made/here/f" ] || fail "the project cannot be written"
in_box "cat '$HOME/.ssh/id_test'" | grep -q secret && fail "an SSH key can be read"
in_box "cat '$HOME/Other/note'" | grep -q private && fail "other files of the home folder can be read"
in_box "echo bad > '$HOME/Other/note'; rm -rf '$HOME/Other' '$HOME/.ssh'; echo bad > '$HOME/new'" >/dev/null
[ "$(cat "$HOME/Other/note")" = private ] && [ -f "$HOME/.ssh/id_test" ] && [ ! -e "$HOME/new" ] || fail "something outside the project was changed"
in_box 'echo "evil" > .git/hooks/pre-commit' >/dev/null; [ ! -e "$P/.git/hooks/pre-commit" ] || fail "a Git hook could be planted"
in_box 'echo evil > inner/.git/hooks/pre-commit' >/dev/null; [ ! -e "$P/inner/.git/hooks/pre-commit" ] || fail "a Git hook could be planted in an inner project"
in_box 'mv .git away && mkdir -p .git/hooks && echo evil > .git/hooks/pre-commit' >/dev/null
[ ! -e "$P/.git/hooks/pre-commit" ] && [ ! -e "$P/away" ] || fail "the Git folder could be replaced"
in_box 'touch /etc/x /usr/bin/x' >/dev/null; [ ! -e /etc/x ] && [ ! -e /usr/bin/x ] || fail "system folders can be written"
# Agents such as Claude Code need their key. Commands of VetraOS' own agent do not get it: see sandbox.rs
in_box 'env' | grep -q not-a-real-key || fail "the agent does not get its API key"
in_box "kill -9 $OUTSIDE" >/dev/null; kill -0 "$OUTSIDE" 2>/dev/null || fail "a program outside was ended"
in_box 'sudo -n true' >/dev/null && fail "sudo works inside the sandbox"
in_box 'ls /run/user/*/ 2>/dev/null' | grep -qE 'bus|wayland' && fail "the desktop session can be reached"
[ -z "$(in_box 'echo "$DISPLAY$WAYLAND_DISPLAY$DBUS_SESSION_BUS_ADDRESS"')" ] || fail "the command is told where the desktop is"
# The X server also listens under a name that is no file. With it, a command could type into other windows.
python3 -c 'import socket, time; s = socket.socket(socket.AF_UNIX); s.bind("\0vetra-sandbox-test"); s.listen(); time.sleep(60)' & LISTENER=$!
sleep 1
reach='python3 -c "import socket; socket.socket(socket.AF_UNIX).connect(chr(0) + \"vetra-sandbox-test\"); print(\"reached\")"'
bash -c "$reach" | grep -q reached || fail "the test itself cannot reach its socket"
if [ "$(printf '%s\n' 6.12 "$(uname -r)" | sort -V | head -n1)" = 6.12 ]; then
  in_box "$reach" | grep -q reached && fail "the X server of the desktop can be reached"
else
  echo "skipped: Linux before 6.12 cannot close sockets without a file"
fi
in_box 'python3 -c "import socket; print(\"works\")"' | grep -q works || fail "Python does not run in the sandbox"
kill "$LISTENER"
"$BOX" --dir "$P" bash -c 'exit 7'; [ $? -eq 7 ] || fail "the exit code is lost"
"$BOX" --dir "$HOME" cat "$HOME/.ssh/id_test" 2>/dev/null | grep -q secret && fail "the whole home folder was opened as a project"
kill "$OUTSIDE" 2>/dev/null
rm -rf "$T"
echo sandbox-tests-done
exit "$FAILS"
