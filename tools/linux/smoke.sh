#!/bin/bash
# Unpacks the download, starts it through its script, opens a recording and searches for it among real flights.
# usage: tools/linux/smoke.sh <DopplerPin-Linux.tar.gz> <one-pass.mp3> <screenshot folder>
set -euo pipefail
[ $# -eq 3 ] || { sed -n '3s/^# *//p' "$0" >&2; exit 2; }
tgz=$1 audio=$2 shots=$3 here=$(cd "$(dirname "$0")" && pwd)
url=http://127.0.0.1:8737
folder="$(mktemp -d)/with space"; app="$folder/DopplerPin"; log="$folder/start.log"; pid=
mkdir -p "$folder" "$shots"
tar -xzf "$tgz" -C "$folder"
ldd "$app/DopplerPin"
fail() { echo "FAILED: $1"; cat "$log" 2>/dev/null || true; exit 1; }
trap '[ -z "$pid" ] || kill "$pid" 2>/dev/null || true' EXIT
wait_for() { local n=$1; shift; for _ in $(seq "$n"); do "$@" >/dev/null 2>&1 && return; sleep 1; done; return 1; }
up() { curl -sf -m 3 "$url/api/info"; }
down() { ! up; }
start() { # <answer> <true|false>
  "$app/start-dopplerpin.sh" <<<"$1" >"$log" 2>&1 & pid=$!
  wait_for 30 up || fail "the app did not start"
  grep -q "Downloads allowed: $2" "$log" || fail "the answer $1 was not honoured"
}
stop() { kill "$pid"; wait "$pid" 2>/dev/null || true; pid=; wait_for 10 down || fail "the server did not stop"; }
job() { # <form>: sends the recording and leaves the finished job in $job
  local form; form=$(jq -rn --arg f "$1" '$f|@uri')
  job=$(curl -sf "$url/api/jobs" -H "Content-Type: application/octet-stream" -H "X-Filename: one-pass.mp3" -H "X-Locate: $form" --data-binary "@$audio")
  local n; n=$(jq -r .id <<<"$job")
  for _ in $(seq 1200); do
    job=$(curl -sf "$url/api/jobs/$n")
    case $(jq -r .state <<<"$job") in queued | running) sleep 1 ;; *) return ;; esac
  done
  fail "the job did not end"
}

# Started with nowhere to answer, as from a file manager, it says what to do and leaves no server behind.
if "$app/start-dopplerpin.sh" </dev/null >"$log" 2>&1; then fail "it started with nobody to answer"; fi
grep -q "Open a terminal" "$log" || fail "it did not say what to do"
down || fail "a server was started without an answer"

start n false
job '{}'
jq '{state, outcome}' <<<"$job"
[ "$(jq -r .state <<<"$job")" = done ] || fail "the recording was not analysed"
n=$(jq -r .id <<<"$job")
curves=$(curl -sf "$url/api/jobs/$n/trace" -H "Content-Type: application/json" -d '{"settings":null}' | jq '.passes | length')
[ "$curves" -gt 0 ] || fail "no curve was found in the example"
[ -d "$app/data/jobs" ] || fail "data is not kept beside the app"
node "$here/../windows/page.js" "$url/#job-$n" one-pass.mp3 "$shots/page.png" || fail "the page did not load"

# Starting it again must leave the running copy alone and end.
timeout 20 "$app/start-dopplerpin.sh" <<<n >"$folder/second.log" 2>&1 || fail "a second start did not end well"
grep -q "already running" "$folder/second.log" || fail "the second start was not recognised"
stop
echo "All start checks passed."

# A search near a place, with the flights downloaded, then again from the cache. The example's time and place are known.
start y true
for round in downloading "from the cache"; do
  began=$SECONDS
  job '{"start":"2026-09-08T13:23:20Z","tolerance_s":30,"near":"40.43,-83.18","radius_km":10}'
  echo "Search, $round: $(jq -r '"\(.state), \(.outcome.status). \(.outcome.message)"' <<<"$job") $((SECONDS - began)) s"
  [ "$(jq -r .outcome.status <<<"$job")" = found ] || { jq '.events[-15:]' <<<"$job"; fail "the search did not find the example"; }
done
stop
echo "The search checks passed."
