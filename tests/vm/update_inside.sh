#!/usr/bin/env bash
# Runs a real `vetra-update --apply` and `--rollback` INSIDE a virtual machine with VetraOS.
# It replaces system programs, so it refuses to run on a real computer. GitHub is simulated.
# Usage, as the normal user: tests/vm/update_inside.sh <source folder> <folder with the 14 programs>
set -uo pipefail
systemd-detect-virt -q --vm || { echo "This test changes system programs and only runs in a virtual machine."; exit 2; }
SRC="$(readlink -f "$1")" BINS="$(readlink -f "$2")"
FAILS=0; fail() { FAILS=1; echo "FAIL $*"; }
T="$(mktemp -d)"
export XDG_RUNTIME_DIR="$T/run"; mkdir -m 0700 "$XDG_RUNTIME_DIR"
sudo -n true || { echo "sudo asks for a password here"; exit 2; }

# A repository with the new version, and the answers that GitHub would give about it
git init -q "$T/git"
# Programs that a local image build leaves in this folder are not part of the repository
cp -r "$SRC/os" "$SRC/Cargo.toml" "$T/git/"
(cd "$BINS" && printf '%s\n' *) | (cd "$T/git/os/mkosi.extra/usr/local/bin" && xargs rm -f)
sed -i 's/^version = ".*"$/version = "9.9.9"/' "$T/git/Cargo.toml"
echo '#!/bin/sh' > "$T/git/os/mkosi.extra/usr/local/bin/vetra-vm-test-new"
ssh-keygen -q -t ed25519 -N "" -C test -f "$T/key"
echo "vetraos $(cut -d' ' -f1,2 "$T/key.pub")" > "$T/signers"
cp "$T/signers" "$T/git/os/mkosi.extra/usr/share/vibeos/update-signers"
git -C "$T/git" add -A; git -C "$T/git" -c user.name=t -c user.email=t@localhost commit -qm "Version 9.9.9"; git -C "$T/git" tag v9.9.9
sha="$(git -C "$T/git" rev-parse HEAD)"
A="$T/api/repos/test/vetra"; mkdir -p "$A/releases" "$A/commits" "$T/rel"
tar -czf "$T/rel/bins.tar.gz" -C "$BINS" . ; cp "$T/rel/bins.tar.gz" "$T/rel/vetraos-bins-amd64.tar.gz"
(cd "$T/rel" && { sha256sum vetraos-bins-amd64.tar.gz; echo "# commit $sha"; } > SHA256SUMS && ssh-keygen -q -Y sign -f "$T/key" -n vetraos-update SHA256SUMS 2>/dev/null)
echo '{"tag_name":"v9.9.9"}' > "$A/releases/latest"
echo "{\"sha\":\"$sha\",\"commit\":{\"message\":\"Version 9.9.9\",\"committer\":{\"date\":\"2026-12-01T00:00:00Z\"}}}" > "$A/commits/v9.9.9"
u="file://$T/rel"
echo "[{\"body\":\"$sha\",\"assets\":[{\"name\":\"vetraos-bins-amd64.tar.gz\",\"browser_download_url\":\"$u/vetraos-bins-amd64.tar.gz\"},{\"name\":\"SHA256SUMS\",\"browser_download_url\":\"$u/SHA256SUMS\"},{\"name\":\"SHA256SUMS.sig\",\"browser_download_url\":\"$u/SHA256SUMS.sig\"}]}]" > "$T/list.json"
# Only the addresses are changed; everything else is the updater as it is delivered
sed -e "s#^OTA_REPO=.*#OTA_REPO=$T/ota#; s#^REPO_SLUG=.*#REPO_SLUG=test/vetra#; s#^REPO_URL=.*#REPO_URL=file://$T/git#" \
    -e "s#\"https://api.github.com/repos/\${REPO_SLUG}/releases?per_page=20\"#file://$T/list.json#; s#https://api.github.com#file://$T/api#" \
    "$SRC/os/mkosi.extra/usr/local/bin/vetra-update" > "$T/vetra-update"
grep -q 'https://api.github.com' "$T/vetra-update" && { echo "The updater asks GitHub in a new way; adapt this test."; exit 2; }
sudo install -D -m 0644 "$T/signers" /usr/share/vibeos/update-signers

state() { (cd / && sudo find usr/local/bin usr/share/vibeos/jarvis $([ -d /usr/share/kodaos ] && echo usr/share/kodaos) usr/share/applications etc/systemd/system etc/systemd/user etc/NetworkManager/conf.d usr/share/vibeos/update-signers -type f -print0 | sort -z | sudo xargs -0 sha256sum); }
state > "$T/before"; version() { cat /etc/vetraos-version 2>/dev/null; }; version > "$T/version"
snaps="$(vetra-snapshot list 2>/dev/null)"
# The connection breaks while the programs are being downloaded
mv "$T/rel/vetraos-bins-amd64.tar.gz" "$T/rel/away"
bash "$T/vetra-update" --apply --no-snapshot --no-apt --no-flatpak && fail "a broken download counts as success"
state > "$T/after"; cmp -s "$T/before" "$T/after" && [ "$(version)" = "$(cat "$T/version")" ] || fail "a broken download changed the system"
[ "$(vetra-snapshot list 2>/dev/null)" = "$snaps" ] || fail "a broken download used up a saved state"
mv "$T/rel/away" "$T/rel/vetraos-bins-amd64.tar.gz"

bash "$T/vetra-update" --apply --no-snapshot --no-apt --no-flatpak || fail "update: $(tail -n 12 "$XDG_RUNTIME_DIR/vetra-update.log")"
for b in "$BINS"/*; do cmp -s "$b" "/usr/local/bin/$(basename "$b")" || fail "$(basename "$b") was not installed"; done
[ -x /usr/local/bin/vetra-vm-test-new ] || fail "a new script was not installed"
cmp -s "$SRC/os/mkosi.extra/usr/share/kodaos/icons/koda.png" /usr/share/kodaos/icons/koda.png || fail "the icons were not installed"
grep -q '^9.9.9 ' /etc/vetraos-version || fail "version: $(cat /etc/vetraos-version)"
grep -q "Signed by" "$XDG_RUNTIME_DIR/vetra-update.log" || fail "the signature was not checked"
[ -z "$(sudo find /usr/local/bin /etc/systemd -name '*.new')" ] || fail "half-installed files are left"
if command -v vetra-snapshot >/dev/null && vetra-snapshot supported; then
  vetra-snapshot list | grep -q "before an update" && ! grep -q "could not be saved" "$XDG_RUNTIME_DIR/vetra-update.log" || fail "no system snapshot was made"
fi
grep -F "[warn]" "$XDG_RUNTIME_DIR/vetra-update.log" | sort -u

bash "$T/vetra-update" --rollback || fail rollback
state > "$T/after"; diff "$T/before" "$T/after" > "$T/diff" || fail "after going back, files differ: $(head -n 10 "$T/diff")"
[ ! -e /usr/local/bin/vetra-vm-test-new ] || fail "a file of the new version is left"
[ "$FAILS" -eq 0 ] && rm -rf "$T" || echo "The files of this test stay in $T"
echo vm-update-test-done
exit "$FAILS"
