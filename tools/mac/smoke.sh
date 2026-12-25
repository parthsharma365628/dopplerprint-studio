#!/bin/bash
# Starts the packaged app as a person would, answers its question, opens a recording and searches for it among real
# flights. usage: tools/mac/smoke.sh <Dopplerprint-Mac.zip> <one-pass.mp3> <screenshot folder>
set -euo pipefail
sw_vers -productVersion; uname -m
zip=$1 audio=$2 shots=$3 here=$(cd "$(dirname "$0")" && pwd)
url=http://127.0.0.1:8737 id=io.github.parthsharma365628.dopplerprint-studio
data="$HOME/Library/Application Support/Dopplerprint"
folder="$(mktemp -d "$HOME/dopplerprint.XXXX")/with space"; app="$folder/Dopplerprint.app"
mkdir -p "$folder" "$shots"
ditto -x -k "$zip" "$folder"
fail() { echo "FAILED: $1"; screencapture -x "$shots/failed.png" || true; pgrep -fl "Dopplerprint|dopplerprint" || true; cat "$data/server.log" 2>/dev/null || true; exit 1; }
wait_for() { local n=$1; shift; for _ in $(seq "$n"); do "$@" >/dev/null 2>&1 && return; sleep 1; done; return 1; }
up() { curl -sf -m 3 "$url/api/info"; }
down() { ! pgrep -x dopplerprint; }
gone() { ! pgrep -f "$app/Contents/MacOS/"; }
press() { osascript -e "tell application \"System Events\" to tell (first process whose bundle identifier is \"$id\") to click button \"$1\" of window 1"; }
start() { open "$app"; wait_for 30 press "$1" || fail "could not press $1"; wait_for 30 up || fail "the app did not start"; }
stop() { osascript -e "tell application \"$app\" to quit"; wait_for 20 down || fail "the server outlived the app"; wait_for 20 gone || fail "the app did not quit"; }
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

# Pressing Quit instead of answering leaves nothing behind.
open "$app"; wait_for 30 press Quit || fail "could not press Quit"
wait_for 20 gone || fail "Quit in the question did not quit"
down || fail "a server was started without an answer"

start "No Downloads"
sleep 20; screencapture -x "$shots/browser.png" || true  # the page in the person's own browser
pgrep -f "dopplerprint serve .*--allow-download false" >/dev/null || fail "No Downloads was not honoured"
job '{}'
jq '{state, outcome}' <<<"$job"
[ "$(jq -r .state <<<"$job")" = done ] || fail "the recording was not analysed"
n=$(jq -r .id <<<"$job")
curves=$(curl -sf "$url/api/jobs/$n/trace" -H "Content-Type: application/json" -d '{"settings":null}' | jq '.passes | length')
[ "$curves" -gt 0 ] || fail "no curve was found in the example"
[ -d "$data/jobs" ] || fail "data is not where the README says"
node "$here/../windows/page.js" "$url/#job-$n" one-pass.mp3 "$shots/page.png" || fail "the page did not load"

# Opening it again shows the running copy.
open "$app"; sleep 5
[ "$(pgrep -x dopplerprint | wc -l)" -eq 1 ] || fail "not exactly one copy is running"
stop

# After a forced quit the server stays, here on another port because 8737 is taken. The next start replaces it.
python3 -m http.server 8737 --bind 127.0.0.1 >/dev/null 2>&1 & other=$!
sleep 2; url=http://127.0.0.1:8738
start "Allow Downloads"
old=$(pgrep -x dopplerprint)
pkill -9 -f "$app/Contents/MacOS/" || fail "the app was not running"
wait_for 20 gone || fail "the app survived a forced quit"
up >/dev/null || fail "expected the server to be left running"
kill $other; url=http://127.0.0.1:8737
start "No Downloads"
[ "$(pgrep -x dopplerprint | wc -l)" -eq 1 ] || fail "the server left over is still running"
[ "$(pgrep -x dopplerprint)" != "$old" ] || fail "the server left over was kept"
# A server that isn't the app's own is left alone.
"$app/Contents/Resources/dopplerprint" serve --cache "$(mktemp -d)" --port 8790 >/dev/null 2>&1 & other=$!
sleep 2; osascript -e "tell application \"$app\" to quit"; wait_for 20 gone || fail "the app did not quit"
[ "$(pgrep -x dopplerprint)" = "$other" ] || fail "Quit must stop the app's server and no other"
kill $other; wait_for 10 down || fail "the test's own server is still running"
codesign --verify --strict --deep "$app" || fail "using the app broke its signature"
echo "All start checks passed."

# A search near a place, with the flights downloaded, then again from the cache. The example's time and place are known.
start "Allow Downloads"
pgrep -f "dopplerprint serve .*--allow-download true" >/dev/null || fail "Allow Downloads was not honoured"
for round in downloading "from the cache"; do
  began=$SECONDS
  job '{"start":"2026-09-08T13:23:20Z","tolerance_s":30,"near":"40.43,-83.18","radius_km":10}'
  echo "Search, $round: $(jq -r '"\(.state), \(.outcome.status). \(.outcome.message)"' <<<"$job") $((SECONDS - began)) s"
  [ "$(jq -r .outcome.status <<<"$job")" = found ] || { jq '.events[-15:]' <<<"$job"; fail "the search did not find the example"; }
done
stop
echo "The search checks passed."
