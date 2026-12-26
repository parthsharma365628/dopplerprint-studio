#!/usr/bin/env bash
# The 40 phone recordings of zenodo.org/records/24075029 (CC BY 4.0), searched with the right and a wrong start time.
# Needs the internet, python3 with numpy and pyarrow, curl and unzip. See TESTING.md.
#   scripts/phone-tests.sh [work folder]      default ./phone-tests; finished searches are reused on a rerun
#   JOBS=1 ...                                searches at once (default 2)
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mkdir -p "${1:-phone-tests}" && cd "${1:-phone-tests}" && pwd)"
bin="${DOPPLERPIN_BIN:-$root/target/release/dopplerprint}"
[ -x "$bin" ] || cargo build --release --locked -p dp-cli --manifest-path "$root/Cargo.toml"
python3 -c "import numpy, pyarrow" || { echo "install numpy and pyarrow first (TESTING.md)" >&2; exit 2; }
url=https://zenodo.org/api/records/24075029/files
get() { # name md5
  [ -f "$work/$1" ] || { curl -fsSL --retry 4 -o "$work/$1.part" "$url/$1/content" && mv "$work/$1.part" "$work/$1"; }
  echo "$2  $work/$1" | md5sum -c --quiet
}
get final_results_40_cases.csv 33e249ce500f678d533150a65ec67118
get raw_flight_data.zip 3f41bfd6ebaaddb86bdc50ae306c4093
[ -d "$work/raw_flight_data" ] || unzip -q "$work/raw_flight_data.zip" -d "$work"
csv="$work/final_results_40_cases.csv"
dates=$(python3 -c 'import csv,sys; print(*sorted({r["audio_start_utc"][:10] for r in csv.DictReader(open(sys.argv[1]))}))' "$csv")
for d in $dates; do
  echo "== $d"
  python3 "$root/tools/bench_chance.py" "$bin" "$work/cache" "$d" "$work/runs/$d" --clips "$csv" --setups tight --n 40 --jobs "${JOBS:-2}" --online
done
python3 - "$work" <<'PY'
import json, sys
from pathlib import Path
rows = [json.loads(x) for f in Path(sys.argv[1], "runs").glob("*/results.jsonl") for x in f.read_text().splitlines()]
print("\n== All dates, start time known to 10 s\nstart time | clips | within 1 km | over 1 km off | can't tell")
for arm in ("right", "wrong"):
    q = [r for r in rows if r["arm"] == arm]
    found = [r for r in q if r["status"] == "found"]
    good = sum(arm == "right" and r["err_km"] <= 1 for r in found)
    print(f"{arm:10} | {len(q):5} | {good:11} | {len(found) - good:13} | {len(q) - len(found):10}")
PY
