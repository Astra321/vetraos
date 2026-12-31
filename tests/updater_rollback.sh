#!/usr/bin/env bash
# Loads only the functions of vetra-update and runs them against a temporary folder
set -u
FAILS=0; fail() { FAILS=1; echo "FAIL $*"; }
T=$(mktemp -d); export HOME=$T/home; mkdir -p "$HOME"
src=${1:-os/mkosi.extra/usr/local/bin/vetra-update}
sed -n '/^warn() {/,/^check_updates_json() {/p' "$src" | sed '$d' > "$T/fn.sh"
sudo() { "$@"; }; systemctl() { :; }; pgrep() { return 1; }
VIBE_HOME=$HOME/.vibeos; mkdir -p "$VIBE_HOME"; PREVIOUS_DIR=$T/prev; UNFINISHED=$T/unfinished; WARNINGS=0; USER=x
. "$T/fn.sh"
mkdir -p "$T/new/sub dir" "$T/sys"
echo old > "$T/sys/a"; echo same > "$T/sys/same"
echo new > "$T/new/a"; echo same > "$T/new/same"; echo b > "$T/new/sub dir/b"
echo aaaaaaa > "$VIBE_HOME/previous-commit"; echo bbbbbbb > "$VIBE_HOME/installed-commit"
install_tree "$T/new" "$T/sys" 0644 || fail install
[ "$(cat "$T/sys/a")" = new ] && [ "$(cat "$T/sys/sub dir/b")" = b ] || fail content
[ "$(cat "$PREVIOUS_DIR$T/sys/a")" = old ] || fail backup
[ ! -e "$PREVIOUS_DIR$T/sys/same" ] || fail unchanged-file-backed-up
grep -qx "$T/sys/sub dir/b" "$PREVIOUS_DIR/added-files" || fail added
[ -z "$(find "$T/sys" -name '*.new')" ] || fail leftovers
# A file that comes twice in one update: the first copy is the one from before the update
echo newer > "$T/new/a"; echo c > "$T/new/sub dir/b"
install_tree "$T/new" "$T/sys" 0644 || fail second-install
[ "$(cat "$T/sys/a")" = newer ] && [ "$(cat "$PREVIOUS_DIR$T/sys/a")" = old ] || fail "the backup was overwritten"
[ ! -e "$PREVIOUS_DIR$T/sys/sub dir/b" ] || fail "a new file counts as an old one"
rollback >/dev/null || fail rollback
[ "$(cat "$T/sys/a")" = old ] || fail restore
[ "$(cat "$VIBE_HOME/installed-commit")" = aaaaaaa ] || fail commit
[ ! -d "$PREVIOUS_DIR" ] || fail cleanup
rollback >/dev/null && fail second-rollback

# A power cut half-way, then the update runs again: the way back still leads to the old version
echo old > "$T/sys/a"; echo old > "$T/sys/c"; echo v2 > "$T/new/a"; echo v2 > "$T/new/c"
begin_install >/dev/null && install_file 0644 "$T/new/a" "$T/sys/a" || fail begin
begin_install >/dev/null && install_tree "$T/new" "$T/sys" 0644 || fail again
[ "$(cat "$T/sys/a" "$T/sys/c" | tr '\n' ' ')" = "v2 v2 " ] || fail "the second run is not complete"
rollback >/dev/null || fail rollback-after-interruption
[ "$(cat "$T/sys/a" "$T/sys/c" | tr '\n' ' ')" = "old old " ] || fail "a mix of two versions came back: $(cat "$T/sys/a" "$T/sys/c")"
[ ! -e "$UNFINISHED" ] || fail "still counts as unfinished"
# After a complete update the next one starts with a new way back
begin_install >/dev/null; install_file 0644 "$T/new/a" "$T/sys/a"; rm "$UNFINISHED"
echo v3 > "$T/new/a"; begin_install >/dev/null; install_file 0644 "$T/new/a" "$T/sys/a"; rollback >/dev/null
[ "$(cat "$T/sys/a")" = v2 ] || fail "went back too far"
rm -f "$PREVIOUS_DIR" "$UNFINISHED" 2>/dev/null

# The version that counts is the one of the running system, which going back changes
. <(sed -n '/^current_commit() {/,/^}/p' "$src"); COMMIT_FILE=$T/etc-commit
echo 1111111222 > "$COMMIT_FILE"; echo 9999999 > "$VIBE_HOME/installed-commit"
[ "$(current_commit)" = 1111111 ] || fail "installed commit: $(current_commit)"
rm "$COMMIT_FILE"; [ "$(current_commit)" = 9999999 ] || fail "commit of an old installation"

# Too little space stops the update before the first change
. <(sed -n '/^save_system_state() {/,/^}/p' "$src"); save_state_if_possible() { :; }
df() { printf 'h\nx 1 1 %s 1 /\n' "$FREE"; }
STATE_SAVED=0; FREE=1000000; save_system_state >/dev/null && fail "updates a full disk"
STATE_SAVED=0; FREE=3000000; save_system_state >/dev/null || fail "refuses with enough space"
unset -f df

# ---- Signatures: made with real keys, checked with the updater's own function ----
SIGNERS=$T/signers; sha=1111111111111111111111111111111111111111
ssh-keygen -q -t ed25519 -N "" -C test -f "$T/key"; ssh-keygen -q -t ed25519 -N "" -C other -f "$T/other"
echo "vetraos $(cut -d' ' -f1,2 "$T/key.pub")" > "$SIGNERS"
mkdir "$T/rel"; echo "programs" > "$T/rel/vetraos-bins-amd64.tar.gz"
sign() { rm -f "$T/rel/SHA256SUMS.sig"; ssh-keygen -q -Y sign -f "$1" -n vetraos-update "$T/rel/SHA256SUMS" 2>/dev/null; }
(cd "$T/rel" && { sha256sum vetraos-bins-amd64.tar.gz; echo "# commit $sha"; } > SHA256SUMS); sign "$T/key"
signature_ok "$T/rel" "$sha" || fail good-signature
signature_ok "$T/rel" 2222222222222222222222222222222222222222 && fail signature-for-another-commit
sign "$T/other"; signature_ok "$T/rel" "$sha" && fail foreign-key
sign "$T/key"; echo " " >> "$T/rel/SHA256SUMS"; signature_ok "$T/rel" "$sha" && fail changed-after-signing
rm "$T/rel/SHA256SUMS.sig"; signature_ok "$T/rel" "$sha" && fail missing-signature

# The same through prepare_binaries: nothing unsigned gets in on "stable", and nothing is built instead
. <(sed -n '/^prepare_binaries() {/,/^}/p' "$src"); WORK_DIR=$T/work; mkdir -p "$WORK_DIR"
OS_BINS=(koda-bar); BUILT=0; cargo() { BUILT=1; return 1; }; rustup() { return 1; }
find_release_for() { echo "tar sums $SIG"; }
curl() { case "$4" in tar) cp "$T/rel/vetraos-bins-amd64.tar.gz" "$6" ;; sums) cp "$T/rel/SHA256SUMS" "$6" ;; sig) cp "$T/rel/SHA256SUMS.sig" "$6" ;; *) return 1 ;; esac; }
mkdir "$T/pack"; printf '\177ELFx' > "$T/pack/koda-bar"; tar -czf "$T/rel/vetraos-bins-amd64.tar.gz" -C "$T/pack" .
(cd "$T/rel" && { sha256sum vetraos-bins-amd64.tar.gz; echo "# commit $sha"; } > SHA256SUMS); sign "$T/key"
SIG=sig; prepare_binaries "$sha" >/dev/null || fail signed-release-refused
rm -rf "$WORK_DIR"/*; SIG=""; prepare_binaries "$sha" >/dev/null && fail unsigned-release-accepted
rm -rf "$WORK_DIR"/*; sign "$T/other"; SIG=sig; prepare_binaries "$sha" >/dev/null && fail foreign-release-accepted
[ "$BUILT" -eq 0 ] || fail unsigned-version-was-built
rm -rf "$WORK_DIR"/*; echo '{"channel":"edge"}' > "$VIBE_HOME/updater.json"; SIG=""
prepare_binaries "$sha" >/dev/null || fail edge-needs-no-signature
unset -f curl

# ---- Channels: answers of GitHub as files ----
is_lower_version 2.7.9 2.7.10 || fail version-order; is_lower_version 2.7.1 2.7.1 && fail same-version
A=$T/api/repos/x/y; mkdir -p "$A/releases" "$A/commits" "$A/compare"; REPO_SLUG=x/y
base="file://$T/api"; command -v cygpath >/dev/null && base="file:///$(cygpath -m "$T")/api"
. <(sed -n '/^update_target() {/,/^PY$/p' "$src" | sed "s#https://api.github.com#$base#"; echo '}')
c() { echo "{\"sha\":\"$1\",\"commit\":{\"message\":\"$2\",\"committer\":{\"date\":\"2026-12-01T00:00:00Z\"}}}"; }
echo '{"tag_name":"v2.8.0"}' > "$A/releases/latest"
c 8888888888 "Version 2.8.0" > "$A/commits/v2.8.0"; c 9999999999 "Work in progress" > "$A/commits/main"
current_version() { echo "2.7.1 Obsidian (aaaaaaa)"; }; current_commit() { echo aaaaaaa; }
t() { update_target | python3 -c 'import json,sys; t=json.load(sys.stdin); print(t.get("sha"), t.get("ref"), t.get("state"), t.get("count"))'; }
echo "{\"status\":\"ahead\",\"ahead_by\":3,\"commits\":[$(c 7777777777 One),$(c 8888888888 Two)]}" > "$A/compare/aaaaaaa...8888888888"
echo '{"status":"behind","commits":[]}' > "$A/compare/bbbbbbb...8888888888"
echo '{"status":"ahead","ahead_by":1,"commits":[]}' > "$A/compare/aaaaaaa...9999999999"
[ "$(t)" = "9999999999 main new 1" ] || fail "edge: $(t)"
rm "$VIBE_HOME/updater.json"
[ "$(t)" = "8888888888 refs/tags/v2.8.0 new 3" ] || fail "stable: $(t)"
current_commit() { echo bbbbbbb; }; [ "$(t)" = "8888888888 refs/tags/v2.8.0 older 1" ] || fail "older: $(t)"
current_commit() { echo base-iso; }; [ "$(t)" = "8888888888 refs/tags/v2.8.0 new 1" ] || fail "new image: $(t)"
current_version() { echo "2.8.0 Obsidian"; }; [ "$(t)" = "8888888888 refs/tags/v2.8.0 current 1" ] || fail "fresh image: $(t)"
rm "$A/releases/latest"; update_target | grep -q '"error"' || fail no-error-without-network

rm -rf "$T"; echo update-tests-done
exit "$FAILS"
