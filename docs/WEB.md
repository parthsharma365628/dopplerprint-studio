# Web app

`dopplerprint serve --open` starts a small local server (`crates/dp-serve`) and opens the site. The files in
`crates/dp-serve/src/web` are embedded in the program: plain HTML, CSS and JavaScript modules, with no build step.

## What it does

| Part | What it is for |
|---|---|
| Tabs | Home, Locate, Find a plane, My recordings, Samples and Guide, always in sight: across the top, or along the bottom on a phone. Every page but Home starts with a link that names where it goes back to |
| Home | What the tool does, three ways in (locate, samples, guide), your latest recordings, and a sample flying past without sound |
| Samples | Three bundled results that work with no data and no internet, with a picture of each. An open sample says "Sample, not your recording" at the top all the time. The guided tour goes through all three: one found, one that can't settle the side, one where the right answer is “can't tell” |
| Guide | How to make a recording, fill in the form and read the answer, then why it works and how good it is |
| Locate a recording | Choose a file, time and place, in that order; everything else is under "More options". The sound is drawn and playable before a search is started |
| A first check | On Locate, as soon as a file is chosen (`look.js`): whether something that sounds like a propeller plane or helicopter goes by, before any flight data is downloaded. It only advises; the file can be sent anyway. See "The first check" below |
| Find a plane | The reverse of Locate: two or three recordings from known places give the plane's path, speed and height, without flight data (`plane.js`). Says everywhere that it has only been tried on simulated planes. See "Finding a plane" below |
| Several recordings | From Locate, or by dropping several files or a folder anywhere (`several.js`): each is given the first check and its start time from the metadata, then the ones ticked are searched one after another. Each is a search of its own, with a line in a table that can be saved for a spreadsheet. See "Several recordings" below |
| Phone videos | On Locate, Several recordings and Find a plane: MP4, MOV, M4V and 3GP are taken like a voice memo (`video.js`, `webm.js`). The page copies the sound track, bit for bit, into a new file. Of the video's own notes it keeps the date it was made and whether Android made it, never the place, the device or a thumbnail. An empty `skip` box in the index is how the engine knows it was a video. A file with sound alone loses its notes the same way, and in WebM and MKV they become empty filler. When the sound can't be taken out safely (cut short, stored in fragments, an unknown kind of sound, an index that can't be right, or WebM, MKV and AVI with a picture; the first three even when it holds sound alone), nothing is sent: Locate asks before it uses the whole video, and the other two pages leave it out and say so |
| Start time from the metadata | On Locate: filled in when the file's metadata has one, with a line that says so. A time someone typed is never replaced. Unless the device is known to write the start, the time can be the start or the end, so the middle is filled in and "Give or take" is widened to cover both. Choosing another time zone then shows the same moment in that zone |
| Dates | Day first everywhere, dd/mm/yy, whatever language the browser uses. The date field is the site's own (`start.js`), because a native one follows the browser. Engine text passes through `dayFirst` in `when.js`; files and the command line keep 2026-11-04 |
| How sure is the date? | On Locate: searches up to 31 days from the date given, and "Any time of day" under "Give or take" searches every hour. What that downloads, the disk space and a rough time are shown before the search starts, and going over the disk limit has to be allowed |
| Possible planes | On a result: when several flights fit about equally well, a tab for each with its own values and map, marked "Possible, not confirmed". An answer keeps the first tab |
| Result | The location, confidence, other possible areas, aircraft heard, and the chance check |
| Map | Likelihood heatmap, 90% region, flights, and the flyover replayed with its sound waves at real speed |
| 3D | The same flyover at true height over real terrain: the plane banking and climbing, sound spreading as spheres, and four cameras (free, behind the plane, from the microphone, circling the spot) |
| Instruments | Where in the sky to look, height, ground speed, direction, climb, distance, how late the sound is, and pitch shift |
| Height and distance | Both through the recording, on the same time axis as the spectrogram |
| Spectrogram | Click to play from there. Shows the pitch curve that was fitted |
| See and fix the curves | How each pitch curve was found, step by step. Curves can be left out, moved, redrawn, or found again with other settings, and then searched again |
| Try a spot | Drag a pin to see the pitch a microphone there would have heard |
| Measure | Distance from the answer to a known spot |
| My recordings | Search and filter; every located recording is a dot on the map |
| Record here | On Locate: records with the computer's microphone, with echo and noise clean-up off, and fills in the start time from the clock, give or take 10 seconds. Browsers allow this only on https or on the computer that runs the site, so a phone goes through "Record with your phone". If you ask for it, the page remembers where you were in this browser, never sends it, and shows it beside the answer |
| Record with your phone | On Locate: shows a code that opens the site on a phone in the same network, where "Record here" works. The computer does the search. Off until asked for ([how it is kept safe](#a-phone-on-the-same-network)) |
| Use only part of it | On Locate: drag the two edges on the picture of the sound. The browser cuts the recording and moves the start time along, then uploads only that part. See "Cutting a recording" below |
| Engine only | Plays just the engine's traced note and its overtones, with other sounds filtered out |
| Other searches | On a result: every search of the same recording, with a warning when their answers are over 1 km apart |
| Other recordings from this spot? | On a result: choose other recordings made at exactly the same spot, and search them all as one ([how](USAGE.md#also)). The new result lists what each one added, and which were left out. "Change details and run again" keeps them together unless unticked |
| Before you share | On a result: whether the recording gives its place away, and what to do about it if it should stay private |
| Save | The view as a picture, or the flyover as a film with its sound, both with the map credits |
| Save a picture | On a result: one PNG to post or send, with the verdict in the page's own words, the region, the map and the sound (`card.js`). It is shown before it is saved, with a warning that it gives the place away. A result that isn't `found` gets no map, time or plane. Nothing is uploaded |
| Save a report | On a result: one page for someone without the app, with the map, planes, pitch curves, how sure it is and its limits (`report.js`). It has no scripts and fetches nothing, and prints to two or three A4 pages. A result that isn't `found` gets a report without a map or a place. Before saving, it says what the page gives away; the recording and a true spot you gave are never in it |
| Settings | Metric or US units, day or night colours, keyboard shortcuts, and whether light and heavy work each run on the processor or an NVIDIA card. The usual choice, marked Recommended, is light on the processor and heavy on the card. Kept in the browser |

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
| `flights` | `{provider, source: "area" or "day", mixed?, dates, downloaded, no_track}`, where the flights came from; `mixed` is true when some days came whole and others for the area only; `downloaded` is in bytes, `no_track` counts aircraft nearby that the archive has no track of | Unknown |
| `possible` | `[{rank, lat, lon, score, score_gap, clock, aircraft}]`, flights that fit about as well as the best one, best first. When the result is `found`, the first is the answer itself. Never an answer otherwise. Each has a report and map of its own in `possible-<rank>/` | None |
| `days` | `{days, from_utc, to_utc, windows, empty, skipped, future_from_utc?, checkable}` of a search over several days or a whole day: searches made, those without a flight nearby, dates or stretches (UTC) without flight data, when the part that is still to come begins, and whether other times were left for the chance check | One start time was searched |
| `device`, `timing` | `cpu` or `cuda (<name>)`, and `{plan_s, score_s}` | Unknown |
| `flight_logs` | Names of aircraft added with `--flight-log` or "Your own flight log"; absent without any | None |
| `claim` | `{fit: "consistent", "does_not_fit" or "cant_tell", place, bbox, distance_km, message}`, whether the recording fits "Check where someone says it was made" ([what it means](USAGE.md#claim)). `place` is a circle; `bbox` (west, south, east, north) is there only when a box was claimed, and then it is what counts. The page shows anything but `cant_tell` only with status `found` | No place was claimed |
| `recordings` | `[{role: "backs", "left_out", "no_passes" or "no_flights", duration_s, passes, start, gain, decoy, clock, aircraft}]` of a search of several recordings from one spot, the uploaded one first and the others in the order of the form's `also`. `gain` is what it adds to the score, and `decoy` its own chance check. `aircraft` at the top level are those of the first recording. When that one doesn't count, there is no answer for it and `reasons` has `not_with_others` | One recording |
| `reasons` with `far_spots` alone | The match beat chance, but only the area can be told. The page shows the region and a grey "best guess, not confirmed" pin (`posterior.answer`), never the answer pin | A turned-down match, hidden until asked for |
| `clock_check` | `{corrected, pinned, earliest_s, latest_s, offset_s, uncertain_s, far_off, given_tolerance_s, searched_s, moves_m}`, what the sound says about the start time ([what it means](USAGE.md#clock)). Only shown for a `found` result; it means nothing otherwise. Not made when several recordings are searched together | The fitted start alone |
| `engine` | `standard` or `geodoppler`, the search that ran. Scores of the two can't be compared, and `geodoppler` has no `posterior` | `standard` |

`alternatives` are other spots, never the best one.

`noisy` says that noise nearly hides the plane; the page then warns that it can change the answer, and so does the first check.
`passes_from` says who chose the curves: `engine`, `tuned` (settings were changed) or `edited` (picked or drawn by hand).

## Comparing answers

"Get a second opinion" on a result does two things. It searches the recording again with the other engine, and it compares
the answer with one from another program or a known spot (`compare.js`): coordinates, JSON or GeoJSON, read in the page and
sent nowhere. The verdict is agree, disagree or can't tell, from whether each spot lies in the other's region. Other
programs' confidence is never shown, because it isn't comparable, and an import that is not an answer gets no place on the map.

## The 3D view

`scene.js` is a MapLibre custom layer in plain WebGL 2, with no extra library. Positions are metres east, north and up
from the microphone. `map.js` turns a moment of a flight into what the scene draws, and moves the cameras. Without
WebGL 2 the site stays on the flat map.

- Heights in `track` features are above the ellipsoid, and `run.ground_h_ell_m` is the ground the engine used. When the
  engine had no terrain (`terrain` begins "flat ground") that ground is sea level. The
  instruments then say "above sea level" until the browser has loaded real terrain, and "above ground" after that.
- The bank angle is worked out from how fast the plane turns; flight logs don't carry it. The plane is drawn larger than
  life so it can be seen. Its path, height and the sound spheres are to scale unless "Heights" is changed in Layers.
- Public terrain tiles contain a few broken heights, some at ±32,768 m, which tore the ground into white stripes.
  `relief.js` mends each tile before the map uses it.
- MapLibre 5.24 can't add or remove terrain inside a style change, so `restyle()` does it separately.

New search options belong under "More options" (`#more`) in `form.js`, in the section they fit or a new one with a plain name.
Pages, tabs and the strip with the way back are in `pages.js`. The pictures on the Samples page are in `web/samples`; take them again if the map changes a lot.

## Several recordings from one spot

`rerun` accepts `also: [{id}]`, other jobs whose recordings were made at the same spot (at most 7). Each brings its own start time, curves
and settings; the place comes from the form. The server refuses a recording without a start time, a recording
twice (also as another try of it; the engine refuses a second copy of the same sound too), a search over
several days, the second engine, and a form without a place. A first upload can't have `also`.

## Finding a plane

`app/plane.rs` in `dp-core` traces the pass in each recording as a search does, puts all on one clock and hands them to the solver in `array`.
**Only simulated sound has been tried, never a real recording** ([numbers and limits](research/plane_from_microphones_2026-12-25.md)), and the page says so
on the form, the example and every result. Keep that note until real recordings have been measured.

- A clap lines recordings up: the loudest short sound within 1.5 s of the time given. Start times are taken as good to half a second and need three recordings.
- Recordings must be 0.5 to 2 km apart, the only distances that were simulated.
- Only `found` is one answer. `several` (always with two microphones) shows each flight in turn and calls none of them the plane's. `unknown` shows no path.
- A height that can't be told is left out everywhere, so such a result has no 3D view and no instruments.
- With several passes in a recording, the clearest set that can be one plane by time and fits a flight is used; when one pass fits a flight in two pairings, none is given. The result says at what time each pass was heard.
- The example is simulated: `plane_from_mics_audio` wrote `samples/plane.json` (rounded) and `samples/plane.mp3`.

## A phone on the same network

Browsers give a page the microphone only over https, so "Record with your phone" opens a second address for it (`phone.rs`):

- It is off until a page on the computer itself turns it on, and it ends with the program. The usual address stays on this computer only.
- It listens on the computer's own network address, the first free port from 8747 to 8756 or else any free one, and answers no other host name.
- With several networks it takes the Wi-Fi or cable before any VPN or virtual machine, told apart by the name and kind of the connection (if-addrs, MIT
  or BSD-3-Clause). The page offers the others too.
- The page says how far the phone got. A connection without a request usually means that the phone stopped at the certificate's warning. It could
  also be another device, so the page only says that something arrived. Connections from this computer itself don't count. After 25 seconds without any, it opens the help: firewall, same Wi-Fi, VPN, hotspot. On Windows the page says beforehand that the firewall will ask.
- The code holds a random 128-bit secret. Opening it once gives the phone a cookie; without that every request gets 403. Turning it
  off and on again makes a new secret, which locks earlier phones out. A request still running when it is turned off can't start a search any more.
- The certificate is made on the spot and never saved. No authority vouches for it, so the phone warns once each time it is new.
- **This doesn't stop an attacker who is active on the same network.** They can pose as this computer with a certificate of their own, behind the same
  warning, and learn the secret from a phone that goes on. "Is it really this computer?" shows the certificate's SHA-256 fingerprint to compare with
  the one the phone shows. Otherwise use it only on a network whose users you trust.
- A phone that is in can do what the page can: see, search and delete recordings. It can't turn the address on or off.

Checked with Chromium as the phone, using its test microphone, and once on a real phone (model not known) with a Windows PC on 26 December 2026: the
recording arrived.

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
| `GET /api/info` | Version, upload limit, `card`, the name of the NVIDIA card that can be used, or null, and `phone: {on}` when this page can turn on an address for a phone | Header, form |
| `GET /api/phone` | `{step}`: "waiting", "reached" when a phone connected but has no page yet, "open", or null when off | Record with your phone |
| `POST /api/phone` | `{on, ip?}` turns that address on or off and gives `{url, code, ip, addresses: [{ip, name, unlikely}]}`, the code as rows of 0 and 1. Refused on the phone's own address | Record with your phone |
| `GET /api/jobs` | The newest 200 recordings, without their files or progress, and how many there are in all. `?before={id}` gives the next 200 older than that one | My recordings |
| `POST /api/jobs` | A new job. Body is the audio; `X-Filename` and `X-Locate` carry the form | Locate |
| `GET /api/jobs/{id}` | State, progress and outcome | Progress and result |
| `POST /api/jobs/{id}/rerun` | A new job on the same audio | Change details and run again |
| `POST /api/jobs/{id}/trace` | Every step from sound to curves, under `{settings}` (null for the usual ones) | See and fix the curves |
| `POST /api/jobs/{id}/fit` | The curve that `{settings, points: [[s, Hz]], snap}` gives | Moving or drawing a curve |
| `POST /api/overhead` | Propeller planes and helicopters about to pass `{near, ground_m, source}` (height of the ground, 0 when unknown; adsb.lol, or adsb.fi when the person picks it): `{area, planes: [{name, type_code, engine, in_s, distance_m, altitude_m}]}`. The source learns the place to about 10 km ([how often it comes true](research/live_passes_2026-12-25.md)) | "Is a plane coming?" |
| `POST /api/look` | What can be told about a file before a search: `{saved: {t, wall, is_start} or null, heard: {duration_s, verdict: "usable", "doubtful" or "nothing", passes_s, why} or null, error}`. `t` is UNIX time; `wall` is the clock's time when the metadata has no zone. Body is the audio, `X-Filename` its name, `X-Page` any text that names the page: its newer look replaces an older one. Nothing is kept. 503 when 4 are under way | A file just chosen |
| `POST /api/plane` | The path of a plane heard in two or three recordings. Body is the recordings one after another; `X-Plane` holds `{clocks: "clap" or "times", recordings: [{name, lat, lon, at_s, bytes}]}`, `X-Page` works as for `look`. Gives `{status: "found", "several" or "unknown", message, check, duration_s, recordings, curve, flights: [{speed_mps, heading_deg, height_m or null, region, times, track, nearest, …}]}`, or 422 with what the person can put right. `check` is what only the person can rule out, such as places given to the wrong recordings. Nothing is kept | Find a plane |
| `POST /api/estimate` | What a search would take, for the same form as `POST /api/jobs`: `{days, windows, future_from_utc?, checkable, download_gb, disk_gb, used_gb, limit_gb, free_gb?, search_s: [without, with the chance check], device}`. Looks up a place name like the search does | How sure is the date? |
| `POST /api/logs` | Keeps a flight log of the user's own and says what it holds: `{id, name, holds: {aircraft, from, to, positions}}`, or 422 with what is wrong. Body is the file, `X-Filename` its name. The form then carries `logs: [{id, name}]`. One that no recording uses is deleted after a day, or with the last recording that used it | "Your own flight log" |
| `DELETE /api/jobs/{id}` | Removes the recording and results. While it is being analysed: stops the search and keeps the recording (202) | Delete, Stop this search |
| `GET /api/jobs/{id}/audio` | The uploaded file | Player |
| `GET /api/jobs/{id}/files/{json,geojson,gpkg,html,spectrogram}` | Result files | Result, map, downloads |
| `GET /api/jobs/{id}/files/possible-{rank}.{json,geojson}` | The values and map of one possible match | Possible planes |

Errors are `{"error": "<sentence>"}` with a 4xx or 5xx status.

## What leaves the computer

The recording doesn't. The browser loads map backgrounds from OpenFreeMap, USGS (aerial photos) and AWS (terrain), so
those services can see which area is on screen. The engine fetches flight logs, place names, terrain and weather. "Is a plane coming?" tells adsb.lol the place to
about 10 km every 15 seconds while it is on. If the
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

## Cutting a recording

Cutting into a pass loses evidence. The bundled one-pass recording (simulated sound on a real flight, 120 s, plane closest
at 62 s) was searched whole and cut eight ways on 25 December 2026 and searched with the right time. This is one recording, so it shows the
risk and doesn't measure how common it is.

| Kept | Best spot from the truth | Share of the best spot | Confidence |
|---|---|---|---|
| 0 to 120 s (all) | 20 m | 81% | medium |
| 5 to 115 s | 20 m | 76% | medium |
| 10 to 110 s | 7 m | 70% | medium |
| 15 to 105 s | 29 m | 64% | low |
| 20 to 100 s | 250 m | 56% | low |
| 24 to 120 s | 20 m | 64% | medium |
| 0 to 96 s | 37 m | 66% | low |
| 24 to 96 s | **1,555 m, wrong side of the path** | 51% | low |
| 30 to 90 s | **1,638 m, wrong side of the path** | 53% | low |

The 24 to 96 s part cut in the browser and by ffmpeg gave the same spots. Cut to 0 to 30 s, or given a start time an hour
out, the engine said it can't tell. So the page asks to keep each plane from first to last, and starts with 90% kept.

## The first check

It listens the way a search does and calls a file usable when at least one pass is one the search would pick on its merits
(`usable` in `events/passlike.rs`). No threshold was set or changed for it. Tried on 25 December 2026:

| Recordings | Usable | Doubtful | Nothing |
|---|---|---|---|
| The 10 outdoor clips of [this test](research/outdoor_recordings_2026-12-25.md), each with a logged propeller plane or helicopter near | 10 | 0 | 0 |
| 4 simulated engine sounds on real flights (the 2 samples, 2 test recordings) | 4 | 0 | 0 |
| 15 kinds of everyday sound from [ESC-50](https://github.com/karolpiczak/ESC-50), 40 clips of 5 s joined for each | 1 (sirens) | 9 | 5 |

- One of the 10 outdoor clips (809, Ohio) has no plane visible in the sound, so its "usable" is probably wrong. A usable file is not a
  located one: with a tight start time and area, 5 of those 10 were located right, 3 wrong
  and 2 got “can't tell”.
- The joined clips are too short to hold a slow pass of a car or a train, so real traffic is untested. ESC-50's helicopters came
  out usable and are not counted as everyday sound.
- Since 26 December the engine listens a second time when nothing usable is heard. On 48 kinds of ESC-50 sound without aircraft, sirens
  and insects come out usable ([note](research/noise_2026-12-26.md)). The table above is from before that.
- A 4-minute file takes about 1 second and an 81-minute one 17 seconds, on a 4-core cloud computer.

## Several recordings

The page needs nothing of its own from the server: it calls `POST /api/look`, then `POST /api/jobs` for each file, and the server's queue
searches them one at a time. Recordings from one spot that should give one answer are another matter; here every file stands alone.

- A recording the first check doesn't call usable starts unticked. It can still be ticked and searched.
- A start time and a place are required, unlike on Locate. A search of the whole country downloads about 3.5 GB for each date, so a list of
  them could fill a disk; those are left to Locate, one at a time.
- A start time that may be the end of the recording widens "Give or take" for that line only, by the rule Locate uses (`guessStart` in `look.js`).
- "Don't search the rest" takes back what hasn't begun. When the disk is full or the engine is gone, sending stops and the rest stay ready.
- The browser keeps the ids of the recordings sent, so the table is there again after the page was closed. Files not sent yet have to be added again.
- In the saved table only a located recording has coordinates. Text that starts like a formula gets an apostrophe in front.
- Every recording is judged alone. Wrong answers over a long list have not been measured.
- At most 100 lines, and at most 5,000 files are read out of a dropped folder. The page says so when there were more.
- The same file twice counts once: same name, size and time, and the same bytes at the start, middle and end.

## Bundled third-party files

MapLibre GL JS (BSD-3-Clause) and Barlow (OFL) are in `web/vendor` with their licences. The WAV writer in `web/trim.js` is
cut down from audiobuffer-to-wav (MIT), whose licence is there too. Reading dropped folders in `web/files.js` is cut down from file-selector 5.0.3 (MIT), with its licence there as well. `samples/basemap.json` is from
Overture Maps, © OpenStreetMap contributors (ODbL). `samples/states.json` is from us-atlas (US Census, public domain).

The Opus decoder is opus-decoder 0.1.1 (MIT or Apache-2.0, used under Apache-2.0), kept in `vendor/opus-decoder` with its licence and a faster
Fourier transform ([AUDIO.md](AUDIO.md)).
The web server is tiny_http 0.12 (MIT or Apache-2.0), kept in `vendor/tiny_http` with its licences, one fix
(BUG-20261225-W3) and a current rustls for https. The phone's certificate comes from rcgen and its code from qrcode (both MIT or Apache-2.0).
