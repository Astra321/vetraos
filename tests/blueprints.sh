#!/usr/bin/env bash
# Creates every starter project and builds it. Downloads their packages unless OFFLINE=1.
#   bash tests/blueprints.sh [react-tailwind nextjs-fullstack fastapi-python java-spring rust-cli]
set -uo pipefail
cd "$(dirname "$0")/.."
out="$(mktemp -d)"
trap 'rm -rf "$out"' EXIT
export VETRA_BLUEPRINT_OUT="$out"
command -v cygpath >/dev/null && VETRA_BLUEPRINT_OUT="$(cygpath -m "$out")"
cargo test --locked -q -p vibe-core --lib -- --ignored write_all_for_build_test >/dev/null || exit 1

[ $# -gt 0 ] || set -- react-tailwind nextjs-fullstack fastapi-python java-spring rust-cli
offline="${OFFLINE:+--offline}"

build() {
  cd "$out/$1" || return 1
  case "$1" in
    react-tailwind|nextjs-fullstack)
      npm install --no-audit --no-fund $offline && NEXT_TELEMETRY_DISABLED=1 npm run build ;;
    fastapi-python)
      py=python3
      if [ -z "$offline" ]; then
        python3 -m venv .venv && .venv/bin/pip install -q -r requirements.txt || return 1
        py=.venv/bin/python
      fi
      "$py" -c 'import main; assert main.hello("Ada").message == "Hello, Ada"; assert "/hello/{name}" in main.app.openapi()["paths"]' ;;
    java-spring) mvn -q -B $offline ${MVN_ARGS:-} package && [ -s target/app.jar ] ;;
    rust-cli) CARGO_TARGET_DIR="$out/$1/target" cargo run -q $offline -- Ada | grep -qx 'Hello, Ada!' ;;
    *) echo "unknown blueprint"; return 1 ;;
  esac
}

for id in "$@"; do (build "$id" >"$out/$id.log" 2>&1; echo $? >"$out/$id.rc") & done
wait
bad=0
for id in "$@"; do
  if [ "$(cat "$out/$id.rc")" = 0 ]; then echo "ok   $id"; else echo "FAIL $id"; tail -25 "$out/$id.log"; bad=1; fi
done
exit $bad
