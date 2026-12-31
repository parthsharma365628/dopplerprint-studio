# Using dopplerprint

The `dopplerprint` package on PyPI is the upstream project, a different program. Install this one from its source, which
needs [Rust](https://rustup.rs):

```bash
pip install "git+https://github.com/parthsharma365628/dopplerprint-studio"
dopplerprint locate recording.mp3 --start "2026-05-14 10:02 -07:00" --near "Livermore, CA"
```

`dopplerprint locate --help` lists every flag. The same pipeline is available from Python:

```python
import dopplerprint
r = dopplerprint.locate("recording.mp3", start="2026-05-14 10:02 -07:00", near="Livermore, CA", yes=True)
r["status"], r["location"]          # "found", {"lat": ..., "lon": ..., "osm_url": ...}
```

## What it needs

<a id="time"></a>**When** (`--start`): the local time the recording started, with its UTC offset.
`"2026-05-14 10:02 -07:00"`, `"2026-05-14 10:02 am PDT"`, `"2026-05-14T17:02:00Z"`, `"... UTC-7"` and bare UNIX
seconds or milliseconds all work. Zone names are the US ones (`EST`/`EDT` to `PST`/`PDT`). Add
`"±10m"` (or `+-10m`, or `--start-tolerance 10m`) when unsure. The default is ±2 min: it covers a time typed
to the minute plus ordinary phone clock error, and every extra minute lets more unrelated flights fit the
passes (the search tries every flight whose implied start lands in the window). The fitted start is reported,
so a wrong guess shows up as a large clock offset. A loose start also takes longer: for a 4-minute recording of a turning
plane, 42 s at ±1 min, 2.5 min at ±10 min and 4.6 min at ±1 h. The search says how long is left, and warns when it
expects to need more than 5 minutes. In the browser app it can be stopped.

<a id="clock"></a>**A wrong clock.** With `--near` and a start given to better than ±2 min, the search also looks 2 minutes to either side of it.

- One straight pass with a loose start fits many spots along the flight's path. When less than 40 % of the probability lies within 1 km of the best spot
  (`posterior.within_1km`), the result is "can't tell" with the reason `far_spots`. The 90 % region is still given, with the best spot as an
  unconfirmed guess. In the JSON the guess is `posterior.answer`, which is an answer only when `status` is `found`; `rejected` is the best single cell. With a right start time the region
  held the true spot 21 times in 23 (single recordings near a known place on one day), the guess was within 1 km 7 times in 23. Give the start to within seconds if you can.
- The result says how far the clock seems to be off and how well the sound knows that (`offset_s`, and `uncertain_s`, half the range of starts that
  fit about as well), and warns when it is more than 30 s (`far_off`).
- If only a start outside what you gave fits, that one is used, the chance check becomes as wide, and the result says that the clock was
  probably wrong (`clock_check.corrected`).
- If the best fit is only just outside what you gave, too near to tell from a slip, the answer stays within it and the result says how far off the
  better start is (`clock_check.better_s`).
- If other starts fit as well, the answer stays and the result says how far the spot is out if the clock was 30 s off. This is the usual
  case: one plane flying straight past fits any start, with the spot moved along its path. **A start said to be good to 10 s that
  isn't often gives a wrong place**: 18 of 40 phone clips with a clock 15 to 80 s off, 16 of them marked low confidence. When unsure, leave the 2 minutes.
- Two passes, or a plane that turns, can fix the start. Method and numbers: docs/research/clock_error_2026-12-26.md.

A phone video works like a voice memo (MP4, MOV, WebM or MKV; only its sound is read).

Without `--start`, the file's own timestamp is used: the date an iPhone writes into a video, MP4/M4A/MOV `creation_time`, or a date tag that has a
time and a UTC offset. The `creation_time` of a video counts only when an iPhone or Android phone made it: many cameras and editors write local time
there without saying so, which would put the search hours off. Devices stamp either the start or the end of a recording, so the window then spans
both. An AudioMoth's own comment is used too, and is taken as the start. A tag without a time zone, or the
origination time a field recorder writes in a WAV file, is not guessed at; dopplerprint asks for `--start` instead.

<a id="days"></a>**When the date isn't known** (`--days N`, up to 31): searches N days from the one in `--start`, each around the same time
of day, give or take `--start-tolerance`. `--start-tolerance 12h` around noon searches every hour of each day. Add `--estimate`
to see the number of searches, the download, the disk space and a rough time without starting anything.

```bash
dopplerprint locate walk.m4a --start "2026-09-01 14:00 -04:00" --start-tolerance 30m --days 7 --near "Marion, OH" --estimate
```

- More days mean more flights that fit by luck. The chance check repeats the whole search, all days together, at nine other
  times of day, so it stays as strict as for one day. A true match can fail it because of that.
- It needs those other times of day. From about 1 hour either side upwards there are too few left, and the search can only
  list possible matches. It never reports a location then.
- When a flight at another of the times searched fits nearly as well, the result is inconclusive.
- Days without published flight data are left out and listed. Every day uses the UTC offset of `--start`, so across a
  clock change allow at least an hour.
- Flights that fit about equally well are listed under `possible`, each with its own files in `possible-1/`, `possible-2/` and so
  on. They are never an answer. A search of one day lists them too when two or more flights are that close.
- Method, measurements and what hasn't been tested: docs/research/many_days_2026-12-25.md.

<a id="gpu"></a>**On an NVIDIA GPU** the standard engine scores there by itself. `--backend cuda` insists on it and `--backend cpu` avoids it. The
downloads and the preparation of each search don't get faster. **Searches over many days have not been tested on a GPU.** Steps to
test them: docs/research/many_days_2026-12-25.md#testing-on-a-gpu.

<a id="where"></a>**Where** (`--near`): a place name (`"Livermore, CA"`, looked up once on OpenStreetMap
Nominatim and cached), `lat,lon`, coordinates with letters (`37°41'24"N 121°46'W`), `lat,lon,radius_km`, or a box `west,south,east,north`. The default radius is
10 km (`--radius` to change, max 50): search time grows with the area (a 10 km radius is ~8,000 cells of
200 m before refinement), and an aircraft is rarely heard from further than that. Coverage is the contiguous
US for now (the embedded geoid and the EPSG:5070 lattice).

Without `--near`, the whole contiguous US is searched (needs `--start` or a file timestamp; 15–20 min on
CPU for an hour of audio, 4–9 min for a short clip): every logged flight that could explain each pass votes
for where the recorder stood, and the regions where two or more passes agree are scored before the usual
search refines the best one. It reports a place only when at least two separate passes agree, no distinct
spot comes close (margin 3), and the same searches against flights from about an hour earlier and later
score at least 3 lower. Otherwise it asks for `--near` and lists the candidate spots and flights, or reports
inconclusive. A recording with one pass, or two passes at the same moment, always needs `--near`. Results
on real recordings: docs/research/nationwide_app_2026-11-04.md.
Method: docs/research/global_search_2026-11-03.md. With
`<cache>/dem/5070/conus_1000m.u16` present (docs/GEO.md), votes use real ground heights instead of 0–800 m.

## What flew over

`dopplerprint flights --near "Livermore, CA" --start "2026-12-20 11:30 -08:00" --hours 2` lists the aircraft that passed
within `--radius` km, nearest first, with the time, distance and height of the closest approach. It fetches what it
needs like `locate` does. `--json` and `--geojson FILE` give the same for other programs.

## Data and the cache

<a id="cache"></a>Everything downloaded lives in one cache: `--cache DIR`, else `$DOPPLERPRINT_CACHE`, else
`$XDG_CACHE_HOME/dopplerprint`, else `~/.cache/dopplerprint`.

| Path | Contents |
|---|---|
| `adsb/store/date=YYYY-MM-DD/` | Processed ADS-B days (docs/DATA.md), ~1.5 GB each |
| `adsb/area/` | Flights fetched for single areas: whole-day tracks of the aircraft that came near, and what they cover. Usually a few MB per area |
| `adsb/raw/<release>/` | adsb.lol archive parts while downloading (deleted after processing unless `--keep-raw`) |
| `typedb/` | tar1090-db aircraft types and registry (~8 MB, fetched once) |
| `geocode.json` | Place-name lookups |
| `weather/openmeteo-*.json` | Archived hourly weather profiles, one per ~1 km site and UTC day (~10 kB) |
| `dem/*.u16`, `dem/tiles/` | Ground heights (30 m) for each search area, built from downloaded 1° tiles; `--offline` uses only what is cached |

<a id="engine"></a>`--engine geodoppler` searches with a second, separate method. Use it to double-check an answer: two methods that
pick the same spot are better evidence than one. It needs `--near`, gives no 90% region, and its scores can't be compared
with the standard engine's. Both share the passes heard, the flight data and the start time, so they can be wrong together.

<a id="also"></a>**Several recordings from one spot.** `--also "FILE@START"` adds another recording made at exactly the same spot, on any day, and
may be repeated (up to 8 recordings in all). Leave out `@START` when the file knows its own start time. Each is matched with the
flights of its own time, and one spot has to fit them all. A plane on another path can rule out the mirror spot, and faint matches
add up. A recording that fits no better than it fits flights from other times is left out, and `recordings` in the JSON says so, with the
reason (`why`): `chance`, `weak` (no clear match), `unchecked` (too few flights at other times) or `alone` (one recording can't overrule the first).
It needs `--near` or `--claim`, the standard engine and a known date, and can take a few times as long as searching each one alone.
How it was measured: [research note](research/recordings_together_2026-12-26.md).

```bash
dopplerprint locate monday.wav --start "2026-05-14 10:41 -07:00" --also "thursday.wav@2026-05-16 13:50 -07:00" --near "Livermore, CA"
```

<a id="flights"></a>ADS-B comes from the adsb.lol `globe_history` daily archives (ODbL). `--flights` says what to fetch when the
cache lacks it:

| `--flights` | Downloads |
|---|---|
| `auto` (default) | `area` when `--near` is given, else `day` |
| `area` | Only the aircraft that came near the search area around that time: 125 to 610 MB in tests, most over big cities (docs/DATA.md) |
| `day` | The whole day, ~3.5 GB per UTC day the time window touches. Worth it for many recordings of one day |

<a id="flight-log"></a>`--flight-log FILE` adds an aircraft from a log you have, for one the public data misses or has too few positions of. It
needs `--near`, and may be repeated. It reads:

| File | Needs |
|---|---|
| GPX | Track points with `ele` and `time` |
| KML | A `gx:Track` with times; a plain drawn line has none |
| CSV | A header naming time, latitude, longitude and altitude, with the unit in the name (`altitude_ft`, `altitude_m`). Flightradar24 and OpenSky tables work as they are |
| readsb or tar1090 trace | JSON, zipped or not |

Heights are taken as above sea level. Positions more than 60 s apart split the log. If the public data has the same flight, the
log replaces it. The chance check still compares with public flights from other times, so an answer that rests on your log
is only as good as the log.

A day already in the cache is always used. Either way a yes/no question shows the size first; `--yes`
skips the question, `--offline` never downloads, and `--max-cache-gb` (default 20) refuses a download that
would grow the cache past it. Downloads resume after an interruption: they wait about two minutes for a lost connection, and a later run goes on from what was kept. Ground heights for the search area (~60 MB per 1° tile, USGS or Copernicus)
are downloaded without asking, up to 1 GB; `--offline`, or `serve` with downloads off, uses only cached ones. An area that reaches into
neighbouring tiles needs those too. Without all of them nothing is searched and the report says what is missing; `--flat-ground` searches as if
the ground were at sea level, which on high ground can put the spot far off.

<a id="weather"></a>**Weather.** The search models sound with the wind and temperature at the recording's time
and place: hourly temperature, humidity and wind on the 10 m, 80–180 m and 1000–300 hPa levels from the
[Open-Meteo](https://open-meteo.com/) Historical Forecast API (`best_match`: NOAA HRRR, 3 km, over the US),
interpolated to the middle of the recording. Each pass uses the mean wind vector and sound speed of the layer
from the ground to the aircraft (docs/PHYSICS.md §4a); the report's `Air:` line gives what was used, e.g.
"wind 6 m/s from 250° averaged 0–900 m; c 341.2 m/s". One request per UTC day and site; the only things sent
are latitude and longitude rounded to 0.01° (~1 km) and the date. `--no-weather` searches in still air
(c 343 m/s, or the `--config` atmosphere); `--offline` uses cached weather only and otherwise falls back to
still air with a note. A day is cached once it is two days old (the archive fills in over the first day).
Terms: data CC BY 4.0; the free API is for non-commercial use, 600 requests/min, 5,000/hour, 10,000/day per
IP, no key; commercial use needs an Open-Meteo API plan. The archive has HRRR from 2018 and most other models
from 2021–22. With weather on, a `--config` `[search.atmosphere]` is replaced, not combined.

<a id="output"></a>
## What you get

The terminal report gives the best location with an OpenStreetMap link, a calibrated 90% region (its area,
and how many separate islands it covers), the probability of each distinct solution (a single pass can't tell
the two sides of its track apart: the "mirror solution"), the aircraft each pass was matched to, and the
recording's start time as fitted. `--json` prints the same report as JSON (`posterior`).

The region is calibrated to hold the true spot about 90% of the time: on 31 real phone recordings for one or two passes,
and on simulated ones for more passes (the report says which). With one aircraft
heard, the mirror is always listed: its probability reflects model error, not evidence about the side. A flight
that turned 60° or more while heard does tell the sides apart, and has its own, simulated, calibration:
docs/research/turning_flights_2026-12-24.md.
Calibration and its limits: docs/research/region_2026-12-25.md. The JSON also keeps `confidence`, a
heuristic on the score gap to the next distinct spot (z units: **high** ≥ 6, **medium** ≥ 2, **low** below);
it is not a probability.

<a id="claim"></a>**Checking a claim.** `--claim "Livermore, CA"` (or coordinates) asks whether the recording fits where someone says
it was made, at the time given with `--start`. The answer is one of three:

- **consistent**: a trusted match has the claimed area in its 90% region. It doesn't prove the claim; nothing speaks against it.
- **doesn't fit**: a trusted match lies 5 km or more outside the claimed area.
- **can't tell**: anything else. No match is never taken as a false claim, because planes can be missing from the flight log.

Coordinates are taken as exact to 250 m and a place name to 5 km; write `lat,lon,radius_km` to say otherwise. Without
`--near`, the ground around the claimed place is searched: 10 km, or the claim's own radius up to 50 km. With `--near` the claimed
place can be anywhere, outside the US too, and up to 600 km in radius. A box (`west,south,east,north`) counts as that box. In the JSON this is `claim`.

On 40 phone clips with the start time known to 60 s: 23 of 40 true claims came out consistent and 17 "can't tell"; none was called
false. Of 80 false ones, 79 came out "can't tell" and 1 consistent: a recording claimed at the right place but the wrong hour, where another flight fitted by
chance. "Doesn't fit" was never said to the false claims in this run, so expect "can't tell" for most of them. A best spot can lie up to 9 km from
a claim that is consistent, when the area that fits has several parts.

Files go to `./dopplerprint-results/<name>/` (`--out` to change):

| File | Contents |
|---|---|
| `result.html` | Single-file map: score heatmap, candidate spots, tracks, passes and the spectrogram |
| `result.geojson` | Cells, candidates, tracks and passes (WGS84) |
| `result.gpkg` | The same layers for QGIS, styled (docs/GEO.md) |
| `spectrogram.json` | The spectrogram image and its axes, for the web app |
| `result.json` | The report |
| `why.json` | What the search weighed, for looking into a wrong or missing answer ([below](#why)) |

Exit codes: 0 found, 1 error, 2 needs input (a missing time or place, or a download to confirm), 3
inconclusive (no passes heard, no flights in the window, or a match too weak to trust; the report says
which).

<a id="why"></a>
`why.json` is written for every search that got as far as listening, with or without an answer. Send it along with a report of a
wrong or missing answer. It holds no audio, but it does hold the place and time given. It has:

- `report`: the same as `result.json`, and there also when a search found nothing.
- `heard`: `passes` are the curves used, `dropped` the lines left out, with the reason for each.
- `places`: the best spot, or without a match the middle of the search area; and the place given with `--claim`, which is how to ask
  why the true place lost. For each curve it lists up to 15 planes within 15 km, best fit first. `ruled_out_by` says which of closest `distance`,
  `speed`, `start` time or turning `path` turned a plane down, and `distance_m`, `speed_mps` and `start_s` give the plane's `value` beside
  what `fits` the curve. `curve_misfit_percent` is how far the logged path strays from the curve in pitch at the start time that suits it best;
  `null` means the log covers less than half of the curve. `log` shows holes in the flight data and whether the log ends or starts at the closest approach.
  `scored_here` and `scored_best` are that plane's score within 300 m of the place, and at its own best spot; `null` means the search never scored it there.

Times ending in `_s` count from the start time given. `places` is empty with the second engine, which judges planes in another way.

<a id="decoy"></a>**Chance check.** After a match, the same search runs up to nine more times against flights from times the
recording was not made, on both sides of the start (first shift: the window plus the recording plus 10 min, at
least 15 min; only ADS-B days already cached). If any of them scores as well as the best match, some flight fits
the passes by chance and the run is inconclusive. A chance match gets through about 1 time in 10, for each run:
trying many windows or areas until one passes defeats the check. Fewer than nine usable comparisons (days not
cached, or under half the traffic) also gives inconclusive. A run that passes takes up to ten times one search;
narrow `--start` and `--near` to make every search cheaper. Validation:
docs/research/decoy_rank_2026-12-23.md.

An inconclusive run has `location: null` in the JSON. `reasons` lists why (`code` and `message`), `rejected` is the
spot that scored best but is not trusted, `checks` has the chance check's value and threshold, and `decoy` the
score of every comparison.

<a id="browser-app"></a>
## Browser app

```bash
dopplerprint serve --open
```

This opens a local page at `http://127.0.0.1:8737/` that runs the same pipeline as `locate`. Drop a
recording on it, say when it started (a rough time is fine; widen "give or take" to match) and roughly where.
Then press **Locate**. The page shows progress (including any ADS-B download) and then the result: the best
location and its confidence level, the mirror solution if one scores nearly as well, the aircraft it matched,
the flyover replayed on a map, and downloads ([WEB.md](WEB.md)). If the time or place is missing, the page marks the field.
Fill it in and press **Locate** again; the recording doesn't have to be uploaded again.

The page can't ask the yes/no download question, so starting the server counts as the yes: a missing ADS-B
day is downloaded into the [cache](#cache) unless that would pass `--max-cache-gb`.
`--allow-download false` never downloads, and a job that needs data then asks for it instead.
`--demo` serves canned results without running anything, to try the page with no data.

| Option | Default | |
|---|---|---|
| `--allow-download` | `true` | `false`: use only what is already in the cache. |
| `--cache`, `--max-cache-gb`, `--config` | as for `locate` | |
| `--demo` | off | Canned results; no audio is analysed. |
| `--port` | `8737` | If it is taken, the next free port up to +10 is used. `0` picks any free port. |
| `--host` | `127.0.0.1` | Only this computer can reach the page. `0.0.0.0` exposes it to your network with **no authentication**. To record with a phone, use "Record with your phone" on the page instead ([how](WEB.md#a-phone-on-the-same-network)). |
| `--jobs` | `<cache>/jobs` | One folder per recording: `job.json` (form, status, progress, outcome), the audio, `results/`. |
| `--max-upload-mb` | `1024` | Larger uploads are refused. |
| `--open` | off | Opens the page in your default browser. |

Recordings are analysed one at a time, in the order they were submitted. Jobs survive a restart: queued
jobs resume, and a job that was running when the app stopped is marked as failed and can be run again.
Delete a job's folder under `--jobs` to forget it. Only one server uses a `--jobs` folder at a time: starting a second one
says where the first is, and with `--open` shows it.

Uploads are checked by content (WAV, MP3, FLAC, OGG/Opus, M4A/AAC, WebM, AIFF, CAF) and not by file name. They are stored
under a server-chosen name. The API (`/api/jobs`) is described at the top of `crates/dp-serve/src/http.rs`.
