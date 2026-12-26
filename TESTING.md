# Testing DopplerPin on Linux

For a person or an agent with a fresh x86_64 Linux machine (tested on Ubuntu 24.04). No GUI and no manual steps.

## Setup

```bash
sudo apt-get update && sudo apt-get install -y build-essential git curl unzip python3 python3-venv
curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal && . "$HOME/.cargo/env"   # Rust 1.90 or newer
# the branch is needed until this is merged into main
git clone -b claude/project-thread-uixp2g https://github.com/parthsharma365628/dopplerprint-studio && cd dopplerprint-studio
```

Node 20 or newer is needed for the web checks. Disk: about 3 GB for the build, 2 GB more for the phone tests.

## 1. Smoke test (offline, a few minutes after the build)

```bash
scripts/smoke-linux.sh
```

It builds the release binary, starts the server with `--offline` on a free port with a temporary data folder, and checks the home page, `/api/info`,
a search that must find the spot, one an hour wrong that must say "can't tell", two claim checks, "Find a plane", the video bug and shutdown.
It prints PASS, FAIL or SKIP for each, writes `smoke-results.json` and `smoke.log`, and exits non-zero if anything failed.

Expected: **10 passed, 0 failed, 2 skipped**. The two skips are map tiles (drawn by the browser) and the open bug BUG-20261226-55,
which the check still runs and reports. Once it is fixed, delete its line from `KNOWN_BUGS` in `scripts/smoke.py`.

`PORT` sets the port, `SMOKE_OUT` where the two files go, and `DOPPLERPIN_BIN` a binary to test without building.
The inputs and expected answers are in `tests/fixtures/cases.json`. All the sound there is synthetic.

To run the server yourself: `target/release/dopplerprint serve --offline --port 8737 --cache /tmp/dp-cache --jobs /tmp/dp-jobs`.
`--offline` uses only what the cache holds. `GET /api/info` is the health check.

## 2. Rust tests

```bash
cargo test --release --workspace --locked --no-fail-fast
cargo clippy --workspace --all-targets --locked -- -D warnings   # needs: rustup component add clippy
```

## 3. Web checks (the site alone, engine faked)

```bash
npm install --no-save playwright@1.63.0 && npx playwright install --with-deps chromium
node tools/web_checks.js
```

Some checks have time limits, so run this with nothing else busy. A check that fails can be run alone: `node tools/web_checks.js "part of its name"`.
The whole run has not been confirmed to pass on a quiet machine.

## 4. The 40 phone recordings

Real recordings from [Zenodo 24075029](https://zenodo.org/records/24075029) (CC BY 4.0). Needs the internet: zenodo.org (133 MB),
github.com (flight data) and *.amazonaws.com (ground heights).

```bash
python3 -m venv .venv && . .venv/bin/activate && pip install numpy pyarrow
scripts/phone-tests.sh
```

Each clip is searched twice: with its true start time, and with one 100 to 200 minutes wrong, where every answer is a mistake. Inputs, as for the
published figures: start time good to 10 s, 4 km search radius (centre up to 2 km from the true spot), real ground heights, **still air** (no wind data).
The wrong offsets and search centres come from a fixed seed, so every run uses the same ones. Finished searches are reused on a rerun.

Run time is about 1 to 2 hours, mostly downloads. That is an estimate; it has not been timed end to end.

Expected, from [the line-ends note](docs/research/line_ends_2026-12-26.md) and the beta release (not re-measured when this file was written):

| Start time | Clips | Within 1 km | Over 1 km off | Can't tell |
|---|---|---|---|---|
| Right | 40 | 29 | 4 | 7 |
| Wrong | 40 | | 2 | 38 |

Other numbers in `docs/research` were measured with other inputs (sea level, or real wind), so don't compare them with these.
Many clips were also used to tune the engine, so this checks that nothing changed, not how well it does on new recordings.

### Where the true answers are

In the Zenodo record itself, `final_results_40_cases.csv`: `audio_file`, `audio_start_utc` (time of the first sample), `observer_lat`, `observer_lon`.
The record's `README.txt` explains them, and each clip's folder holds its flight track.

### Other recordings

A clip is usable if it is a propeller aircraft or helicopter passing by, in the contiguous US, on a day adsb.lol has flight data for,
with the UTC time of its first sample and the recorder's place known independently of this program. Formats: WAV, MP3, FLAC, OGG, M4A.

To score a set the same way, put the files beside a CSV with the columns `case,audio_file,audio_start_utc,observer_lat,observer_lon`
(times like `2026-05-17T22:20:09Z`) and run, once for each UTC date in it:

```bash
python3 tools/bench_chance.py target/release/dopplerprint <cache> 2026-05-17 <out folder> --clips my.csv --setups tight --n 1000 --online
```

`<out folder>/results.jsonl` then has one line per search: an answer is `status` "found"; it is right if `err_km` is 1 or less and `arm` is "right",
otherwise wrong. Anything else is "can't tell". Keep recordings used to tune anything apart from new ones.

## Not covered here

Windows, macOS, NVIDIA cards, a real phone, the real-browser end-to-end test (`tools/web_e2e.js`, see its first lines), and the map.

## Reporting

Add failures to [BUGS.md](BUGS.md) with the check's name, the commit (`git rev-parse HEAD`) and the line from `smoke-results.json` or the log.
