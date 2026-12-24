# Web app

`dopplerprint serve --open` starts a small local server (`crates/dp-serve`) and opens the site. The files in
`crates/dp-serve/src/web` are embedded in the program: plain HTML, CSS and JavaScript modules, with no build step.

## What it does

| Part | What it is for |
|---|---|
| Locate a recording | Choose a file, time and place. The sound is drawn and playable before it is uploaded |
| Result | The location, confidence, other possible areas, aircraft heard, and the chance check |
| Map | Likelihood heatmap (flat or 3D), 90% region, flights, and the flyover replayed with its sound waves at real speed |
| Spectrogram | Click to play from there. Shows the pitch curve that was fitted |
| See and fix the curves | How each pitch curve was found, step by step. Curves can be left out, moved, redrawn, or found again with other settings, and then searched again |
| Try a spot | Drag a pin to see the pitch a microphone there would have heard |
| Measure | Distance from the answer to a known spot |
| Examples | Three bundled results that work with no data and no internet |

Only status `found` is drawn as an answer. For `inconclusive`, "What it considered" says how far the search got. When
there was a best candidate, opening it also shows that spot and the areas that came closest.

## What the site reads from result.json

Agreed between the engine and the site. Results saved before `rejected`, `reasons` and `checks` existed use the
older field in the last column.

| Field | Meaning | Without it |
|---|---|---|
| `status` | `found`, `needs_input` or `inconclusive` | |
| `location` | The answer. Null unless `found` | |
| `rejected` | `{lat, lon, score}` of the turned-down best candidate | `location` of an `inconclusive` result |
| `reasons` | `[{code, message}]`, why there is no answer | `message` |
| `checks` | `[{name: "chance", passed, value, threshold, message}]` | `decoy.scores` against the best score |
| `flights` | `{provider, source: "area" or "day", dates, downloaded}`, where the flights came from; `downloaded` is in bytes | Unknown |

`alternatives` are other spots, never the best one.

`passes_from` says who chose the curves: `engine`, `tuned` (settings were changed) or `edited` (picked or drawn by hand).

## Correcting curves

`rerun` accepts two extra form fields. `settings` is the whole settings object from `trace`. `passes` is a list of
`{found: id}`, an id from `trace` under the same settings, and `{points: [[s, Hz]], snap}`; with it, only those curves
are searched, at most 8. Points may follow any overtone. With `snap` the curve moves onto the strongest line nearby.

Each job carries `attempt`, how many searches its recording has had. Trying again until something fits weakens the
chance check, so the site shows the count beside the result and in the editor.

`samples/*-trace.json` are saved `trace` answers, shrunk by `tools/web_trace_samples.py`.

## HTTP endpoints

| Endpoint | Returns | Used by |
|---|---|---|
| `GET /api/info` | Version and upload limit | Header, form |
| `GET /api/jobs` | The newest 20 recordings | My recordings |
| `POST /api/jobs` | A new job. Body is the audio; `X-Filename` and `X-Locate` carry the form | Locate |
| `GET /api/jobs/{id}` | State, progress and outcome | Progress and result |
| `POST /api/jobs/{id}/rerun` | A new job on the same audio | Change details and run again |
| `POST /api/jobs/{id}/trace` | Every step from sound to curves, under `{settings}` (null for the usual ones) | See and fix the curves |
| `POST /api/jobs/{id}/fit` | The curve that `{settings, points: [[s, Hz]], snap}` gives | Moving or drawing a curve |
| `DELETE /api/jobs/{id}` | Removes the recording and results; 409 while it is being analysed | Delete |
| `GET /api/jobs/{id}/audio` | The uploaded file | Player |
| `GET /api/jobs/{id}/files/{json,geojson,gpkg,html,spectrogram}` | Result files | Result, map, downloads |

Errors are `{"error": "<sentence>"}` with a 4xx or 5xx status.

## What leaves the computer

The recording doesn't. The browser loads map backgrounds from OpenFreeMap, USGS (aerial photos) and AWS (terrain), so
those services can see which area is on screen. The engine fetches flight logs, place names, terrain and weather. If the
map backgrounds can't be reached, the site falls back to a bundled chart of the example area. The allowed hosts are in
`APP_CSP` in `crates/dp-serve/src/assets.rs`.

## Changing it

A new file must be added to the list in `assets.rs`; a test fails if one is missing. To try the site offline with real
engine runs, and to test it in a browser (needs Playwright):

```bash
cargo run --release -p dp-cli --example web_samples -- /tmp/samples /tmp/dp-cache
cargo run --release -p dp-cli -- serve --port 8077 --cache /tmp/dp-cache --jobs /tmp/dp-jobs --allow-download false
node tools/web_e2e.js http://localhost:8077/ /tmp/samples/one-pass/recording.wav
```

If the result format changes, rebuild the bundled examples with `python tools/web_samples.py /tmp/samples` (needs
ffmpeg). They use a real logged flight (adsb.lol, ODbL) and simulated engine sound.

## Bundled third-party files

MapLibre GL JS (BSD-3-Clause) and Barlow (OFL) are in `web/vendor` with their licences. `samples/basemap.json` is from
Overture Maps, © OpenStreetMap contributors (ODbL). `samples/states.json` is from us-atlas (US Census, public domain).
