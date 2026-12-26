#!/usr/bin/env bash
# Builds the release binary and runs the offline smoke test. See TESTING.md.
#   scripts/smoke-linux.sh                  build, then test
#   DOPPLERPIN_BIN=./dopplerprint ...       test a binary you already have, without cargo
#   PORT=8737 ...                           port to serve on (default: any free one)
#   SMOKE_OUT=dir ...                       where smoke-results.json and smoke.log go (default: here)
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
bin="${DOPPLERPIN_BIN:-}"
if [ -z "$bin" ]; then
  cargo build --release --locked -p dp-cli --manifest-path "$root/Cargo.toml"
  bin="${CARGO_TARGET_DIR:-$root/target}/release/dopplerprint"
fi
exec python3 -I "$root/scripts/smoke.py" "$bin"
