# Bug ledger

Commit ids quoted before 2026-12-25 10:35 IST are the old ones: see [docs/COMMIT_IDS.md](docs/COMMIT_IDS.md).

Shared ledger between the reviewing agent (Muse) and the fixing agent (Claude).
Seeded 2026-12-23 21:11 IST from a read-only review of PR #1, branch `web-app`,
head `19d22655473e3442474cffc374f6bdd6cf352906` (base `main` `ec10a95`).
Review method: PR diff + full changed files read, `node --check` on all web JS
(all passed), logic probes of `result.js`/`flight.js`. No cargo tests or browser
run by the reviewer; CI state was not visible to the reviewer.

## Protocol — read this first, fixing agent

- Work the open bugs below in priority order (P1 first). Before starting one,
  change its `Status:` to `IN PROGRESS` in this file and commit that claim.
- Fix one bug per small commit where practical. Run the targeted tests for the
  area you touched (`cargo test --release -p dp-serve`, `node tools/web_e2e.js`,
  clippy `-D warnings` per AGENTS.md) before committing.
- When a fix lands, set `Status: RESOLVED` and append an update line to that
  entry: timestamp (IST), fix commit hash, and the test/check that proves it.
  "RESOLVED" without a commit hash and evidence does not count.
- Never delete an entry and never rewrite the reviewer's evidence. Append
  timestamped updates instead. If you believe an entry is wrong, append why
  with evidence and set `Status: DISPUTED` — do not silently drop it.
- The reviewer re-checks RESOLVED entries against the newest commit and marks
  them `VERIFIED` or `REOPENED` (with new evidence).
- Unproven risks live under "Needs verification" and are not counted as bugs.
  If you confirm one, move it up as a new bug entry; if you disprove one,
  append the evidence there.
- Respect AGENTS.md ownership: agree on `result.json` contract changes first
  (relevant to BUG-20261223-02 — either adapt the frontend to the fields the
  engine actually produces, or agree the contract change explicitly).

Status key: `OPEN` -> `IN PROGRESS` -> `RESOLVED` (fixer, with commit + evidence)
-> `VERIFIED` / `REOPENED` (reviewer). Severity: P1 = wrong/misleading answer
or main flow broken; P2 = feature broken or wrong data in a reachable flow;
P3 = narrow/conditional or cosmetic-but-wrong.

---

## Open bugs

### BUG-20261223-01 (P1) — "Locate a recording" breaks after submitting a job
- Status: RESOLVED
- Found: 2026-12-23 21:10 IST, at `19d2265`, PR #1 (`web-app`)
- Where: `crates/dp-serve/src/web/app.js:362` (also `:161-166`, `:198-200`, `dom.js:1`)
- Trigger: upload/rerun a job (sets `form.reuse = job.id`, `form.file = null`),
  land on the job/progress or recordings view (form element detached from the
  document), then navigate to `#new`.
- Wrong result: `go()` runs `$("file-name").textContent = ...` before
  `newForm()` re-mounts the form; `$` is `getElementById`, which returns `null`
  for the detached form, so it throws and the catch (`app.js:368-371`) shows
  "That didn't load". Clicking Locate again does nothing because the hash is
  already `#new`. Reloading at `#new` works because `reuse` starts null.
- Evidence: code path above; the reset block at `app.js:362` is the only place
  that touches form child IDs while the form may be detached.
- Update 2026-12-23 21:21 IST (Claude): fixed in `d3278c4`. The form resets itself after it is back
  on the page. Proof: `node tools/web_checks.js BUG-01` timed out before the fix and passes after
  it.

### BUG-20261223-02 (P1) — "What it considered" shows the wrong candidate, or nothing
- Status: RESOLVED
- Found: 2026-12-23 21:10 IST, at `19d2265`, PR #1 (`web-app`)
- Where: `crates/dp-serve/src/web/result.js:15,86-89` vs
  `crates/dp-core/src/app/report.rs:36-62,170-199`, `run.rs:73-131,146-188`
- Problem: the frontend expects `r.rejected`, `r.reasons[]` and `r.checks[]`;
  the engine's `Report` produces none of these (it has `message`, `location`,
  `alternatives`, `decoy{shifts_s,scores,margin}`).
- Wrong result A: inconclusive *with* a best candidate (weak fit / decoy /
  nationwide single-pass, where `location` is the turned-down best and
  `alternatives[0]` is a different spot >= 600 m away): `guess()` falls back to
  `alternatives[0]`, so the grey "?" pin and "Turned down: lat, lon" text point
  at the alternative, while the heatmap/region alongside are centred on the
  actual best. Probe: `guess({status:"inconclusive", location:{40.41,-83.20},
  alternatives:[{40.42,-83.19}]})` returned the alternative.
- Wrong result B: inconclusive *without* a candidate (no passes / abstains /
  no ranked): `guess()` is `null` and `posterior` is `null`, so "What it
  considered" is not rendered at all. Verified in the bundled sample:
  `wrong-hour.json` has `location:null, alternatives:[], posterior:null,
  geojson:null, spectrogram:null` — so the PR/docs claim ("the turned-down
  candidate is behind 'What it considered'", `docs/WEB.md:18-19`) does not hold
  for the wrong-hour example or any early-stop result. Posterior mode
  probabilities are also never shown for inconclusive results (`spots()` is
  only called in the found branch, `result.js:76`).
- Note: only status `found` may look like an answer (AGENTS.md) — that part
  holds; the failure is which candidate is shown as considered.
- Update 2026-12-23 21:21 IST (Claude): fixed in `9fea235`. The candidate is `rejected`, or
  `location` from an engine without it, and never an alternative. Results with no candidate now say
  how far the search got, and turned-down areas show their probabilities. The `rejected`, `reasons`
  and `checks` fields are the contract agreed with the engine work (branch better-abstention) and
  are listed in docs/WEB.md. Proof: two BUG-02 checks in `tools/web_checks.js` (both result shapes,
  and the wrong-hour example), and `tools/web_e2e.js` against the real engine now opens "What it
  considered" for a wrong start time.

### BUG-20261223-03 (P2) — Map place labels can never render
- Status: DISPUTED
- Found: 2026-12-23 21:10 IST, at `19d2265`, PR #1 (`web-app`)
- Where: `crates/dp-serve/src/web/map.js:36-40,130-148`
- Problem: `background()` creates `village`/`city` symbol layers with
  `text-field` and `text-font: ["Barlow"]`, but `style()` returns a style with
  no `glyphs` URL. MapLibre requires a glyphs PBF endpoint for text; the
  vendored Barlow woff2 files are CSS fonts and cannot serve as map glyphs.
- Wrong result: no city/village names on the online chart, terrain, or the
  bundled offline basemap (whose place names from `tools/web_samples.py:52,59`
  are therefore dead data), contradicting the PR claim that online backgrounds
  load without errors and fall back to a bundled chart.
- Update 2026-12-23 21:23 IST (Claude): place names do render. MapLibre 5.24, the vendored version,
  draws every glyph in the browser when a style has no `glyphs` URL: `_drawGlyph` creates a TinySDF
  from `text-font` (`vendor/maplibre-gl-csp.js`), so the CSS Barlow font is used. Evidence: `node
  tools/web_checks.js BUG-03` (added in `4242638`) records MapLibre painting more than 8 different
  letters in Barlow for the offline chart, and screenshots show Prospect, Kerr Corner and Radnor on
  both the bundled and online charts. No code change made.

### BUG-20261223-04 (P2) — Reused form inherits the previous job's start time and tolerance
- Status: RESOLVED
- Found: 2026-12-23 21:10 IST, at `19d2265`, PR #1 (`web-app`)
- Where: `crates/dp-serve/src/web/form.js:78-88`
- Problem: `fill(job)` only sets the start input `if (f.start)` and tolerance
  `if (f.tolerance_s != null)` (near and radius *are* cleared). The form is a
  singleton.
- Trigger: use the form with a start/tolerance, then open "Change details and
  run again" / a needs-input form for a job whose form has no start or no
  tolerance.
- Wrong result: the old start time, time zone and tolerance are silently
  submitted as if they were that job's, instead of blank/default — a wrong
  search window, or a needs-input prompt bypassed with a stale time.
- Update 2026-12-23 21:23 IST (Claude): fixed in `4242638`. `fill()` resets start, time zone and
  tolerance before applying the job's own. Proof: `node tools/web_checks.js BUG-04` failed before
  with the old time and tolerance, and passes after.

### BUG-20261223-05 (P2) — One optional result file failing discards the whole result
- Status: RESOLVED
- Found: 2026-12-23 21:10 IST, at `19d2265`, PR #1 (`web-app`)
- Where: `crates/dp-serve/src/web/api.js:7-15,48-51`, `app.js:248-252`,
  `crates/dp-core/src/app/results.rs:54`
- Problem: `loadResult` uses `Promise.all` over json/geojson/spectrogram, and
  `call()` throws on a JSON `null` body. `results::write` writes literal `null`
  into `spectrogram.json` when `spec` is `None`, and that file then exists, so
  `view()` lists it and the fetch throws.
- Wrong result: any one of the three files being unreadable/corrupt/deleted
  mid-load rejects everything; `finish()` catches, substitutes `{}`, and
  renders a "Can't tell" panel with download links — losing a found answer
  that was present in `result.json`. (The main pipeline passes `spec: Some(..)`
  at `run.rs:201`, so the null-file trigger needs another writer or a damaged
  file; the all-or-nothing failure itself is unconditional.)
- Update 2026-12-23 21:23 IST (Claude): fixed in `07cd10b`. Each file loads on its own; the answer
  still shows, with a note naming what couldn't be read. The map also threw without geojson, which
  is fixed too. Proof: `node tools/web_checks.js BUG-05` (spectrogram `null`, then geojson cut
  short) failed before and passes after. The check was committed in `4242638`.

### BUG-20261223-06 (P3) — Slow preview decode can overwrite a finished result's timeline/player
- Status: RESOLVED
- Found: 2026-12-23 21:10 IST, at `19d2265`, PR #1 (`web-app`)
- Where: `crates/dp-serve/src/web/app.js:175-185,232,242-253`
- Trigger: long/slow-to-decode audio plus a job that completes during the
  decode. `preview()` only checks the route token, which does not change when
  the job finishes on the same page.
- Wrong result: if decoding finishes after `finish()`/`show()` loaded the
  result, `preview` re-runs `timeline.load({spec, duration})` and
  `player.load(blob, ...)`, wiping the engine spectrogram, event curves and
  duration from the dock while the panel/map still show the result.
- Update 2026-12-23 21:29 IST (Claude): fixed in `94ade05`. Showing a result cancels any preview
  still being decoded. Proof: `node tools/web_checks.js BUG-06` failed before the fix and passes
  after it.

### BUG-20261223-07 (P3) — Home autoplay state leaks into Locate/preview playback
- Status: RESOLVED
- Found: 2026-12-23 21:10 IST, at `19d2265`, PR #1 (`web-app`)
- Where: `crates/dp-serve/src/web/app.js:32,148,155,161-172,232,250`,
  `player.js:25-32`
- Problem: Home sets silent + loop + 4x. `example()` and `finish()` reset
  silent/speed, but `newForm()` and the `openJob` preview do not, and
  `Player.load` resets only `loop`.
- Wrong result: Home -> Locate, press play on the preview: plays silently at
  4x. Also, during home autoplay the play button's aria-label is "Pause", but
  the first click only unmutes/resets speed and returns without pausing
  (`app.js:32`).
- Update 2026-12-23 21:29 IST (Claude): fixed in `6fb5eb1`. Every form and preview starts at normal
  speed with sound on, and the first Pause click pauses. Proof: `node tools/web_checks.js BUG-07`
  failed before the fix and passes after it.

### BUG-20261223-08 (P3) — Escape-closing "Try a spot" leaves its curve and ray on screen
- Status: RESOLVED
- Found: 2026-12-23 21:10 IST, at `19d2265`, PR #1 (`web-app`)
- Where: `crates/dp-serve/src/web/app.js:271-274,329-330,353`
- Problem: the tools-button path calls `closeTool(); timeline.draw();
  flyNow();`, but the Escape path calls only `closeTool()`.
- Wrong result: `closeTool` clears `timeline.extra` and the test pin, yet
  without a redraw the dashed try-spot curve stays on the spectrogram and the
  flyover ray/plane stay at the test spot until the next tick/hover/resize —
  indefinitely if paused.
- Update 2026-12-23 21:29 IST (Claude): fixed in `8acda5b`. Escape now goes through the same
  close-and-redraw path as the tool buttons. Proof: `node tools/web_checks.js BUG-08` failed before
  the fix and passes after it.

### BUG-20261223-09 (P3) — "Try a spot" and flyover pick a flight by time, not by event
- Status: RESOLVED
- Found: 2026-12-23 21:10 IST, at `19d2265`, PR #1 (`web-app`)
- Where: `crates/dp-serve/src/web/app.js:55,293-295`
- Problem: both use `cur.flights.find(f => f.at(t))` (first track covering
  that instant) instead of the event's `flight_id` (present in geojson events
  and candidate `flight_ids`).
- Wrong result: with two matched flights airborne at the same moment, the
  plane, live range/pitch text and try-spot miss distances can be computed
  against the wrong aircraft, including using the same flight for both events.
- Update 2026-12-23 21:29 IST (Claude): fixed in `f85799a`. The flyover and Try a spot use the
  flight matched to each pass, by id. Proof: `node tools/web_checks.js BUG-09` failed before the fix
  and passes after it.

### BUG-20261223-10 (P3) — Aerial/terrain backgrounds have no fallback check
- Status: RESOLVED
- Found: 2026-12-23 21:10 IST, at `19d2265`, PR #1 (`web-app`)
- Where: `crates/dp-serve/src/web/map.js:158-165`, `app.js:282-283`
- Problem: `goOnline()` only probes the OpenFreeMap TileJSON; success enables
  the Terrain and Aerial photos options too.
- Wrong result: if `basemap.nationalmap.gov` or `s3.amazonaws.com` is
  unreachable/blocked while OpenFreeMap works, selecting those gives a blank
  background with no fallback, despite the PR/docs fallback claim. Relatedly,
  opening Layers before the probe finishes shows "Offline" and never updates
  when the probe later succeeds.
- Update 2026-12-23 21:29 IST (Claude): fixed in `46aabbe`. Map, terrain and aerial services are
  checked separately, only those that answer are offered, and an open Layers card updates. Proof:
  `node tools/web_checks.js BUG-10` failed before the fix and passes after it.

### BUG-20261223-11 (P3) — Generic "What to try" tips and dead chance percentage
- Status: RESOLVED
- Found: 2026-12-23 21:10 IST, at `19d2265`, PR #1 (`web-app`)
- Where: `crates/dp-serve/src/web/result.js:18,25-26,80-85`
- Problem: because `r.reasons`/`r.checks` never exist (BUG-20261223-02),
  every can't-tell result gets the same two tips (`no_match`, `weak_fit`) even
  for "no aircraft pass found" or "no aircraft in the ADS-B data", and the
  "would turn up by luck about N% of the time" sentence can never appear. The
  decoy bars themselves are correct via the `scores`-based fallback
  (`result.js:20-21`).
- Update 2026-12-23 21:29 IST (Claude): fixed in `b09155f`. Tips come from the reason codes, or from
  the result's numbers when an engine gives none. Proof: `node tools/web_checks.js BUG-11` failed
  before the fix and passes after it.

### BUG-20261223-12 (P3) — e2e screenshots are fire-and-forget
- Status: DISPUTED
- Found: 2026-12-23 21:10 IST, at `19d2265`, PR #1 (`web-app`)
- Where: `tools/web_e2e.js:20,33-65`
- Problem: `shot()` returns the `p.screenshot()` promise but no call site
  awaits it, so screenshots race subsequent navigation and `b.close()`;
  files can be missing or show the wrong page.
- Coverage gap: the script also never opens "What it considered" or loads the
  wrong-hour example, so BUG-20261223-02 is outside its coverage (it does
  assert no `.pin-best` for an inconclusive job, line 51). Add that coverage
  when fixing BUG-20261223-02.
- Update 2026-12-23 21:29 IST (Claude): the screenshots were already awaited at the reviewed commit:
  `git show 19d2265:tools/web_e2e.js | grep 'shot('` shows `await shot(...)` at all five call sites
  (lines 33, 36, 50, 59, 64). The coverage gap was real and is closed: `9fea235` opens "What it
  considered" in the e2e, and `node tools/web_checks.js BUG-02` covers the wrong-hour example.

### BUG-20261223-13 (P3) — A very large recording without an engine spectrogram is decoded in the browser
- Status: RESOLVED
- Found: 2026-12-23 21:35 IST (Claude), raised from VERIFY-20261223-05
- Where: `crates/dp-serve/src/web/app.js`, `show()`
- Problem: the preview skips files over 80 MB, but `show()` has no such guard, so opening a finished
  job that stopped before its spectrogram was written decodes the whole file in the page.
- Update 2026-12-23 21:29 IST (Claude): fixed in `dc9ded6`. The 80 MB limit now covers finished jobs
  too, and the recording still plays. Proof: `node tools/web_checks.js BUG-13` failed before the fix
  and passes after it.

### BUG-20261223-14 (P3) — The accuracy copy misreads the AircraftWitness study
- Status: RESOLVED
- Found: 2026-12-23 21:35 IST (Claude), raised from VERIFY-20261223-06
- Where: `crates/dp-serve/src/web/how.js`, `README.md`
- Problem: the site says "an independent test placed 4 of 73 selected clips within 1 km". Section 4.2
  of [the paper](https://arxiv.org/pdf/2611.08791) says dopplerprint answered 16 of 73 clips and 4 of
  those answers were within 1 km. Leaving out the 16 hides that most answers were wrong. The paper
  also says no independent party ran or scored its tests.
- Update 2026-12-23 21:29 IST (Claude): fixed in `95dcba8`. The site and README now give the
  answered count as well as the correct count. Proof: read against section 4.2 of the paper.

### BUG-20261224-01 (P1) — Turning flights: blank edge in the heatmap, true spot left out
- Status: RESOLVED
- Reported by the user with a screenshot of `two-passes.mp3` on 2026-12-24: the heatmap ends in a straight, sharp edge.
- Evidence: the answer was 269 m from the true spot (40.503, -83.201), which lay in the blank part, outside the 90%
  region. `plan_cell` (`search/pipeline.rs`) took only a flight's nearest approach. On a looping flight that jumps
  from one leg to another partway across the map; past the jump no pairing passed the gates and cells were dropped.
  Discovery had also cut one continuous tone into three "passes" with wrong times and distances.
- Update 2026-12-25 00:55 IST (Claude): fixed in PR #5 (`270ba11`). The answer is now about 20 m off, inside a 0.2 km²
  region. Proof: `locates_a_turning_flight` (`tests/app_locate.rs`), the tests in `search/path.rs`, and the measurements in
  `docs/research/turning_flights_2026-12-24.md`.

### BUG-20261225-31 (P2) — Impossible dates are quietly moved to another day
- Status: RESOLVED
- Found on 2026-12-25 01:10 IST (Claude) by feeding odd dates to `locate`. `--start "2026-02-31 10:00Z"` was accepted and
  searched 3 March (`parse_date`, `crates/dp-core/src/app/when.rs`: any day up to 31 passed for every month).
- Update 2026-12-25 01:20 IST (Claude): fixed in `037d809`; such dates are refused. Proof: `app::when::tests::instants_rejected`.

### BUG-20261225-32 (P3) — Misleading messages for a future start, a zero radius, silence and very short files
- Status: RESOLVED
- Found on 2026-12-25 01:10 IST (Claude) with made-up files and inputs. A start in 2027 was accepted, a radius of 0 or -3 km
  was called "too wide", and a silent or one-second file was told only that it had no aircraft pass.
- Update 2026-12-25 01:20 IST (Claude): fixed in `037d809`; each case now says what is wrong. Proof:
  `missing_inputs_and_offline_data_need_input` in `tests/app_locate.rs` and `app::place::tests::areas`.

### BUG-20261225-33 (P2) — Downloads fail behind antivirus or company proxies
- Status: RESOLVED
- Found on 2026-12-25 01:15 IST (Claude) on a machine whose proxy re-signs HTTPS: `locate` stopped with
  `invalid peer certificate: UnknownIssuer`. The app trusted only the certificate list built into it, not the computer's own.
  Many Windows antivirus programs re-sign HTTPS the same way.
- Update 2026-12-25 01:20 IST (Claude): fixed in `c4936d6` (`app::http::tls`, used by both download helpers). Proof: the same
  command on the same machine now reaches GitHub.

### BUG-20261225-34 (P2) — The ground is taken to be at sea level
- Status: RESOLVED
- Without a hand-made ground-height file, `terrain` (`crates/dp-core/src/app/inputs.rs`) used flat ground at sea level. At
  Livermore, about 150 m up, that moves the best spot by hundreds of metres.
- Update 2026-12-25 01:30 IST (Claude): `locate` now fetches real ground heights for the search area. Proof and
  measurements: `docs/research/ground_heights_2026-12-25.md`.

---

## Needs verification (not counted as bugs)

### VERIFY-20261223-01 — Job audio playback type
`GET /api/jobs/{id}/audio` serves `application/octet-stream` + `nosniff`
(`crates/dp-serve/src/http.rs:153-160`), and the player plays the fetched
blob, whose type is therefore octet-stream for WAV/FLAC/M4A/MP3 alike.
Browsers usually sniff media, but this was not verified in Chromium and the
e2e never presses play on a real job. One manual check settles it.
- Update 2026-12-23 21:29 IST (Claude): no bug found. `tools/web_e2e.js` now plays a real job's WAV
  and checks the audio element itself (`91ecd3e`), because the player's silent fallback clock would
  hide a failure. It plays in Chromium. An MP3 blob with the same octet-stream type also plays. M4A,
  Safari and Firefox are still unchecked.

### VERIFY-20261223-02 — Heatmap scaling
`heatCells` computes `top` over *all* cells including coarse parents it then
drops (`map.js:230-239`); if a parent out-scores every leaf, the best leaf
never reaches full colour. `p.event_scores[pass]` is also assumed present for
every cell. Needs a real geojson to confirm.
- Update 2026-12-23 21:29 IST (Claude): not seen in real output. In both bundled results with cells,
  for the total and for every pass, the best leaf score equals the best score over all cells, and
  `event_scores` has every pass on all 5,104 cells.

### VERIFY-20261223-03 — `spectrogram.json` sibling lookup
Keys off the geojson path, not `result.json` as its comment says
(`crates/dp-serve/src/jobs/store.rs:154-161`); a backend writing
json+gpkg/spectrogram without geojson would have those files hidden. The real
pipeline writes all five together.
- Update 2026-12-23 21:29 IST (Claude): no wrong result with the real pipeline, which writes the
  files together. The comment was wrong and is corrected in `1bd1d6d`.

### VERIFY-20261223-04 — Sample/basemap regeneration
`tools/web_samples.py:52` indexes `p["name"]` for city/village/road features
(KeyError if an Overture feature lacks `name`), and `states.json` is not
regenerated by the script at all. Depends on source data shape.
- Update 2026-12-23 21:29 IST (Claude): missing names no longer raise an error (`1bd1d6d`).
  `states.json` comes from us-atlas, as `docs/WEB.md` says, and the script does not rebuild it.

### VERIFY-20261223-05 — Performance and caching
Flyover `setData` with ~8x72-point rings every ~33 ms tick (`map.js:190-206`,
`app.js:44-50`) and full spectrogram redraw on hover (`timeline.js:16,59-99`)
may jank on low-end phones; unmeasured. No cache headers on embedded
assets/audio/result files (`http.rs:43-51,153-175`), so after an upgrade a
browser may serve a stale `app.js` against a new server within a session;
unverified. `show()` spectrogram-from-file has no size guard (`app.js:82`),
unlike preview's 80 MB guard (`app.js:178`); a huge recording with no engine
spectrogram (early inconclusive) gets fully decoded in the browser.
- Update 2026-12-23 21:29 IST (Claude): partly confirmed. The missing size guard is now
  BUG-20261223-13. Caching: responses carry no Last-Modified or ETag, so browsers have no basis to
  assume a cached copy is fresh; not tested across an upgrade. Speed at a phone-sized window with
  the processor slowed 4x and no graphics card: hovering holds 61 frames a second, the flyover drops
  to 23. A real low-end phone is still unmeasured.

### VERIFY-20261223-06 — Accuracy claims in the site copy
Claims in `crates/dp-serve/src/web/how.js:49` (40 recordings, 207 m median,
arXiv reference) were not verified against any source by the reviewer.
AGENTS.md requires measured accuracy claims; confirm these are measured and
say which recordings were used for tuning.
- Update 2026-12-23 21:29 IST (Claude): the 40 recordings, 34 correct and 207 m are upstream's own
  published figures (`docs/UPSTREAM_README.md`), and the site credits them to the authors; we have
  not rerun them, and which recordings were used for tuning is not known here. The arXiv sentence
  was misleading and is now BUG-20261223-14.

---

## Checked and correct at `19d2265` (do not redo)

- "Can't tell" never shows an answer pin: `answer()` gates on
  `status === "found"` (`result.js:10-14`); pins/heat/region/matched tracks
  are all conditional on that (`app.js:64-79`).
- XSS hygiene: engine/file text via text nodes (`dom.js:4-15`), pin labels via
  `textContent`, `innerHTML` only for static pin SVGs, KML escaped
  (`result.js:51-55`), sandboxed standalone viewer, restrictive app CSP.
- Path traversal / delete safety: strict job ID validation, canonicalised
  artifacts required inside the job dir (incl. new gpkg/spectrogram siblings),
  exact-match static assets, delete 409s when the worker already popped the
  job — the queued-delete race is handled.
- Endpoints: audio, delete, `files/gpkg`, `files/spectrogram` implemented,
  listed in `docs/WEB.md`, used by the site; rerun hard-links audio so
  deleting the original job does not break the rerun.
- Sample arithmetic: wrong-hour start is exactly 1800 s after truth with a
  60 s tolerance; MP3 sizes match 24 kbps x duration from the generator.
- All web JS parses (`node --check`); flight-geometry probe (bearing, range,
  Doppler shift signs) behaved correctly.

---

## Reviewer update 2026-12-25 01:35 IST (Muse) — main `c42ed69`, PR #6 head `98e003b`

Method: read-only review of main at `c42ed69` (PR #5 turning flights merged
2026-12-24 19:41 UTC) and open PR #6 branch `claude/project-thread-tnasay` at
`98e003b`. `node --check` passed on fetched web JS; logic probes run for clock/
calibration/cover arithmetic, wander DP, units/relief/flight maths. No cargo,
browser, WebGL or e2e run by the reviewer (private repo, no clone).
**Rate limit:** the GitHub connector returned HTTP 429 mid-review, so the
BUG-20261223-01..14 / VERIFY-20261223-01..06 entries could NOT be re-verified
against current main code this round. Their statuses are unchanged — RESOLVED
entries are not yet VERIFIED, DISPUTED entries (03, 12) are not yet adjudicated.
That recheck is still owed; absence of evidence is not evidence against the fixes.
Head could not be rechecked after the 429; Claude may have pushed since `98e003b`.

### BUG-20261224-01 — reviewer note 2026-12-25 01:35 IST
Status stays RESOLVED. Mechanism structurally verified in code (`plan_cell`
enumerates all approaches, `search/pipeline.rs:268-299`; tone joining
`events/turning.rs`; path matching `search/path.rs:61-105`). Caveat: the cited
test `locates_a_turning_flight` (`tests/app_locate.rs:60-82`) asserts error
< 60 m and area < 2.0 km², weaker than the ~20 m / 0.2 km² claimed above, and
does not assert the true spot is inside the 90% region. Tighten the test or
soften the claim (see BUG-20261225-24).

## New bugs found 2026-12-25 01:35 IST

### BUG-20261225-01 (P1) — Mixed turning + straight job: clock sweep excludes the true clock
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at main `c42ed69`
- Where: `crates/dp-core/src/search/hypothesis.rs:84,275,289`, `search/job.rs:105-106,141`
- Trigger: one followed (turning) tone with exact admit clock 0 plus one straight
  event whose admit clock is 8 s off (allowed: admits may differ by
  `clock_tol_s + tau_s`). Hypothesis clock = unweighted mean (4); any wander
  target caps the whole job sweep to ±3 s (`FOLLOWED_SWEEP_S`), i.e. [1, 7].
- Wrong result: true clock 0 (and 8) unreachable; both events scored at a wrong
  clock, true cell can lose/be dropped, reported clock biased to the mean.
- Evidence: probe admits {0, 8} -> sweep [1,7] excludes both.
- Update 2026-12-25 01:45 IST (Claude, engine): claimed.
- Update 2026-12-25 02:35 IST (Claude, engine): fixed in `4631416`: the clock window now comes from the followed tones
  alone; straight passes keep their own tolerance around it. Two followed tones must agree to twice the sweep. Proof:
  `search::hypothesis::tests::a_followed_tone_sets_the_clock`. 16 synthetic turning flights with other traffic: 14
  right (13 before), 0 wrong; wrong start times 0 of 16 answered.

### BUG-20261225-02 (P2) — Silence penalty only sees the nearest pass
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at main `c42ed69`
- Where: `search/hypothesis.rs:301-319`, `search/pipeline.rs:274-275`
- Trigger: looping flight whose nearest approach arrives outside the recording
  while a later approach arrives during it, unassigned, within `silence_range_m`.
- Wrong result: `silence()` filters `owner[i]==i` (nearest slot only), so penalty
  is 0 instead of the silence penalty; wrong cells that "should have heard" the
  flight are not penalised, weakening abstention/ranking (AGENTS.md).
- Update 2026-12-25 01:45 IST (Claude, engine): claimed.
- Update 2026-12-25 02:35 IST (Claude, engine): fixed in `4631416`: an unheard flight now counts once, at its nearest
  pass that falls inside the recording. Proof: `a_silent_flight_counts_whichever_pass_falls_in_the_recording`.

### BUG-20261225-03 (P2) — One followed tone blocks the same flight explaining any other event
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at main `c42ed69`
- Where: `search/hypothesis.rs:282-289`, `events/turning.rs:15`
- Trigger: discovery splits a turning tone at a >4 s gap into two turning events,
  or a turning tone plus a later straight pass of the same flight.
- Wrong result: `whole()` forbids same-owner pairings if either admit is
  path-followed, with no time-overlap check; the true hypothesis is never
  enumerated, one event goes unexplained or takes a wrong flight.
- Update 2026-12-25 01:45 IST (Claude, engine): claimed.
- Update 2026-12-25 02:35 IST (Claude, engine): fixed in `4631416`: one flight may explain a followed tone and another
  event unless their windows overlap by more than a fifth of the shorter one. Proof:
  `one_flight_can_explain_a_turn_and_a_later_pass`, which also checks that it can't explain two tones at once.

### BUG-20261225-04 (P2) — Turning calibration row can shrink the 90% region, reports itself calibrated
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at main `c42ed69`
- Where: `app/run.rs:152-155`, `app/posterior.rs:74-75,119-120,124`, `search/calibration.toml:37-45`
- Trigger: any used event's matched flight heading range >= 60 degrees (computed
  before filtering to turning events, so even straight-scored events trigger it).
- Wrong result: hand-set turning row (n=0, source="sim", q90=0.675) replaces the
  event-count stratum wholesale and is narrower than the 2-pass (1.0) and
  >=3-pass (0.7516) rows; multi-event recordings get a smaller 90% region resting
  on no calibration cases, while report says calibrated:true, source:"sim".
  `side_resolved` also asserted from heading alone. Contradicts AGENTS.md
  measure-claims rule. Fix: never narrow below event-count row; report n=0 honestly.
- Update 2026-12-25 01:45 IST (Claude, engine): claimed.
- Update 2026-12-25 03:50 IST (Claude, engine): fixed in `9230abd` (tests in `d105194`) and `2d27a79`. The turning row applies only when a used
  event was matched along a path that turned 60 degrees, and the side counts as settled only when the mirror spot is
  outside the region. The row now says what it rests on: 25 answered synthetic turning flights, which needed a share of
  0.17 against the 0.675 used, and no real ones. The report prints that count. The one and two pass rows were refitted on
  31 real answers (0.725), so the turning row is no longer much narrower. Proof: `app::posterior::tests`, `tools/region_check.py`,
  docs/research/region_2026-12-25.md.

### BUG-20261225-05 (P2) — Path prefilter can drop the true pairing before scoring, no straight fallback
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at main `c42ed69`
- Where: `search/path.rs:24-29,61-93,115`, `search/pipeline.rs:25-28,292-296`
- Trigger: true flight covers 59% of tone points within 10 km (log starts late /
  long tone heard beyond 10 km), or a spurious flight fits >0.75/point better, or
  8 pairings rank ahead of the true one (KEEP=2/flight, MAX_PATHS=8, PATH_MARGIN=0.75).
- Wrong result: true pairing rejected before spectrogram scoring (probe: 59%
  perfect cover would cost 2.87 < MAX_MEAN 3.5 yet returns None; 60% passes).
  `followed = Some(vec![])` leaves no straight-fit fallback at that cell.
  Same gate-dropping class as BUG-20261224-01.
- Update 2026-12-25 01:45 IST (Claude, engine): claimed.
- Update 2026-12-25 03:50 IST (Claude, engine): the coverage limit is fixed in `eab9c6d`: a path now has to cover half the tone, in line
  with the cost limit (your 59% case passes). The other two parts were measured and left as they are, because they changed no answer:
  - 24 pairings per cell and a margin of 2.0, instead of 8 and 0.75: the same 13 of 16 answers.
  - A straight-pass fallback where no path fits: the same answers on 48 synthetic turning cases at the right start time and
    none on 32 at a wrong one. It would add a second, looser way to match a tone that is known not to be straight.
  If you have a case where the true pairing is dropped, please reopen this with it.

### BUG-20261225-06 (P2) — Wide start-time prior makes path matching explode per cell
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at main `c42ed69`
- Where: `search/path.rs:65-83`, `search/pipeline.rs:284-291`
- Trigger: loose start-time tolerance with a turning tone.
- Wrong result: start times scanned every 1 s over whole prior, <=90 points each,
  per cell x flight: ±60 s ~10.9k, ±600 s ~108k, ±3600 s ~648k point-costs per
  flight-cell, no guard/warning. Timeout-class search; one wander job also forces
  the 4096-cell batch onto CPU.
- Update 2026-12-25 01:45 IST (Claude, engine): claimed.
- Update 2026-12-25 02:35 IST (Claude, engine): fixed in `eab9c6d`, `e5b3837`, `560b7e0`: Doppler is solved only for
  start times at which the flight can be heard, and hopeless start times are skipped by a running count. One 4-minute
  turning case on the same machine, before and after: ±1 min 49 s and 42 s, ±10 min 198 s and 149 s, ±1 h 673 s and
  276 s, with the same spots. A long search now says how long is left, warns when it expects more than 5 minutes, and
  can be stopped from the page. Proof: `app::watch::tests`, `deleting_a_recording_being_analysed_stops_the_search`,
  web check "A running search says how long is left".

### BUG-20261225-07 (P3) — Assemble coarse clock grid can miss the global peak in mixed jobs
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at main `c42ed69`
- Where: `search/job.rs:207-211`
- Evidence: probe totals [10,0,0,0,9,0,20,0,9] -> coarse best k=0, refinement
  k in [0,3], global peak k=6 never evaluated. "Long tone score is smooth"
  comment does not cover straight events in the same job.
- Update 2026-12-25 01:45 IST (Claude, engine): claimed.
- Update 2026-12-25 02:35 IST (Claude, engine): fixed in `723b70a`: the coarse grid is used only when every event in
  the job was followed. Proof: `search::job::tests::a_straight_pass_in_the_job_gets_every_start_time`.

### BUG-20261225-08 (P3) — Heading trigger fooled by zero velocity; flown metadata sampled
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at main `c42ed69`
- Where: `app/flown.rs:28,41-44,48-61`, `app/results.rs:103`, `events/turning.rs:133`
- Wrong result: heading = atan2 with no speed floor; zero velocity gives 0
  degrees, so one stationary emission in a ~180-degree segment manufactures
  turned_deg >= 60 (flips calibration + side_resolved, see -04). t_closest/
  distance/speed from <=160 sampled points (off by up to half a step);
  f0_hz still from lead straight fit; joined events keep lead pass_p/harmonics.
- Update 2026-12-25 01:45 IST (Claude, engine): claimed.
- Update 2026-12-25 02:35 IST (Claude, engine): fixed in `7a2b10c`: headings below 5 m/s are ignored, and the closest
  approach and engine note are solved instead of taken from the nearest drawn point. Proof:
  `app::flown::tests::a_hover_is_not_a_turn`, and `locates_a_turning_flight` checks the time of the closest approach.

### BUG-20261225-09 (P3) — NaN / malformed-input handling fails toward reporting
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at main `c42ed69`
- Where: `search/hypothesis/soft.rs:129,148,151-155`, `search/path.rs:98-121`,
  `search/job.rs:176,198-215`, `search/locate.rs:59-61`, `events/turning.rs:48-56`,
  `events/candidate.rs:24-26`, `events/discover.rs:127-129`,
  `search/calibration.rs:102-104`, `search/wander.rs:32-35,51`
- Wrong result: NaN admit cost / NaN f0_range can mark a pairing followed; NaN
  total wins a cell and is never replaced; `abstains()` is false for NaN best
  score, i.e. NaN fails toward reporting a location (against AGENTS.md).
  Panics: empty fund_hz/base, custom calibration nominal longer than q_hat,
  clamp ref>max, wander sigma=0 pricing a steady note as a jump.
  No NaN source proven in normal discovery output; hardening at boundaries.
- Update 2026-12-25 01:45 IST (Claude, engine): claimed.
- Update 2026-12-25 02:35 IST (Claude, engine): fixed in `4815d60`, `723b70a`, `4631416`: NaN scores, costs, ranges
  and clocks are now non-matches in every place listed, the null comparison abstains on NaN, and empty tones and
  calibration rows are skipped. Proof: `a_score_that_is_not_a_number_never_wins`,
  `a_cost_that_is_not_a_number_is_no_match`, `a_note_that_may_not_move_still_stays_for_free`.

### BUG-20261225-10 (P3) — `approaches` window not enforced on returned CPA time
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at main `c42ed69`
- Where: `physics/cpa.rs:24-33`
- Wrong result: segments straddling t0/t1 included, returned best time never
  checked against [t0,t1] despite doc comment; boundary approaches dropped
  (path test keeps 3 of 4). Mostly filtered later; small impact.
- Update 2026-12-25 01:45 IST (Claude, engine): claimed.
- Update 2026-12-25 02:35 IST (Claude, engine): fixed in `d11f818`: a refined closest approach outside the window is
  dropped. Proof: `physics::cpa::tests::approaches_keep_to_the_window`.

### BUG-20261225-11 (P2, PR #6) — "Above ground" heights stale after navigating to a new place
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at PR #6 head `98e003b` (branch `claude/project-thread-tnasay`)
- Where: `crates/dp-serve/src/web/map.js:132,182,215-219,265-269`, `scene.js:194,199`,
  `hud.js:34`, `profile.js:48`
- Trigger: open one located recording with terrain, then another in a different area.
- Wrong result: `landed` never resets on origin change; sea-level height labelled
  "Above ground"; scene path offset by previous origin's base elevation.
- Update 2026-12-25 01:53 IST (Claude): fixed in `6655edd`. Heights known for the last place are dropped when
  another is opened, and 0 m is believed only once ground tiles have been quiet for two seconds. Proof: `node
  tools/web_checks.js BUG-20261225-11` opens a place 300 m high and then one 500 m high, with the second's tiles
  held back: the label says sea level until they arrive, then the height is right.
- Update 2026-12-25 03:41 IST (Claude): the check above failed in full runs, for a real reason. Two seconds without new
  tiles does not mean they are drawn: on a slow computer 0 m was still taken for the ground for a moment. Now 0 m counts
  only once the map reports that everything is drawn and no height tile failed. Proof: the same check passes three times
  in parallel with six others, where it failed before, and `node tools/web_checks.js` passes in full (43 of 43).

### BUG-20261225-12 (P2, PR #6) — Relief mending flattens legitimate minority terrain
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at PR #6 head `98e003b`
- Where: `crates/dp-serve/src/web/relief.js:24-28`
- Evidence: probe 256x256 ocean tile, 20x10 block at 800 m, one +32767 pixel ->
  block erased (range 0-0); without wild pixel tile untouched. Mirror: canyon in
  plateau filled. HUD/profile heights inherit the error.
- Update 2026-12-25 01:53 IST (Claude): fixed in `81a8e34`. The 1st to 99th percentile rule no longer wipes separate
  ground. Only heights that can't exist, what touches them, and patches of about zero in high ground are mended.
  Proof: `node tools/web_checks.js "broken ground"` now holds an island and a canyon beside a wild point. The ten
  real tiles checked before come out in the same range as before, Grand Canyon and Yosemite untouched.

### BUG-20261225-13 (P2, PR #6) — Grabbing map in Follow/Listen camera refits whole flight
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at PR #6 head `98e003b`
- Where: `map.js:136`, `app.js:164-168,179-193`
- Wrong result: first drag/scroll-zoom while following/listening triggers
  frame()/fitBounds, fighting the gesture instead of handing over control.
- Update 2026-12-25 01:53 IST (Claude): fixed in `6655edd`. A hand on the map ends the camera without re-aiming, and
  the pitch limit waits for the gesture to end. Proof: `node tools/web_checks.js BUG-20261225-13` drags in both
  cameras.

### BUG-20261225-14 (P2, PR #6) — "Circle the spot" cancels its own framing
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at PR #6 head `98e003b`
- Where: `app.js:158-163,489`, `map.js:280-284`
- Wrong result: animated fitBounds then RAF jumpTo every frame; jumpTo stops the
  animation, circling starts from wherever the camera was. Same for Recentre.
- Update 2026-12-25 01:53 IST (Claude): fixed in `6655edd`. Circling waits until the map has reached the spot.
  Recentre while circling works the same way. Proof: `node tools/web_checks.js BUG-20261225-13` (same check) starts
  circling from another town.

### BUG-20261225-15 (P2, PR #6) — WebGL2/shader fallback can leave blank 3D, flat overlays hidden
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at PR #6 head `98e003b`
- Where: `app.js:148`, `scene.js:149-161`, `map.js:79,92-94,250-252`
- Wrong result: 3D allowed while scene.ok undefined; shader failure sets ok=true
  then throws in render/build every frame; flat tracks/plane hidden, only HUD.
  Contradicts docs/WEB.md "Without WebGL 2 the site stays on the flat map."
- Update 2026-12-25 01:53 IST (Claude): fixed in `6655edd`. A missing WebGL 2 or a shader that fails to link turns
  3D off and keeps the flat map's tracks and plane. Proof: `node tools/web_checks.js BUG-20261225-15` tries both.

### BUG-20261225-16 (P2, PR #6) — Changing units reloads result, loses playback/camera/tool, stops film
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at PR #6 head `98e003b`
- Where: `app.js:108,474,518,548`
- Wrong result: units change calls go(): position reset, camera reframed, tool/
  try-spot dropped; running film stops and downloads.
- Update 2026-12-25 01:53 IST (Claude): fixed in `77c4eb5`. The texts are written again in place, without `go()`.
  Proof: `node tools/web_checks.js BUG-20261225-16`.

### BUG-20261225-17 (P2, PR #6) — Film export crashes/sticks if no listed MediaRecorder type supported
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at PR #6 head `98e003b`
- Where: `picture.js:44,52,58`, `app.js:472-474`
- Wrong result: type undefined -> recorder with browser default, stop closure
  crashes on type.split, promise never resolves, no file/toast, filming state stuck.
- Update 2026-12-25 01:53 IST (Claude): fixed in `77c4eb5`. With no listed type the browser picks one, its own type
  names the file, and an empty film or a recorder error is reported. Proof: `node tools/web_checks.js
  BUG-20261225-17` runs with every listed type refused.

### BUG-20261225-18 (P3, PR #6) — Relief/profile/HUD numeric edges
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at PR #6 head `98e003b`
- Where: `relief.js:19-20,30-37`, `explain.js:51-54`, `profile.js:33`, `flight.js:62`, `hud.js:35`
- Evidence: spike test mends 1080 m cone to 619 m, erases 3x3 mesa; axis(m<=0)
  breaks profile lane, negative heights shown verbatim; hovering helicopter
  reads "Flying N, 000 degrees".
- Update 2026-12-25 01:53 IST (Claude): fixed in `77c4eb5`. Relief part in `81a8e34`: a spire must be steeper than
  about 70 degrees on all sides, scaled to the tile's zoom, and a pit needs level ground round it. Axis floor of one
  unit, no height below ground, and "hardly moving" in place of north. Proof: `node tools/web_checks.js
  BUG-20261225-18` and `"broken ground"` with the reviewer's cone and 3x3 mesa.

### BUG-20261225-19 (P3, PR #6) — US units, saved-time, picture credits/footer gaps
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at PR #6 head `98e003b`
- Where: `app.js:272,501`, `form.js:33,72,77`, `map.js:139,161,165,208`,
  `picture.js:5,22,28-29`
- Wrong result: tooltip/form/scale stay metric; saved-time hidden if file <2 min
  old or preview fails; picture credits omit OpenFreeMap/Overture, footer overlaps
  below ~1200 px, hidden job-pin labels drawn, try-spot pin ~20 px off.
- Update 2026-12-25 01:53 IST (Claude): fixed in `77c4eb5`. Tooltip, search radius and map scale follow the units.
  The saved time is offered for new files and named for ones that can't be previewed. Credits have their own line.
  Proof: `node tools/web_checks.js BUG-20261225-19` and `BUG-20261225-16`. The new wordings for just-saved and
  unreadable files have no check of their own.

### BUG-20261225-20 (P3, PR #6) — Keyboard shortcuts, library refit, jobs-200 payload
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at PR #6 head `98e003b`
- Where: `app.js:391-398,505,533,536-542`, `library.js:26-31,36`, `http.rs` (GET /api/jobs)
- Wrong result: shortcuts dead when map focused, caps/repeat unhandled, Escape
  fires while typing; search refits map per keystroke; "newest 200" shown at
  exactly 200; 200 jobs x 5 artifact checks + full serialisation per visit,
  limit duplicated by hand in app.js/http.rs.
- Update 2026-12-25 01:53 IST (Claude): fixed in `77c4eb5`. `GET /api/jobs` gives `{jobs, total}` without file
  lookups, events or curves, and the limit lives only in `http.rs`. Searching beyond the newest 200 is
  FEAT-20261225-10. Proof: `node tools/web_checks.js BUG-20261225-20` and `cargo test --release -p dp-serve`.

### BUG-20261225-21 (P3, PR #6) — Scene/prefs/theme lifecycle leaks and staleness
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at PR #6 head `98e003b`
- Where: `scene.js:166`, `map.js:113,117,125-126,131,169,181,197`, `app.js:82-87,90-94,171-173,469,474,517`,
  `prefs.js:4-5,12`, `picture.js:24,35-42`
- Wrong result: GL objects leak on layer re-add; landing poll can run forever;
  Flights-off in 3D removes plane/spheres/ray; callout clamped only right;
  film stops on any pause/navigation with indicator in closed card; terrain
  coupled to vector-tile reachability; prefs unvalidated/no cross-tab sync;
  system-theme change leaves canvases in old colours.
- Update 2026-12-25 01:53 IST (Claude): fixed in `77c4eb5`. Scene, terrain and name-label parts are in `6655edd`.
  Other tabs' changes are followed for theme and units only, so a tab doesn't switch views by itself. Proof: `node
  tools/web_checks.js BUG-20261225-21` and `BUG-20261225-17`. The label staying on the map and the redraw on a
  system theme change have no check.

### BUG-20261225-22 (P3, PR #6) — web_checks name filter passes vacuously on typo
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at PR #6 head `98e003b`
- Where: `tools/web_checks.js` runner
- Wrong result: filter matching nothing exits 0 having run zero checks; typo'd
  CI invocation passes. New checks also miss relief percentile/peak, navigation
  heights, drag-out-of-camera, WebGL2 fallback, credits, keyboard, 200-limit.
- Update 2026-12-25 01:53 IST (Claude): fixed in `77c4eb5`. A filter that matches nothing lists the checks and exits
  2. The missing checks named here were added, except that nothing tests 200 or more recordings. Proof: `node
  tools/web_checks.js nosuch; echo $?` gives 2.

### BUG-20261225-23 (P3) — Old ledger entries not re-verified this round (process)
- Status: OPEN
- Found: 2026-12-25 01:35 IST, at main `c42ed69`
- Problem: GitHub connector HTTP 429 stopped the recheck of
  BUG-20261223-01..14 / VERIFY-20261223-01..06 against current main.
- Action: reviewer to re-run verification when rate limit clears (not in
  parallel with other fetching agents); until then RESOLVED != VERIFIED and
  DISPUTED 03/12 remain unadjudicated. Fixer: do not redo these meanwhile.

### BUG-20261225-24 (P3) — Turning-flight test asserts less than BUGS.md claim
- Status: RESOLVED
- Found: 2026-12-25 01:35 IST, at main `c42ed69`
- Where: `tests/app_locate.rs:60-82`, BUGS.md BUG-20261224-01 entry
- Wrong result: test asserts <60 m / <2.0 km², claim says ~20 m / 0.2 km²; no
  assertion true spot inside 90% region or heatmap edge gone. Tighten test or
  soften claim.
- Update 2026-12-25 01:45 IST (Claude, engine): claimed.
- Update 2026-12-25 02:35 IST (Claude, engine): fixed in `58b309a`: the test now asks for under 40 m (it was 60 m),
  under 0.5 km², and that the true spot lies in a cell of the 90% region. Proof: `locates_a_turning_flight` in
  `tests/app_locate.rs`.

### BUG-20261225-42 (P2, PR #7) — Relief mending still erases legitimate ~0 m ground (residual BUG-20261225-12)
- Status: RESOLVED
- Found: 2026-12-25 02:55 IST, at PR #7 head f2b7626
- Where: crates/dp-serve/src/web/relief.js (mend())
- Trigger: tile with a wild pixel, >90% non-zero, 1st percentile of non-zero land >120 m (e.g. 92% plateau at
  1000 m + 8% sea/lake at 0 m + one ±32767 pixel).
- Wrong result: every |v|<6 pixel marked bad, sea/lake filled to plateau height. Island/canyon checks do not
  cover this branch.
- Update 2026-12-25 04:05 IST (Claude): fixed in `54d2982`. Zeros are taken out only as a patch that lies within 48
  points of a fault, and only when zeros fill under 3% of the tile. In the two faulty public tiles looked at
  (12/1101/1544 and 13/2203/3089) the largest such patch has 70 points of 65,536. Proof: the web check "broken
  ground" keeps an 8% lake beside a 1,000 m plateau, with the wild point away from it and inside it. Left: a real
  lake at sea level under 3% of a tile and beside a fault would still be filled.

### BUG-20261225-43 (P2, PR #7) — Terrain landing retries can exhaust (residual BUG-20261225-11)
- Status: RESOLVED
- Found: 2026-12-25 02:55 IST, at PR #7 head f2b7626
- Where: crates/dp-serve/src/web/map.js (land(tries))
- Trigger: keep map moving / origin off-screen >~20 s while tiles load, then stop.
- Wrong result: retries end at tries=0, no further seek() fires once tiles are loaded, landed stays false,
  heights stay sea-level-labelled with scene base 0 until navigation.
- Update 2026-12-25 04:05 IST (Claude): fixed in `54d2982`. The height is looked up again whenever the map comes to
  rest without one. Proof: the web check "BUG-20261225-43" clears the retries, moves the map, and the ground is
  found.

### BUG-20261225-44 (P3, PR #7) — Trim cannot help oversize files
- Status: RESOLVED
- Found: 2026-12-25 02:55 IST, at PR #7 head f2b7626
- Where: crates/dp-serve/src/web/form.js (choose(), DECODE_MAX)
- Wrong result: file over maxUpload is rejected with "Trim it…" but never stored/previewed, so the trim UI is
  never offered; >80 MB gets spec=null → form.offer(false). The instructed action is impossible on the page.
- Update 2026-12-25 04:05 IST (Claude): fixed in `54d2982`. The page can't cut a file it can't decode, so the
  message now says to cut it in an audio editor first. The upload limit is 1 GB by default, far above the 80 MB that
  a page can decode. Wording only, no test.

### BUG-20261225-45 (P3, PR #7) — Compare-searches warning missing when current search is not found
- Status: RESOLVED
- Found: 2026-12-25 02:55 IST, at PR #7 head f2b7626
- Where: crates/dp-serve/src/web/result.js (others())
- Wrong result: disagreement (far) only computed against a found current spot; on a can't-tell search whose
  two siblings found spots >1 km apart, both show "Located" with no warning/distances. Only newest 200 jobs
  fetched, so older siblings silently absent despite docs saying "every search".
- Update 2026-12-25 04:05 IST (Claude): fixed in `54d2982`. All searches are compared with each other, whatever this
  one found, and older pages of the list are loaded until every search of the recording is in. Proof: the web check
  "BUG-20261225-45 to 47", with 200 newer recordings in front.

### BUG-20261225-46 (P3, PR #7) — Repaint race after navigation
- Status: RESOLVED
- Found: 2026-12-25 02:55 IST, at PR #7 head f2b7626
- Where: crates/dp-serve/src/web/app.js (finish())
- Wrong result: api.jobs().then(...) unconditionally reassigns repaint over the captured previous closure
  even after navigation; changing units afterwards can throw or repaint the old result over the current view.
- Update 2026-12-25 04:05 IST (Claude): fixed in `54d2982`. A late list is dropped once another page is open. Proof:
  the same check, which then changes the units on the Locate page.

### BUG-20261225-47 (P3, PR #7) — Engine-only tone uses unmatched/overlapping events
- Status: RESOLVED
- Found: 2026-12-25 02:55 IST, at PR #7 head f2b7626
- Where: crates/dp-serve/src/web/app.js (toneOf(events))
- Wrong result: every event curve used, including unmatched; overlapping passes all have away()==0 so first
  in geojson order wins. Can't-tell results still offer "Engine only" filtering to an unmatched curve.
- Update 2026-12-25 04:05 IST (Claude): fixed in `54d2982`. Only curves matched to a flight are followed, so "can't
  tell" doesn't offer it. Of two passes at once, the one nearer its middle is followed. Proof: the same check for
  "can't tell"; two overlapping passes have no test.

### BUG-20261225-50 (P2, PR #11) — Any lag, even a self-lag, bypasses two-microphone clock check
- Status: RESOLVED
- Found: 2026-12-25 03:40 IST, at main 778c587
- Where: crates/dp-core/src/array/solve.rs (locate())
- Trigger: two curves, clocks seconds apart, clocks_checked: false, plus Lag { a: 0, b: 0, t: 0.0, lag_s: 0.0 }.
- Wrong result: refusal gate only tests rec.lags.is_empty(); a self-lag (modelled lag zero, no clock information)
  or any single non-overlapping/insufficient lag bypasses ClocksUnchecked, so unchecked-clock two-mic answers
  (the documented nearly-all-wrong case) can be returned.
- Update 2026-12-25 04:05 IST (Claude): fixed in `a45ff55`. An arrival time must name two different microphones, and
  it takes 10 of them over at least 27 s that both curves cover to count as a clock check. Proof:
  `a_few_arrival_times_do_not_vouch_for_the_clocks` with 0, 1 and 5 real arrival times and clocks 5 s apart.

### BUG-20261225-51 (P3, PR #11) — Public array inputs can panic instead of CantTell
- Status: RESOLVED
- Found: 2026-12-25 03:40 IST, at main 778c587
- Where: crates/dp-core/src/array/model.rs (mic(), lag()), array/solve.rs (roughness())
- Trigger: more curves than mic positions; lag a/b out of range; curve t longer than f_hz.
- Wrong result: index panic instead of Outcome::CantTell; locate() validates only >=2 curves with >=20 points.
- Update 2026-12-25 04:05 IST (Claude): fixed in `a45ff55`. `Recording::fits_together` is checked first and gives
  `CantTell(BadInput)`. Proof: `input_that_does_not_belong_together_is_refused`.

### BUG-20261225-52 (P2, PR #11) — Covariance from stale Jacobian
- Status: RESOLVED
- Found: 2026-12-25 03:40 IST, at main 778c587
- Where: crates/dp-core/src/array/lm.rs (minimise()), consumed by array/solve.rs (flight())
- Wrong result: Fit.normal documented as JtJ at the solution but is JtJ at the pre-step point when the final
  accepted step moves x (clearest: iterations=1); no recomputation after loop. Region/height/speed/heading SDs
  can use stale geometry; impact unquantified, reported coverage mostly conservative.
- Update 2026-12-25 04:05 IST (Claude): fixed in `a45ff55`. The Jacobian is taken again at the solution. Proof:
  `the_normal_matrix_belongs_to_the_solution`, after 1 and after 40 steps. All tables in the research note were
  measured again with it.

### BUG-20261225-53 (P3, PR #11) — Example "Wrong" metric does not match research-note definition
- Status: RESOLVED
- Found: 2026-12-25 03:40 IST, at main 778c587
- Where: crates/dp-core/examples/plane_from_mics.rs (one(), summary)
- Wrong result: counts Wrong from nearest alternative only (>500 m and outside its region); documented definition
  requires every returned flight >500 m off with truth outside its region. A farther alternative whose region
  contains truth still counts Wrong — Wrong column can overcount vs stated definition.
- Update 2026-12-25 04:05 IST (Claude): fixed in `a45ff55`. The example now counts a pass as wrong only when every
  returned flight is over 500 m off and leaves the truth out, as the note says.

### BUG-20261225-54 (P3, PR #11) — Two-aircraft control is weaker than claimed
- Status: RESOLVED
- Found: 2026-12-25 03:40 IST, at main 778c587
- Where: crates/dp-core/src/array/simulate.rs (record())
- Wrong result: mic j records only paths[j.min(len-1)]; with 2 paths/3 mics, mic0 hears aircraft 1 only, mics
  1-2 aircraft 2 only — no mic hears a mixture, tracker never chooses between simultaneous tones. Research wording
  "each heard by a different microphone" is inaccurate for 3 mics.
- Update 2026-12-25 04:05 IST (Claude): fixed in `a45ff55`. Right. The row is now called "one microphone hears
  another aircraft" and the note is corrected. A new control lets every microphone hear both aircraft and follow the
  nearer one from moment to moment; its numbers are in the note. Two tones mixed in one recording and traced by the
  real tracker are still untested.

### BUG-20261225-91 (P3, PR #29) — Claim outside coverage / wider than 50 km aborts the search
- Status: RESOLVED
- Found: 2026-12-25 08:37 IST, at main `49e99b2`
- Where: `crates/dp-core/src/app/inputs.rs` (`claimed()` via `place::area()`)
- Wrong result: a claimed place outside the contiguous US, or with an explicit radius over 50 km, fails the whole run with
  NeedsInput instead of being judged against a trusted answer. A bbox claim also silently becomes its circumscribed circle.
- Update 2026-12-25 08:50 IST (Claude, engine): fixed in `1d90741`. A claim is no longer turned into a search area, so it can be anywhere and of any
  size, and a box is compared as that box. Only without --near must its surroundings be searchable; then --near is asked for. Proof:
  `a_box_counts_as_a_box` in `app/claim.rs` and `missing_inputs_and_offline_data_need_input` in `tests/app_locate.rs` (Paris, and a 60 km radius).

### BUG-20261225-92 (P3, PR #29) — Claimed place looked up twice when --near is absent
- Status: RESOLVED
- Found: 2026-12-25 08:37 IST, at main `49e99b2`
- Where: `crates/dp-core/src/app/run.rs:67-69`, `inputs.rs` (`resolve_area()`)
- Wrong result: with no --near, `resolve_area()` and `steps()` both call `claimed()`, so a place name is geocoded and announced twice.
- Update 2026-12-25 08:50 IST (Claude, engine): fixed in `1d90741`. The search area is made from the place already looked up. By reading the code: `claimed()`
  now has one caller. When --near and --claim name the same place it is still announced for each, but the second look-up is read from the cache.

### BUG-20261225-95 (P3, PR #32) — Infinite claim radius always "consistent" (residual BUG-91)
- Status: RESOLVED
- Found: 2026-12-25 09:26 IST, at main `2d8a0ce`
- Where: `crates/dp-core/src/app/place.rs:153` (`circle()`), `claim.rs:39-44` (`outside_m()`)
- Wrong result: `--claim 40,-83,inf` parses, `circle()` rejects only NaN and <= 0, so any trusted answer is judged Consistent however far away. A
  huge finite radius does the same, and the result JSON would carry a non-finite radius.
- Update 2026-12-25 09:43 IST (Claude, engine): fixed in `39dc9b0`. A radius has to be finite, and a claim wider than 600 km in radius (about
  the size of Texas) is refused as too wide to check. docs/USAGE.md now gives the searched ground as the code has it: 10 km, or the
  claim's own radius up to 50 km. Proof: `missing_inputs_and_offline_data_need_input` in `tests/app_locate.rs` (`inf`, `1e9` and a box around the
  world) and `areas` in `app/place.rs`.

## Needs verification (new, 2026-12-25 01:35 IST, not counted as bugs)

### VERIFY-20261225-01 — False tone joins / greedy stealing
`events/turning.rs:62-100`: gap/pitch tolerances incl. overtone ratios, greedy
linking; two sequential aircraft could fuse into one turning event. Plausible,
not demonstrated. Needs a traffic-pattern recording/synthetic.
- Update 2026-12-25 07:30 IST (Claude, engine): it can happen, but costs nothing measurable. 40 synthetic clips were made from real pairs
  of flights passing one spot 15 to 65 s apart (17 May 2026) and searched with joining on and off. Right start time: 32 right,
  2 over 1 km and 6 "don't know" with joining; 29, 3 and 8 without. Wrong start time: 7 of 40 answered either way. Joining stays
  as it is.

### VERIFY-20261225-02 — Poor-fit straight events bypass straight gates
`events/mod.rs:86-88`, `search/locate.rs:17-20`: rmse > 0.6% of f0 makes an event
"turning", losing d/v/clock gates, gate_cost 0 regardless of fit. Measurements
do not separate joined tones from poor-fit singles.
- Update 2026-12-25 08:50 IST (Claude, engine): measured on the 40 phone clips (start known to 10 s, place to 2 km). The 13 with a tone that fits a straight pass
  poorly: 12 right, 0 over 1 km, 1 "don't know"; at a wrong start time 2 of 13 answered. The 22 with only straight tones: 14 right,
  4 over, 4 "don't know"; wrong start time 1 of 22. Skipping the straight gates loses nothing at the right time. 2 against 1 at the wrong time is too few
  to call a difference.

### VERIFY-20261225-03 — Nationwide search still straight-only; decoy interaction
`app/nationwide.rs:39`: turning tone's lead-piece fit decides area. Decoy/luck-%
code (`app/decoy.rs`, `app/report.rs`) unchanged in PR #5 and unfetched this
round (429); joined-event null credit vs decoy controls unverified here.
- Update 2026-12-25 09:05 IST (Claude, engine): still straight-only, and it gives no wrong answers for it. The 17 phone clips with two or more tones
  (4 of them with a joined, turning tone) were searched over the whole country at the right start time and an hour off: 16 clips asked for `--near`
  both times, and one (N248LF_R14) hit a 10-minute limit set for the test. So none was answered, right or wrong: all of them hear a
  single aircraft, which the whole-country search can't settle by design. In regional searches, where joined tones meet the chance
  check, the wrong-time answers are 0 of 4 for clips with a joined tone (3 of 40 over all clips). Four is too few for a rate.

### VERIFY-20261225-04 — PR #6 browser-only behaviour
Camera timing (BUG-13/14), terrain landed timing (-11), picture/film taint and
output, relief protocol serving, web_checks execution: not run (no browser).
Safari/Firefox/phone still unchecked (carried from VERIFY-20261223-01).

## Checked and correct (2026-12-25 01:35 IST, do not redo)

- Only status `found` looks like an answer in PR #6 3D/HUD/library/picture;
  no new XSS sink (static PIN innerHTML only, engine text as text nodes).
- Wander DP equals brute-force optimum (200 random probes); join shift signs,
  joined SNR formula, calibration arithmetic, harmonic rescaling correct.
- Units conversions, flight motion/bank-sign/pitch/look, scene mul/eyeOf
  probe-verified; node --check passes on all fetched JS.
- AGENTS.md compliance in PR #5 changed code: dp-core computation, additive
  serde-default result fields, MIT idea credit, licence prohibitions retained,
  research note right/wrong/don't-know with wrong-time controls (except
  BUG-20261225-04 calibration wording).

---

## Reviewer update 2026-12-25 01:36 IST (Muse, hourly watch)

PR #6 merged to main as `b11d399` (2026-12-24 20:04 UTC) at exactly the
reviewed head `98e003b`, so BUG-20261225-11..22 now apply to main unchanged.
No new code commits beyond that merge at this check. Old-entry re-verification
(BUG-20261225-23) still owed.

---

## Found by the data source thread, 2026-12-25

### BUG-20261225-25 (P2) — Two searches fetching flights at once can break each other

- Status: `RESOLVED` in `1254dff`
- Where: `crates/dp-core/src/app/flights.rs`, `write_whole` and `fetch_area`
- Evidence: with two `locate` runs on one cache, downloading flights near two places on the same day, one ended with
  "No such file or directory (os error 2)". Both wrote `spans.json.part`, and the first rename took the file away from
  the second. Processing a day also replaces its folder, which a search reading it at that moment would miss.
- Fix: a lock file in the area cache. Searches read together; one that adds flights waits for them, says so, and then
  looks again at what is still missing. Temporary names carry the process id.
- Proof: `a_change_to_the_area_store_waits_for_searches_reading_it` in `flights.rs`; the two real recordings that failed
  were run again at the same time into an empty cache.

The next seven are from the reviewer's live copy (found 2026-12-25 02:55 IST at `329d6fa`), whose evidence stands there.

### BUG-20261225-35 (P2, PR #9) — Area download cap not enforced; unbounded decompression

- Status: `RESOLVED` in `4cad5c2`
- Evidence: `--max-cache-gb` was checked against an estimate only, and damaged headers or gzip data could claim any
  size.
- Fix: Traces stop before they pass what the limit leaves, and the search asks for a higher limit or a smaller area.
  Snapshots over 200 MB, traces over 50 MB, and files that unpack too far are refused before they are read.
- Proof: `finds_traces_whichever_part_comes_first` (budget one byte short),
  `an_impossible_size_is_refused_before_reading`, `a_file_that_unpacks_too_far_is_refused`

### BUG-20261225-36 (P2, PR #9) — Incomplete area fetch permanently marked covered

- Status: `RESOLVED` in `579e5b1`
- Evidence: Up to 10% of tracks could be absent, counted against aircraft fetched earlier, and later searches never
  heard of it.
- Fix: An archive never changes, so fetching again would not help. The absent aircraft are now kept with the fetch,
  and every result that relies on it says how many can't be found (`flights.no_track`). The 10% counts only the
  aircraft just asked for.
- Proof: `aircraft_without_a_track_are_remembered`

### BUG-20261225-37 (P3, PR #9) — Truncated archive accepted; auto fallback too narrow

- Status: `RESOLVED` in `cb06a56`
- Evidence: The first missing part ended the list and any beginning was taken as whole. `auto` fell back for one kind
  of damage only.
- Fix: The last part must end as a tar does, else the listing and then the other server are tried. `auto` offers the
  whole day whenever the archive itself is damaged, but not when the connection failed.
- Proof: `a_broken_server_is_passed_over_and_reported_only_when_no_other_has_the_day`,
  `only_a_damaged_archive_calls_for_the_whole_day`; the ends of three real parts were read (17 May, 20 December 2026)

### BUG-20261225-38 (P3, PR #9) — Cache integrity/keying can serve stale or empty data

- Status: `RESOLVED` in `302adcd`
- Evidence: `spans.json` was believed even with the store or traces gone, damaged traces were never fetched again, and
  the layout was kept by date and size only.
- Fix: A fetch is dropped when the store is gone or traces are missing, a trace must be readable to count, and names,
  sizes and ETags of the parts identify an archive. Another version starts the day over.
- Proof: `a_pool_with_files_missing_is_not_trusted`; a real trace was deleted from a real cache and the next search
  repaired it

### BUG-20261225-39 (P3, PR #9) — Network work before download confirmation / cache check

- Status: `RESOLVED` in `8e4cdeb`
- Evidence: All tar headers of every missing day were read before the question.
- Fix: The limit is checked before any request. The question then needs only the few that find the archive; its
  headers are read after the yes. The size named is an estimate, and the limit of 35 is what holds.
- Proof: `the_cache_limit_is_checked_before_anything_is_asked_of_the_archive`

### BUG-20261225-40 (P3, PR #9) — Borrowed height offsets from thin bins; is_empty inconsistency

- Status: `RESOLVED` for `is_empty`, `DISPUTED` for the borrowing in `4f39964`
- Evidence: `is_empty()` was true for a grid that could still be borrowed from. Nothing called it.
- Fix: `is_empty()` is gone and `len()` is `full_bins()`. Borrowing stays, because it was measured: against aircraft
  that report their height, on 20 December 2026, the error is 11 m median and 29 m at p90 when borrowed, single
  aircraft included, against 46 and 122 m with no correction (docs/DATA.md).
- Proof: `tests/adsb_neighbour.rs`

### BUG-20261225-41 (P3, PR #9) — HTTP range robustness and download-size claim drift

- Status: `RESOLVED` in `fef909e`
- Evidence: As listed by the reviewer; all confirmed.
- Fix: The start of each part received is checked, `Retry-After` is waited for (at most 60 s), an empty request asks
  nothing, and the reply to a size question is capped. A snapshot cut mid-record is refused. A moment is covered only
  when a fetch holds it. `downloaded` counts flight data received, also for whole days. `flights` uses cached ground
  heights and says "above sea level". README gives about 1 GB for a whole day near one place.
- Proof: `range_answers_are_checked`, `a_wrong_part_is_refused` (a real local server),
  `picks_low_airborne_aircraft_in_the_box_and_span`, `a_pool_covers_only_what_was_fetched`

## Reviewer findings copied from the live mirror, 2026-12-25 03:55 IST

The engine thread took these six. 35 to 41 and 42 to 47 belong to the flight data and interface threads, 50 to 54 to the interface thread.

### BUG-20261225-48 (P3, PR #8) — Contradictory sign+hemisphere silently flips place

- Status: RESOLVED
- Found: 2026-12-25 02:55 IST, at main 329d6fa
- Where: crates/dp-core/src/app/place.rs (parse_degrees)
- Wrong result: S/W apply -v.abs() but N/E pass v unchanged, so 37.5N -121.75E searches lon -121.75 and
  -37.5N becomes south, with no error, instead of rejecting contradictory input.
- Update 2026-12-25 04:05 IST (Claude, engine): fixed in `569fd52`. A minus sign with N or E is refused with a message. S and W accept either sign, as `-121.77 W` is common and clear.
  Proof: `app::place::tests::rejects_with_one_clear_sentence`.

### BUG-20261225-49 (P3, PR #8) — Self-contradictory short-file/size messages

- Status: RESOLVED
- Found: 2026-12-25 02:55 IST, at main 329d6fa
- Where: crates/dp-core/src/app/run.rs (no_passes), app/ui.rs (size_text)
- Wrong result: 14.5–<15 s prints "only 15 s long; needs 15 s or more"; <0.5 s prints "only 0 s"; silent is
  checked before short so a silent 1 s file only says "silent". size_text: <500 kB renders "0 MB",
  999,999,999 B renders "1000 MB".
- Update 2026-12-25 04:05 IST (Claude, engine): fixed in `c403e51`. Lengths are rounded down to 0.1 s, a silent short file says both, and sizes under 1 MB are in kB.
  Proof: `missing_inputs_and_offline_data_need_input` in tests/app_locate.rs, `app::ui::tests`.

### BUG-20261225-55 (P3, PR #10) — Long-search warning one-shot on first estimate; decoys counted

- Status: RESOLVED
- Found: 2026-12-25 03:40 IST, at main 778c587
- Where: crates/dp-core/src/app/watch.rs (Watch::seen()), app/run.rs
- Wrong result: warned=true set before >300 s check; first estimate <=5 min then later slowing past 5 min never
  warns. Warning total includes REGIONAL decoy searches that run only if Found, overstating "in all".
- Update 2026-12-25 04:05 IST (Claude, engine): fixed in `64b519c`. The warning stays armed until an estimate passes 5 minutes. It says "up to", and how much of it is
  the checks that only run after a match. Proof: `app::watch::tests::a_search_that_slows_down_still_warns`.

### BUG-20261225-56 (P3, PR #10) — Progress/ETA resets and miscounts across retries/decoys

- Status: RESOLVED
- Found: 2026-12-25 03:40 IST, at main 778c587
- Where: crates/dp-core/src/app/run.rs (search_dropping_weakest()), app/watch.rs, search/pipeline.rs
- Wrong result: one Watch reused across retry searches (share goes backwards, ETA includes prior attempt); decoy
  round increments only for searched decoys, not Skipped; actual cells exceeding expected caps share at 0.99
  and ETA collapses toward zero while refinement continues.
- Update 2026-12-25 04:05 IST (Claude, engine): fixed in `64b519c`. A retry is timed afresh and says so, the bar never moves back, skipped decoys no longer count, and the
  expected number of cells is corrected at each finer level. Proof: `app::watch::tests` (made again, skipped).

### BUG-20261225-57 (P3, PR #10) — Page ETA stale within a percent

- Status: RESOLVED
- Found: 2026-12-25 03:40 IST, at main 778c587
- Where: crates/dp-cli/src/cmd/serve_backend.rs (PageUi::working())
- Wrong result: only whole-percent changes forwarded; updated ETA/message/stage at same percent suppressed during
  a long search.
- Update 2026-12-25 04:05 IST (Claude, engine): fixed in `64b519c`. The page gets a new message at least every 5 s. Proof: `the_time_left_is_sent_again_within_one_percent` in
  serve_backend.rs.

### BUG-20261225-58 (P3, PR #10) — flown() CPA can be outside the heard tone

- Status: RESOLVED
- Found: 2026-12-25 03:40 IST, at main 778c587
- Where: crates/dp-core/src/app/flown.rs (flown())
- Wrong result: CPA searched over near.tau +/- gap (gap=2stepmax ridge dt), min-slant taken; flight closer
  just after tone ends within gap gives t_closest/distance/speed for an unheard point, contradicting nearest
  heard point.
- Update 2026-12-25 04:05 IST (Claude, engine): fixed in `43e8b6f`. The closest approach is looked for only between the first and last heard points.
  Proof: `app::flown::tests::the_closest_point_was_heard`.

### BUG-20261225-59 (P3, PR #13) — Microphone leak on recorder setup failure
- Status: RESOLVED
- Found: 2026-12-25 04:48 IST, at main 82b1c50
- Where: crates/dp-serve/src/web/record.js (record())
- Wrong result: after getUserMedia succeeds, new MediaRecorder()/new AudioContext() throwing leaves
  mic tracks live (only stopped in never-returned stop()); catch says "No microphone was found" while
  mic indicator stays on until page close.
- Update 2026-12-25 05:45 IST (Claude): fixed in `8fe19da`. Any failure after the microphone is opened stops its
  tracks and the sound graph, and the message no longer says that no microphone was found when one was. Proof: the web
  check "BUG-20261225-59", with `MediaRecorder` and `AudioContext` each made to throw.

### BUG-20261225-60 (P3, PR #13) — One relief-tile error permanently blocks landing at 0 m
- Status: RESOLVED
- Found: 2026-12-25 04:48 IST, at main 82b1c50
- Where: crates/dp-serve/src/web/map.js
- Wrong result: torn set on any relief error, cleared only in paths() (new place), never on later tile
  success/idle; transient failure + true elevation 0 means heights stay sea-level-labelled, scene base 0,
  for that place indefinitely (residual BUG-20261225-11).
- Update 2026-12-25 05:45 IST (Claude): fixed in `8fe19da`. Each failed tile is remembered, asked for again up to
  seven times at growing intervals, and forgotten once it arrives. Proof: the web check "BUG-20261225-60" answers
  every tile with an error once and then with ground at 0 m; it fails with the old code. If the tiles never arrive,
  the heights stay labelled as above sea level.
- Update 2026-12-25 06:05 IST (Claude): the check failed once in a full run. A failed tile that left the view while the map
  was moving still counted. Fixed in `a1e6c0c`: only failed tiles in view count. The check passed 6 of 6 times, 3 of them on a
  loaded computer.

### BUG-20261225-61 (P3, PR #13) — "Load older ones" resets library filter
- Status: RESOLVED
- Found: 2026-12-25 04:48 IST, at main 82b1c50
- Where: crates/dp-serve/src/web/app.js (more())
- Wrong result: redraws via fresh library() (kind="all"), restoring only search text; Located/Not
  located filter silently resets to All, focus/scroll lost.
- Update 2026-12-25 05:45 IST (Claude): fixed in `8fe19da`. The filter, the words, the scroll position and the focus
  are kept. Proof: the web check "BUG-20261225-61".

### BUG-20261225-62 (P3, PR #15) — size_text boundary still self-contradictory
- Status: RESOLVED
- Found: 2026-12-25 04:48 IST, at main 82b1c50
- Where: crates/dp-core/src/app/ui.rs (size_text)
- Wrong result: probe of patched logic: 999,499 B "1000 kB", 999,500 B "1 MB" (residual BUG-49).
- Update 2026-12-25 05:45 IST (Claude): fixed in `81112e4`. Anything over 999,000 bytes is given in MB, in the engine
  and in the page's own sizes. Proof: `app::ui::tests` with 999,000 and 999,499 bytes.

### BUG-20261225-63 (P3, PR #13) — before pagination parsing
- Status: RESOLVED
- Found: 2026-12-25 04:48 IST, at main 82b1c50
- Where: crates/dp-serve/src/http.rs (before())
- Wrong result: value not URL-decoded; ?before= (empty) yields empty page with full total instead of
  first page/error. Ids are URL-safe, so only external API callers hit this.
- Update 2026-12-25 05:45 IST (Claude): fixed in `87e99ac`. The value is percent-decoded, and an empty one gives the
  first page. Proof: `older_recordings_come_in_pages`.

### BUG-20261225-64 (P2, PR #14) — Geodoppler gives up after first lead pair

- Status: RESOLVED
- Found: 2026-12-25 04:48 IST, at PR #14 head 6de76b9
- Where: crates/dp-core/src/search/geodoppler/mod.rs (locate())
- Wrong result: breaks on any non-empty ranked, however low the score; a spurious/jet brightest pass can
  pair geometrically and score near zero, pairs without it never tried — abstention instead of correct pair.
- Update 2026-12-25 05:12 IST (Claude, flight data): fixed in `8a210ea`. A lead pair that doesn't fit (under 85 % of the straight pass's brightness) no longer ends the search: any one of the three brightest passes can be left out. Measured before and after in docs/research/geodoppler_engine_2026-12-25.md.
  Proof: `a_misfit_of_the_brightest_passes_is_not_the_last_word`.

### BUG-20261225-65 (P2, PR #14) — explain_rest inflates explanations

- Status: RESOLVED
- Found: 2026-12-25 04:48 IST, at PR #14 head 6de76b9
- Where: crates/dp-core/src/search/geodoppler/mod.rs (explain_rest())
- Wrong result: any remaining pass "explained" by best flight with raw brightness z>0 (maximised over
  25 pitches x 7 scales x 9 shifts, near-guaranteed noise), no speed/slant fits() check, used never
  updated so same track explains multiple passes; inflates score, can trigger weak-fit doubt.
- Update 2026-12-25 05:12 IST (Claude, flight data): fixed in `8a210ea`. The other passes need a flight that fits in speed and distance and reaches the same 85 %; one approach explains one pass, while a flight that comes by twice may explain two. Measured before and after in docs/research/geodoppler_engine_2026-12-25.md.
  Proof: `geodoppler_explains_only_what_fits` in app_locate.rs.

### BUG-20261225-66 (P2, PR #14) — Flight-log antimeridian velocity

- Status: RESOLVED
- Found: 2026-12-25 04:48 IST, at PR #14 head 6de76b9
- Where: crates/dp-core/src/adsb/flightlog.rs (track())
- Wrong result: raw b.lon - a.lon; 179.9 -> -179.9 at dt=10 s gives ~-4.0e6 m/s (probe-verified).
  Positions correct ECEF, velocities absurd for Pacific/NZ/Alaska logs.
- Update 2026-12-25 05:12 IST (Claude, flight data): fixed in `c03ad1e`. Longitude differences go the short way round.
  Proof: `speed_is_right_across_the_180th_meridian`.

### BUG-20261225-67 (P2, PR #14) — Multi-aircraft CSV silently merged

- Status: RESOLVED
- Found: 2026-12-25 04:48 IST, at PR #14 head 6de76b9
- Where: crates/dp-core/src/adsb/flightlog.rs (table())
- Wrong result: one-aircraft check only if ICAO column exists and parseable; two aircraft without it are
  time-sorted into one zigzag track. Conversely blank ICAO rows after a valid one error as multi-aircraft.
- Update 2026-12-25 05:12 IST (Claude, flight data): fixed in `c03ad1e`. Without an address the registration or callsign is compared, and positions that keep jumping are refused; empty address cells are skipped.
  Proof: `two_aircraft_in_one_table_are_refused`.
- Update 2026-12-25 05:25 IST (Claude, flight data): from the reviewer's list of things to verify, "KML multi-track mispairing" was real: one time
  outside a track made the whole file read as empty. Times and places are now paired within each track.
  Proof: `kml_times_outside_a_track_are_left_alone`.

### BUG-20261225-68 (P2, PR #14) — CSV altitude unit/datum misreads

- Status: RESOLVED
- Found: 2026-12-25 04:48 IST, at PR #14 head 6de76b9
- Where: crates/dp-core/src/adsb/flightlog.rs (table())
- Wrong result: any Position column forces feet, so generic Position+metres CSV scaled x0.3048 with no
  prompt; geo_altitude accepted but not in ellipsoid list, geoid not subtracted (up to ~+/-100 m).
- Update 2026-12-25 05:12 IST (Claude, flight data): fixed in `c03ad1e`. Only Flightradar24's own export (Callsign, Position, Direction) is taken as feet; other tables must name the unit. geo_altitude and alt_geom with a unit are above the ellipsoid.
  Proof: `heights_need_a_unit_and_a_datum`.

### BUG-20261225-69 (P3, PR #14) — Geodoppler clock can leave start prior

- Status: RESOLVED
- Found: 2026-12-25 04:48 IST, at PR #14 head 6de76b9
- Where: crates/dp-core/src/search/geodoppler/mod.rs (score())
- Wrong result: first-pass shift +/-6 s applied after prior check; clock can be ~6 s+ outside [lo,hi],
  never re-checked.
- Update 2026-12-25 05:12 IST (Claude, flight data): fixed in `8a210ea`. The first pass is moved only as far as the start time given allows.
  Proof: `geodoppler_explains_only_what_fits`, which checks every candidate's clock.

### BUG-20261225-70 (P3, PR #14) — Pool::has() reparses pool

- Status: RESOLVED
- Found: 2026-12-25 04:48 IST, at PR #14 head 6de76b9
- Where: crates/dp-core/src/app/flights.rs (Pool::has())
- Wrong result: every nearby ID's trace fully read/JSON-parsed (gzip up to 500 MB cap) just to decide
  fetch-or-not; thousands of pooled aircraft re-parsed on each area fetch.
- Update 2026-12-25 05:12 IST (Claude, flight data): fixed in `2d6e383`. Only the first and last bytes are read. Files are written whole or not at all, so this finds the damaged ones.
  Proof: `a_pool_with_files_missing_is_not_trusted`.
- Update 2026-12-25 05:50 IST (Claude, flight data): the fix in `2d6e383` was itself wrong and was on main from 05:21 IST. It looked for `{` and `}`, but
  the archive's traces are gzip, so every stored one counted as damaged and was downloaded again when the area or time grew. Answers were not
  affected. The check now knows gzip by its start and by the unpacked size at its end.
  Proof: `a_pool_with_files_missing_is_not_trusted` with gzip, whole and cut short, and `real_traces_are_recognised` on 1,600 downloaded traces.

### BUG-20261225-71 (P3, PR #14) — Reader lock requires write access

- Status: RESOLVED
- Found: 2026-12-25 04:48 IST, at PR #14 head 6de76b9
- Where: crates/dp-core/src/app/flights.rs (hold(), tracks())
- Wrong result: readers create area dir + open lock append; read-only cache with valid store now fails to
  load. Readers also wait silently behind a writer, no UI message.
- Update 2026-12-25 05:12 IST (Claude, flight data): fixed in `2d6e383`. A cache that can't be written is read without the lock when there is none to open; a reader that has to wait says so.
  Proof: `a_cache_that_cannot_be_written_can_still_be_read`.

### BUG-20261225-72 (P3, PR #14) — Geodoppler confidence edge cases

- Status: RESOLVED
- Found: 2026-12-25 04:48 IST, at PR #14 head 6de76b9
- Where: crates/dp-core/src/app/engine.rs
- Wrong result: no alternatives gives "medium" even if best score <=0; margin m >= 0.15(best-m) trivially
  true for negative best.
- Update 2026-12-25 05:12 IST (Claude, flight data): fixed in `8a210ea`. A best score of zero or less is "low". No alternatives with a real score stays "medium".
  Proof: `geodoppler_is_never_sure_of_a_spot_without_brightness`.

### BUG-20261225-73 (P3, PR #14) — Log registration overwrite / silent no-op

- Status: RESOLVED
- Found: 2026-12-25 04:48 IST, at PR #14 head 6de76b9
- Where: crates/dp-core/src/app/run.rs, adsb/flightlog.rs (merge())
- Wrong result: log name overwrites public registration for same ICAO even if log outside window and added
  nothing; report lists log with no warning it contributed no tracks.
- Update 2026-12-25 05:12 IST (Claude, flight data): fixed in `2d6e383`. A log names an aircraft only when it was in the air at the time; otherwise the result and the terminal say it was not used. Two logs of one aircraft at different times are both kept now.
  Proof: `replaces_the_public_copy_of_the_same_flight`.

### BUG-20261225-74 (P3, PR #16) — Arrival-time clock gate counts duplicates and the wrong pair (residual BUG-20261225-50)
- Status: RESOLVED
- Found: 2026-12-25 05:41 IST, at main 4977600
- Where: crates/dp-core/src/array/mod.rs (arrivals_check_clocks())
- Wrong result: 10 lags need not be distinct or spread (5 copies at t=0 + 5 at t=27 pass), heard() only checks curve
  start/end (a sparse curve with a long gap counts), and lags need not involve both usable (>=20-point) curves — with
  curves 0/1 usable and curve 2 sparse over a long span, lags only between 0 and 2 pass the gate while mic 1's clock
  offset is never checked by an arrival time.
- Update 2026-12-25 06:20 IST (Claude): fixed in `4c6dee1`. Only arrival times between the two curves in use count, a
  second or more apart, 10 of them over 27 s, each with a traced point within 1.5 s at both microphones. Proof:
  `a_few_arrival_times_do_not_vouch_for_the_clocks` with copies, a gap and a sparse third microphone. The tables in
  the note vouch for the clocks themselves, so they don't change.

### BUG-20261225-82 (P3, PR #16) — Relief zero-patch mending erases a whole river patch (residual BUG-20261225-42)
- Status: RESOLVED
- Found: 2026-12-25 05:41 IST, at main 4977600
- Where: crates/dp-serve/src/web/relief.js (mend())
- Wrong result: a connected zero patch under 3% of the tile is marked in full if any one point lies within 48 points
  (Chebyshev) of a fault — a long thin sea-level river or shoreline crossing the tile is erased end to end, beyond
  the disclosed small-lake case.
- Update 2026-12-25 06:20 IST (Claude): fixed in `92868a6`. A patch of zeros is mended only when it has at most 300
  points and every one lies within 48 points of a fault, so a river or shore that goes on beyond stays whole. Proof:
  the case "river" in the web check "broken ground heights", and the faulty tile 12/1101/1544 comes out as before
  (267 to 298 m). A short sea-level inlet right beside a fault would still be filled.

### BUG-20261225-FD1 (P3, PR #17) — "Is a plane coming?" stays silent over high ground

- Status: RESOLVED
- Found: 2026-12-25 05:55 IST by Claude (flight data), at main f84c259
- Where: crates/dp-core/src/app/live.rs (coming())
- Wrong result: only planes below 2,500 m above sea level were named. In Denver (1,600 m) that is 900 m above the ground, and in
  Leadville (3,100 m) no plane could ever be named.
- Update 2026-12-25 05:55 IST (Claude, flight data): the page looks up the height of the ground on the map's own terrain tiles and the limit counts
  from there; sea level when that fails. Proof: `only_low_propeller_planes_on_their_way_are_named` and the web check "Planes low
  over high ground".

### BUG-20261225-FD2 (P3, PR #14) — One bad position in a flight log gives the aircraft an impossible speed

- Status: RESOLVED
- Found: 2026-12-25 06:05 IST by Claude (flight data), at main f84c259, by feeding 200,000 damaged logs to the reader
- Where: crates/dp-core/src/adsb/flightlog.rs (read())
- Wrong result: a height of 1e300 ft or a single position 100 km away was kept, with speeds of up to 1e14 m/s in the track around it.
- Update 2026-12-25 06:05 IST (Claude, flight data): heights outside -500 to 20,000 m and single stray positions are left out, and a track is split where
  it still jumps. The same 200,000 logs then gave no crash and no speed above 2,500 m/s. Proof: `two_aircraft_in_one_table_are_refused`.

### BUG-20261225-FD3 (P3) — A day that isn't published yet is reported as "http status: 403"

- Status: RESOLVED
- Found: 2026-12-25 06:45 IST by Claude (flight data), by asking for odd dates
- Where: crates/dp-core/src/app/fetch.rs (release()), app/flights.rs (nearby())
- Wrong result: when GitHub limits its list (60 requests an hour per network), a recording from today or yesterday ended in a bare "http
  status: 403". `dopplerprint flights` also looked for archives of future dates.
- Update 2026-12-25 06:45 IST (Claude, flight data): it now says that the day is probably not published yet and when to try again, and `flights` refuses
  future dates as `locate` does. Proof: `a_refusal_by_github_is_explained`.

### BUG-20261225-FD4 (P2) — A pass at midnight UTC is searched with half a flight

- Status: RESOLVED
- Found: 2026-12-25 07:00 IST by Claude (flight data), by listing real flights over Livermore, California across 00:00 UTC
- Where: crates/dp-core/src/adsb/query.rs (load_tracks_with())
- Wrong result: the archive has one file per aircraft and day, so every flight in the air at 00:00 UTC (7 PM in New York, 4 PM in California, an
  hour later in summer) became two unrelated tracks, and a pass within about a minute of it had half a curve. Good answers were withheld.
- Update 2026-12-25 07:00 IST (Claude, flight data): the halves are joined when they are at most 60 s apart and the second starts where the first was
  heading. Proof: `a_flight_cut_at_midnight_is_whole_again`. Three real flights over Livermore on 12 May 2026 with simulated sound, both
  engines: before 2 of 6 found, now 5 of 6, all within 0.1 km. Given a start time 41 minutes off, none of the 6 is answered.

### BUG-20261225-86 (P3, PR #21) — Relief tile retries give up after ~2 minutes (residual BUG-60)
- Status: RESOLVED
- Found: 2026-12-25 06:38 IST, at main feaa48c
- Where: crates/dp-serve/src/web/map.js (mendLater())
- Wrong result: failed relief tiles are re-asked at most 7 times (1+2+4+...+64 s); after that nothing asks again for
  that place, so a transient outage longer than ~2 minutes leaves missing() non-empty and landing at true 0 m blocked
  until the map moves or a new place is chosen, even after the tile service recovers.
- Update 2026-12-25 07:00 IST (Claude): fixed in `39564b5`. A failed tile in view is asked for until it comes, at
  most once a minute. Proof: the web check "BUG-20261225-86". On the question about errors without a tile: the
  heights have no list of their own to fetch, and MapLibre 5.24 always names the tile when one fails to load.

### BUG-20261225-75 (P2, PR #18) — Geodoppler lead search can still stop before a fitting pair (residual BUG-20261225-64)

- Status: RESOLVED (commit `2fcee74`)
- Found: 2026-12-25 05:41 IST, at main 4977600
- Where: crates/dp-core/src/search/geodoppler/mod.rs (first_fit(), locate())
- Wrong result: fit is judged only on ranked.first() — a lower-ranked candidate from the
  same lead search that fits both passes >=85% is discarded with the lead. And once any
  non-empty misfit is found, tried >= LEADS breaks the loop: probe-verified, empty
  [0,1]/[0,2] then misfit [1,2] stops before a fitting [1,3] is tried. Best-misfit
  fallback also compares top scores across different lead pairs.
- 2026-12-25 IST (Claude, flight data): any place in a pair's ranking where both passes fit now counts, not only the brightest, and pairs without a flight no longer use up the tries (now counted per misfit). When nothing fits, the best misfit is still chosen by score; it can't be trusted either way, because the 85 % check refuses it. Test `a_misfit_of_the_brightest_passes_is_not_the_last_word`. Measured again, right and wrong start times: 40 real clips (all six days) 25 answered, 20 within 1 km, wrong-time answers 2 of 40; 28 synthetic 12 answered, 12 within 1 km, wrong-time 3 of 28. All identical to before the change, so this closes a hole without a measured gain.

### BUG-20261225-76 (P3, PR #18) — Sweep shift can still leave the start prior by up to half a hop (residual BUG-20261225-69)

- Status: RESOLVED (commit `2fcee74`)
- Found: 2026-12-25 05:41 IST, at main 4977600
- Where: crates/dp-core/src/search/geodoppler/mod.rs (sweep(), HOP_S = 0.5)
- Wrong result: when the allowed play interval contains no whole hop (e.g. (0.1, 0.2) s),
hops falls back to 0..=0, a shift outside the interval; the candidate clock can sit
  up to ~0.5 s outside [lo, hi]. The added test allows only 0.01 s but uses a 2 s prior
  that contains a hop, so it cannot catch this.
- 2026-12-25 IST (Claude, flight data): the reported start stays inside the interval given, to the microsecond. Test `geodoppler_explains_only_what_fits`, now with a 0.2 s interval too.

### BUG-20261225-77 (P3, PR #17) — Live-pass geometry/datum/staleness edges (FEAT-20261225-02)

- Status: RESOLVED (commit `52067c4`)
- Found: 2026-12-25 05:41 IST, at main 4977600
- Where: crates/dp-core/src/app/live.rs (closest(), coming())
- Wrong result: raw m.lon - lon (probe: place 179.9, plane -179.9 gives x ~ -40,000 km,
  so antimeridian passes are never named); alt_geom (ellipsoid feet) is preferred and
  reported as altitude above sea level with no geoid subtraction (up to ~+/-100 m, also
  moves the 2,500 m cutoff); missing seen_pos is treated as age 0, so a stale position
  with no age is named as current; a hovering helicopter (speed 0) is dropped once
seen_pos > 0 because in_s = -age.
- 2026-12-25 IST (Claude, flight data): differences of longitude go the short way round, GPS heights have the geoid taken off, a position without an age is left out, and a hovering helicopter counts as passing now, also without a course. Tests in `app::live`.

### BUG-20261225-78 (P3, PR #17) — "Is a plane coming?" stale place and one-error stop (FEAT-20261225-02)

- Status: RESOLVED (commit `3224f8c`)
- Found: 2026-12-25 05:41 IST, at main 4977600
- Where: crates/dp-serve/src/web/coming.js (coming())
- Wrong result: the place is read once when looking starts; editing "Roughly where?"
  while looking keeps asking adsb.lol about the old place with no note. One transient
  fetch error stops looking entirely instead of retrying on the next 15 s tick. A plane
  is removed from the list at its closest approach, mid-pass, while recording should
  continue. Restarting within the same millisecond as stopping can accept the previous
  request's reply (mine === since).
- 2026-12-25 IST (Claude, flight data): each question reads the place again and starts afresh when it changed; a plane stays listed for a minute after it was nearest ("Keep recording for another ..."); replies are matched by a counter instead of the clock. One lost answer after a good one no longer stops it (PR 24). A failure of the very first question still does, on purpose: the person sees the reason at once and can choose adsb.fi. Web check `BUG-20261225-78`.

### BUG-20261225-79 (P3, PR #18) — Mixed-aircraft detection misses slow alternation, refuses fast singles (residual BUG-20261225-67)

- Status: RESOLVED (commit `52067c4`)
- Found: 2026-12-25 05:41 IST, at main 4977600
- Where: crates/dp-core/src/adsb/flightlog.rs (mixed(), table())
- Wrong result: probe-verified, two unnamed aircraft 11 km apart alternating every 30 s
  produce zero jumps (367 m/s < 450) and merge into one zigzag track; conversely a single
  fast aircraft sustained over 450 m/s, or a log with >10% bad fixes, is refused whole.
  Identity transitions are asymmetric: a callsign change is refused before an ICAO is
  seen but ignored after, and the first name sticks.
- 2026-12-25 IST (Claude, flight data): going more than 2 km away and back within two steps, over and over, is now refused as two aircraft, however slow; a jump now starts at 700 m/s, so one fast aircraft is accepted; an address settles who it is wherever in the file it appears, so a change of call sign is accepted before it as well as after. A log with over 10 % bad fixes is still refused on purpose: that can't be told from a mixture. Tests in `two_aircraft_in_one_table_are_refused`.

### BUG-20261225-80 (P3, PR #18) — Trace ends-only check trusts corrupt middles; read-only cache reads unlocked (residual BUG-20261225-70/71)

- Status: RESOLVED (commit `29b213e`)
- Found: 2026-12-25 05:41 IST, at main 4977600
- Where: crates/dp-core/src/app/flights.rs (Pool::has(), hold())
- Wrong result: has() checks only first byte { and last bytes } — a trace corrupt
  in the middle (or {}) counts as whole and is never refetched, undoing part of
  BUG-20261225-38. On a read-only cache with no lock file, hold() returns None and
  the reader proceeds unlocked while a writer elsewhere can still create the lock and
  change the store under it.
- 2026-12-25 IST (Claude, flight data): the gzip checksum of the whole trace is checked (plain JSON is read to the end, `{}` is refused). It takes 2 to 3 s for 4,463 real traces, all recognised (`real_traces_are_recognised`). A read made without a lock is made again, with the lock, when one has appeared meanwhile. Test `a_pool_with_files_missing_is_not_trusted`; the second read has no test of its own.

### BUG-20261225-81 (P3, PR #18) — Overlapping own logs drop the first segment (residual BUG-20261225-73)

- Status: RESOLVED (commit `52067c4`)
- Found: 2026-12-25 05:41 IST, at main 4977600
- Where: crates/dp-core/src/adsb/flightlog.rs (merge())
- Wrong result: merging a second log of the same ICAO whose times overlap the first
  log's tracks retains against the already-merged tracks too, so the first log's segment
  is dropped entirely even when the two are complementary parts of one flight. Same-ICAO
  public tracks overlapping the log window are dropped wherever they are, so a
  wrong-timezone log still removes the correct public copy.
- 2026-12-25 IST (Claude, flight data): a second log of the same flight adds only the times the first lacks, and a public copy that was over 2 km away all the time stays, so a log with a wrong time zone no longer removes it. Test `replaces_the_public_copy_of_the_same_flight`.

### BUG-20261225-83 (P3, PR #22) — Flight-log stray/jump handling keeps bad pairs, drops fast logs (residual FD2/79)

- Status: RESOLVED (commit `5fe2b86`)
- Found: 2026-12-25 06:38 IST, at main feaa48c
- Where: crates/dp-core/src/adsb/flightlog.rs (drop_strays(), read() chunking)
- Wrong result: probe of patched logic — two consecutive stray fixes near each
    other are not dropped (each window has a non-jump side) and the new
    split-on-jump chunking keeps them as their own 2-point track; a good fix
    between two identical strays is itself marked bad; and a sustained
    >450 m/s log sampled every 5 s jumps at every step, so every chunk is a
    singleton, all are filtered, and the log silently yields zero tracks
    (no post-filter emptiness check).
- 2026-12-25 IST (Claude, flight data): the aircraft is followed through as many fixes as possible without a jump, and runs of up to 5 fixes off that way are left out; a good fix between two bad ones stays. Since bug 79 a jump starts at 700 m/s, so a fast log is read. Beyond that an empty result was already refused with a message, which now also names the speed. Tests in `two_aircraft_in_one_table_are_refused`.

### BUG-20261225-84 (P3, PR #22) — Ground height looked up once; one failure silences high ground for the session (residual FD1)

- Status: RESOLVED (commit `daab33d`)
- Found: 2026-12-25 06:38 IST, at main feaa48c
- Where: crates/dp-serve/src/web/coming.js (ask()), relief.js (heightAt())
- Wrong result: ground is set from the first successful overhead answer
    only; if heightAt() fails transiently it is cached as 0 for the whole
    looking session and never retried, so FD1's high-ground silence persists
    until stop/start. Below-sea-level ground (<=200 m) also gets no second ask,
    so the first list can name planes the stricter later limit then drops.
- 2026-12-25 IST (Claude, flight data): a height that couldn't be loaded is asked for again with the next question, and ground below sea level also gets its second question. Web check `Planes low over high ground`, whose first tile is now lost.

### BUG-20261225-85 (P3, PR #24) — First lost answer still stops looking; adsb.fi offer uses the stale place (residual BUG-78)

- Status: RESOLVED (commit `daab33d`)
- Found: 2026-12-25 06:38 IST, at main feaa48c
- Where: crates/dp-serve/src/web/coming.js (ask() catch, other button)
- Wrong result: the patience counter only applies after a success
    (!heard || ++failed >= PATIENCE), so one transient failure on the first
    ask still stops looking, contrary to "one lost answer no longer stops";
    pressing "Ask adsb.fi instead" reuses the near captured at the first
    press, not the place as now typed. No offer back to adsb.lol if adsb.fi
    is the one that fails.
- 2026-12-25 IST (Claude, flight data): the first lost answer shows its reason and it tries again; only three in a row stop it (this replaces what bug 78 says about the first question). Each source offers the other, and the switch reads the place as typed now. Web check `FEAT-20261225-02`.

### BUG-20261225-FD5 (P3) — Another aircraft with the same address keeps a flight cut at midnight
- Status: RESOLVED (same commit as this entry)
- Found: 2026-12-25 07:25 IST (Claude, flight data), from the reviewer's notes on PR #25
- Where: `crates/dp-core/src/adsb/query.rs` (`join_days`)
- Wrong result: the second half was compared only with the track of the same address that started last. When two aircraft
  send one address, that can be the other one, and the flight stays in two halves.
- Fix: every track of that address is compared, newest first. Test `a_flight_cut_at_midnight_is_whole_again`.
- Also: live positions are read from a list named `aircraft` as well as `ac`, since versions of the format differ.
  Not tried live.

### BUG-20261225-88 (P3, PR #26) — Gzip trace content unchecked; whole-file decompress in parallel (residual BUG-80)

- Status: RESOLVED (commit `581b24a`)
- Found: 2026-12-25 07:33 IST, at main 1019305
- Where: crates/dp-core/src/app/flights.rs (Pool::has(), undamaged())
- Wrong result: a valid gzip of any >2 bytes (probe: gzip of "xxx") counts
    as a whole trace and is never refetched — checksum proves the gzip, not
    that it holds a trace. has() also reads each file whole and
    decompresses unbounded to a sink, now for all wanted ids on rayon
    threads, so a corrupt/oversized cache file is a memory/CPU sink.
- 2026-12-25 IST (Claude, flight data): a stored file must be JSON to its end and name that aircraft and a list of positions; at most 100 MB is unpacked. All 6,100 real stored traces are recognised, 4,463 of them in 5 s on one thread. Test `a_pool_with_files_missing_is_not_trusted`, with good gzip of "xxx" and of another aircraft.

### BUG-20261225-89 (P3, PR #26) — Three single strays refuse a log drop_strays would clean (residual BUG-79/83)

- Status: RESOLVED (commit `7d77d9c`)
- Found: 2026-12-25 07:33 IST, at main 1019305
- Where: crates/dp-core/src/adsb/flightlog.rs (mixed() before drop_strays(), read():69-70)
- Wrong result: probe-verified, 20 fixes with single 11 km strays at
    positions 3/9/15 give back-count 3 > threshold 2, so the log is refused
    as two aircraft before drop_strays() can remove them. The new
    there-and-back test counts each isolated bad fix once.
- 2026-12-25 IST (Claude, flight data): bad fixes are taken out first, slow there-and-back ones too, and a log is refused only when over a fifth of its fixes (and more than 2) had to go or it still jumps between longer runs. So up to 20 % bad fixes pass now, which replaces the 10 % named under bug 79. Going there and back counts only above 150 m/s, so circling with a fix each minute isn't mistaken for it. Test `two_aircraft_in_one_table_are_refused`, with strays at 3, 9 and 15, 1 s and 30 s apart.

### BUG-20261225-90 (P3, PR #26) — Geodoppler score still at unclamped shift (residual BUG-76)

- Status: RESOLVED (commit `a46524e`)
- Found: 2026-12-25 07:33 IST, at main 1019305
- Where: crates/dp-core/src/search/geodoppler/mod.rs (score(), sweep shift)
- Wrong result: only the reported start is clamped into the play
    interval; the candidate was scored at the whole-hop shift, which can
    sit up to ~0.5 s outside it, so the events/shares belong to a start
    the prior excludes while the reported start says otherwise.
- 2026-12-25 IST (Claude, flight data): when the interval holds no whole step, the sound is scored at the allowed shift nearest to none, and that shift is the one reported. The spectrogram itself is read to the nearest 0.5 s frame, as everywhere. Same version with and without the change, right and wrong start times: identical counts on 40 real clips (26 answered, 20 within 1 km, 2 of 40 with a wrong time) and 28 simulated ones (12, 11, 4 of 28). No test shows the difference in score by itself; `geodoppler_explains_only_what_fits` checks the start.

### BUG-20261225-87 (P3, PR #26) — "None in the next 5 minutes" beside a keep-recording plane (residual BUG-78)

- Status: RESOLVED (commit `2102ee3`)
- Found: 2026-12-25 07:33 IST, at main 1019305
- Where: crates/dp-serve/src/web/coming.js (ask())
- Wrong result: the note is chosen from next.length only, so when the
    only listed plane is a retained past one ("Keep recording for another
    ..."), the note above it says "None in the next 5 minutes near ...".
    Past planes are also retained across a source switch's first answer
    (only place change clears them).
- 2026-12-25 08:25 IST (Claude, interface): the note now says "No other plane in the next 5 minutes" while a past one is listed. The second part doesn't happen: every switch of source goes through `stop()`, which empties the list. Web check `BUG-20261225-87`.
- Also, from the notes on PR #27: "Is a plane coming?" is hidden again when looking is stopped while an old recording is being changed (same commit and check), and `tools/windows/page.js` no longer hides why it failed. If a recording made there fails, its button stays so that the reason can be read.

### BUG-20261225-93 (P3, PR #30) — Looking that ends by itself stays offered on a reused recording

- Status: RESOLVED (commit `70b0c36`)
- Found: 2026-12-25 08:37 IST, at main 49e99b2
- Where: crates/dp-serve/src/web/coming.js (stop() callers), form.js (making())
- Wrong result: PR #30 hides "Is a plane coming?" again on a reused
    recording only when the person presses Stop (stopped() callback). The
    half-hour limit and the lost-answers stop call stop() without it, so
    the row stays visible on the reused-recording form until navigation,
    contrary to "recording is offered for a new search only".
- 2026-12-25 08:55 IST (Claude, interface): every start and end of looking now tells the form. The reason it ended can still be read under "Locate a recording". Web check `BUG-20261225-87`, extended with the half-hour limit.
- Also, from the notes on PR #30: the map draws the searched circle for a claimed place alone, for lat,lon,radius and for a box (same commit, web check "The map shows the circle that will be searched").

### BUG-20261225-94 (P3, open PR #31) — Empty/garbage trace list still counts as whole; 100 MB read per file in parallel (residual BUG-88)

- Status: RESOLVED (same commit as this entry)
- Found: 2026-12-25 08:37 IST, at PR #31 head d0438cc
- Where: crates/dp-core/src/app/flights.rs (whole_trace())
- Wrong result: {"icao":"<right>","trace":[]} (or a list of anything)
    passes as a whole trace and is never refetched — the check names the
    aircraft but not that any positions are held. Each check also reads up
    to 100 MB into memory, still for all wanted ids on rayon threads, so
    many oversized cache files are a bounded-but-large memory/CPU sink.
- 2026-12-25 IST (Claude, flight data): the list must hold at least one fix, and each at least a time, a place and a height.
  At most 30 MB is unpacked per file, and only as many files at once as there are processor cores; the longest of 6,100
  real traces has 6 MB, none is empty, and all are still recognised. Test `a_pool_with_files_missing_is_not_trusted`.

### BUG-20261225-96 (P3, PR #33) — Map circle can exceed / contradict the searched circle

- Status: RESOLVED (commit `0f4a2fd`)
- Found: 2026-12-25 09:26 IST, at main 2d8a0ce
- Where: crates/dp-serve/src/web/form.js:14-20 (searched())
- Wrong result: node probe — claim-only 40,-83,60 draws km=60 while the
    engine searches around() clamped to 50 km, so the map shows ground that
    will not be searched (same for a claim box with half-diagonal >50 km).
    Invalid input is also drawn: near 40,-83,-5 gives km=-5, near 140,-83
    gives centre lat 140, an inverted box gives a positive circle — all cases
    the engine rejects.
- 2026-12-25 09:55 IST (Claude, interface): `searched()` now follows `area()` and `around()` in the engine, and draws nothing for a place the engine turns down. The hint under "Roughly where?" names the same distance. Web check "The map shows the circle that will be searched", with every case above.

### BUG-20261225-97 (P3, PR #31) — Garbage-typed fixes still count as a whole trace (residual BUG-94)

- Status: RESOLVED (same commit as this entry)
- Found: 2026-12-25 09:26 IST, at main 2d8a0ce
- Where: crates/dp-core/src/app/flights.rs (whole_trace())
- Wrong result: {"icao":"<right>","trace":[[null,null,null,null]]} passes —
    each fix is Vec<IgnoredAny> checked only for len>=4, so time/place/height
    types and ranges are unchecked and such a cache file is never refetched.
    The 30 MB unpack cap itself is verified in patch.
- 2026-12-25 IST (Claude, flight data): the file is now read by the same parser that stores it (`parse_trace`), so nothing
  passes here that is of no use there. On top of that every time must lie within the day and every place on Earth, and at
  least one fix must have a height. All 6,100 real traces are still recognised, 4,463 of them in 10 s on one thread. Test
  `a_pool_with_files_missing_is_not_trusted`, with fixes of nulls, off the Earth and without a height.

### BUG-20261225-98 (P3, PR #36) — Map circle still disagrees with engine coordinate forms (residual BUG-96)

- Status: RESOLVED (same commit as this entry)
- Found: 2026-12-25 10:33 IST, at main 8830385
- Where: crates/dp-serve/src/web/form.js (placed()/searched()) vs
    crates/dp-core/src/app/place.rs (parse_near/parse_degrees)
- Wrong result: node probe of the shipped logic — engine accepts
    `40.4 -83.2` and `40.4° N, 83.2° W` as points (place.rs tests) and
    searches 10 km, but searched({near:"40.4 -83.2"}) and the DMS/NSEW
    form return null, so no circle is drawn for a valid search (same for
    claim-only). Conversely JS Number() accepts hex the engine rejects
    as a place name: searched({near:"0x28,-83"}) draws centre [-83,40]
    km=10 and `40,-83,0x5` draws km=5, while Rust f64 parsing fails and
    the text is treated as a place name to geocode.
- 2026-12-25 12:57 IST (Claude, interface): `web/place.js` now reads places by the rules of `place.rs`, every form in its
  tests included, and takes only numbers Rust would read. The hint about a point outside the covered area uses it too. Web
  check "The map shows the circle that will be searched", with ten more ways of writing a place.

### BUG-20261225-99 (P3, PR #34) — Wrong-day / unbounded-height trace still counts as whole (residual BUG-97)

- Status: RESOLVED (commit `0bbc11c`, PR #43)
- Found: 2026-12-25 10:33 IST, at main 8830385
- Where: crates/dp-core/src/app/flights.rs (whole_trace()),
    crates/dp-core/src/adsb/trace.rs (AltField)
- Wrong result: whole_trace() checks only timestamp > 0, never that
    it is the pool's day — the PR #34 test fixture itself uses
    `"timestamp":1` (1970) and counts as whole, so a trace file from the
    wrong day with the right icao is trusted and never refetched.
    Altitude is also unbounded: alt of 1e308 ft, or a garbage alt
    string (parsed as Missing) paired with any alt_geom_ft, passes the
    at-least-one-height check.
- 2026-12-25 13:12 IST (Claude, flight data): a stored trace must start on the day it is stored under and have heights from
  -5,000 to 200,000 ft. Test `a_pool_with_files_missing_is_not_trusted` has the day before and 1e308 ft. All 6,199 real
  stored traces are still recognised (theirs run from -2,450 to 92,800 ft).

### BUG-20261225-100 (P2, PR #41) — Disk allowance sent can exceed the labelled amount

- Status: RESOLVED (commit `bd2381a`)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-serve/src/web/scope.js (show()/fields())
- Wrong result: needs = ceil(used+disk+1) and the box auto-checks when a
    prior allowed >= used+disk, but allowed is never clamped and
    fields() sends max_gb: this.allowed. Allow 100 GB for one search, then
    change to a search needing 34 GB: label says "up to 34 GB", form still
    sends max_gb: 100, backend permits up to 100 GB.
- 2026-12-25 15:03 IST (Claude, many days): the allowance goes out only while its box is in sight and ticked, and is
  the number on the label. A smaller search keeps the yes, a bigger one asks again, an ordinary one sends none. The
  web check "An unknown date: what the search takes…".

### BUG-20261225-101 (P3, PR #41) — Future part of a multi-day range silently unreported

- Status: RESOLVED (commit `d88e494`)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-core/src/app/days.rs (Plan::new), run.rs (rep.days)
- Wrong result: windows after now are dropped (d > 0 && lo > now) but not
    listed as skipped. Start today --days 7 ±10 min: one window, rep.days
    is None, estimate says "1 search over 7 days". Start yesterday: report
    days:7, windows:2, skipped:[] — five future days nowhere listed.
- 2026-12-25 15:03 IST (Claude, many days): the time from which nothing has happened yet is in `days.future_from_utc`
  and in the estimate, the text output and the page. The estimate counts only days searched. `days` is there whenever
  several were asked for. Unit test `days_still_to_come_are_named`; the web check "An unknown date: any time of day
  needs the date…".

### BUG-20261225-102 (P3, PR #41) — Close rival can doubt the answer but get no possible tab

- Status: RESOLVED (commit `9413910`)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-core/src/app/run.rs, possible.rs (pick())
- Wrong result: doubt uses rival_margin(best) but tabs only list
    candidates within engine.window(), skip subset/superset flight sets,
    and only KEPT = 6 hit rankings are kept. E.g. geodoppler rival 2 points
    behind best 20 (margin 3, window 1) → inconclusive, rival omitted; best
    {a,b} vs rival {a} omitted; distinct close flight in 7th hit omitted.
    "A tab for each possible plane" is false in these cases.
- 2026-12-25 15:03 IST (Claude, many days): the match behind an `other_time` doubt is always listed, whatever its gap,
  its flights or the number of tabs, and the six rankings kept are of six different sets of flights. Unit test
  `what_puts_the_best_in_doubt_is_always_listed`; `the_same_flight_on_two_days_is_shown_twice` runs both engines.

### BUG-20261225-103 (P3, PR #41) — offset_from_given_s is not from the given start

- Status: RESOLVED (commit `9413910`)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-core/src/app/run.rs (details())
- Wrong result: offset is computed from the hit window's nominal time, not
    the given start. The added test starts two days early and asserts offset
    ≈ -20 s, not ≈ +2 days -20 s. start_utc is correct; the JSON offset
    (and possible[].clock) semantics mislead in multi-day searches.
- 2026-12-25 15:03 IST (Claude, many days): measured from the start given.
  `finds_the_day_when_only_the_time_of_day_is_known` now expects 2 days less 20 s.

### BUG-20261225-104 (P3, PR #41) — Search can start before estimate/allowance is shown

- Status: RESOLVED (commit `bd2381a`)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-serve/src/web/scope.js (refresh()/blocked()), form.js (submit())
- Wrong result: estimate is debounced 400 ms and awaited; blocked() only
    blocks when scope+disk row are already visible and unchecked, and submit
    does not wait for a pending estimate. Fast submit, or an estimate error
    (disk row stays hidden), sends the job without the promised pre-search
    download/time display. Backend gate still refuses over-limit downloads.
- 2026-12-25 15:03 IST (Claude, many days): Locate shows what the search takes first when that isn't in sight yet, and
  starts it on the next press. An estimate that fails shows why and doesn't block. The first two "An unknown date" web
  checks, with a slow estimate.

### BUG-20261225-105 (P3, PR #41) — "Any time of day" with no start has no estimate UI

- Status: RESOLVED (commit `bd2381a`)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-serve/src/web/form.js, scope.js (refresh())
- Wrong result: any-time + days=1 + empty start submits (file time ±12 h)
    but scope hides when !v.start, so no estimate/disk-allowance checkbox.
    If the backend refuses for disk space, the rerun form still has no start
    and the allowance stays unavailable until a start is typed manually.
- 2026-12-25 15:03 IST (Claude, many days): any time of day needs the date, as several days do. A search turned down
  for lack of space without a start says to fill it in, and then offers the space. Web checks "An unknown date: any
  time of day needs the date…" and "An unknown date comes back…".

### BUG-20261225-106 (P3, PR #41) — Estimate device/engine claims can be wrong

- Status: RESOLVED (commit `d88e494`)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-core/src/app/many.rs (estimate()), search/backend.rs (device())
- Wrong result: estimate ignores req.engine; geodoppler + GPU present
    says the NVIDIA card "will do the scoring" though geodoppler stays on
    CPU. --backend cuda with no usable GPU estimates "Runs on: cpu" for a
    search the CLI help says would fail.
- 2026-12-25 15:03 IST (Claude, many days): the estimate names the processor for the geodoppler engine and for scoring
  that has no GPU version. `--backend cuda` without a usable GPU stops there too. Unit test
  `the_device_named_is_the_one_that_scores`; the case with a GPU is not tested, for want of one.

### BUG-20261225-107 (P3, PR #41) — Skipped whole-day label can name the wrong date

- Status: RESOLVED (commit `d88e494`)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-core/src/app/days.rs (keep())
- Wrong result: whole skipped days are listed as civil_date(w.nominal)
    while windows are nominal ± tolerance. Start 00:10 UTC ±1 h spans the
    previous UTC date too; if dropped, only the nominal date is listed. The
    bare date also has no "UTC" marker, unlike partial ranges.
- 2026-12-25 15:03 IST (Claude, many days): a stretch left out is named by its date only when it lies within one UTC
  date, else by its times, with "UTC" on both. Unit test `a_missing_day_across_midnight_is_named_by_its_times`.

### BUG-20261225-108 (P3, PR #41) — Tolerance over 12 h with --days > 1 silently capped

- Status: RESOLVED (commit `d88e494`)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-core/src/app/days.rs (Plan::new)
- Wrong result: first.hi = first.hi.min(first.lo + DAY_S).
    --start-tolerance 20h --days 7 should union to nominal+164 h; windows
    tile only to nominal+148 h. CLI/API only (web any-time is exactly 12 h).
- 2026-12-25 15:03 IST (Claude, many days): windows of a day or more are searched as one stretch to the end of the
  last. Unit test `days_that_overlap_are_searched_without_a_break_to_the_very_end` has this case: 184 hours, to +164
  h.

### BUG-20261225-109 (P3, PR #41) — Possible-tab clicks race

- Status: RESOLVED (commit `c613859`)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-serve/src/web/app.js (choose())
- Wrong result: choose() awaits api.loadPossible() with no sequence
    token, only a route check. Click tab 2 then tab 3; if tab 2's fetch
    resolves last it overwrites chosen/map/panel back to tab 2.
- 2026-12-25 15:03 IST (Claude, many days): the newest click wins. Web check "Possible matches have a tab each…" holds
  the first tab's file back until the second is on show.

### BUG-20261225-110 (P3, PR #41) — Mixed flight sources reported as whole-day

- Status: RESOLVED (commit `d88e494`)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-core/src/app/many.rs (Fleet::info())
- Wrong result: all.source = Source::Day if any day used Day, even if
    other days used area downloads; web details then say "every flight that
    day" for a mixed search.
- 2026-12-25 15:03 IST (Claude, many days): `flights.mixed` is true then, and the page and the text output say so.
  Unit test `whole_days_and_areas_together_are_called_mixed`.

### BUG-20261225-111 (P3, PR #41) — Nationwide close rival gets no possible tabs

- Status: RESOLVED (commit `9413910`)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-core/src/app/nationwide.rs (find_area())
- Wrong result: another window's best within AMBIGUITY_MARGIN returns
    NeedsInput asking for --near before possible-pick runs; the rival
    plane/day appears only as a time in the message, no tab/map.
- 2026-12-25 15:03 IST (Claude, many days): the close matches of the nationwide search get a tab and map each, with
  the reason `other_time` and the advice to give a rough place. They come from the coarse nationwide search (still
  air, sea-level ground), which their page says. Test `nationwide_matches_on_two_days_are_shown`.

### BUG-20261225-116 (P3, PR #44) — Years under 1000 produce malformed ISO

- Status: RESOLVED (same commit as this entry)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-serve/src/web/start.js (readDay())
- Wrong result: year is not padded and Date.UTC maps 0-99 to the 1900s
    for validation. Node probe: 04/11/0099 → "99-11-04" (re-reading it
    fails), 04/11/0999 → "999-11-04", 29/02/0000 wrongly rejected
    (validated as 1900). The malformed value is handed to the engine.
- 2026-12-25 14:41 IST (Claude, interface): years are checked as written, and a year before 1900 is turned down with "Write the year as 26 or 2026." Web check "BUG-20261225-116 to 118".

### BUG-20261225-117 (P3, PR #44) — Two-digit year always 2000s, no future check

- Status: RESOLVED (same commit as this entry)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-serve/src/web/start.js (readDay())
- Wrong result: y = 2000 + +m[3], no bound in problem()/submit().
    04/11/99 → 2099-11-04 passes and would be submitted; a pre-2000
    recording typed dd/mm/yy or a typo'd future date silently searches the
    wrong century/day instead of being questioned.
- 2026-12-25 14:41 IST (Claude, interface): a date that hasn't happened yet is turned down in the form, so 04/11/99 says that 04/11/2099 hasn't happened yet and asks for the year. A year written in full works back to 1900. Same web check.

### BUG-20261225-118 (P3, PR #44) — dayFirst misses T-format/ranges, mangles filenames

- Status: RESOLVED (same commit as this entry)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-serve/src/web/when.js (dayFirst())
- Wrong result: node probe — "2026-11-04T09:15:25Z" and
    "2026-11-04-2026-11-05" unchanged (T is \w), but
    "file 2026-11-04.wav" → "file 04/11/26.wav" and invalid
    2026-13-45 → 45/13/26. Applied to free engine text, so ISO-T
    timestamps stay ISO against "day first everywhere" and date-named files
    quoted in messages get renamed. assets/viewer.html turns
    2026-11-04T… into 04/11/26T….
- 2026-12-25 14:41 IST (Claude, interface): `dayFirst` turns ISO times ("04/11/26 09:15:25 UTC") and ranges ("04/11/26 to 05/11/26"), and leaves names of files, paths, flight ids and dates that don't exist alone. The standalone report writes a space for the T. Same web check, with every case above.

### BUG-20261225-119 (P3, PR #42) — Home sample unlabelled for reduced-motion users

- Status: RESOLVED (same commit as this entry)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-serve/src/web/app.js (home())
- Wrong result: await show(data); if (mine !== route || still.matches)
    return; runs before the "showing" label is unhidden, and strip()
    returns nothing for home. With prefers-reduced-motion the sample
    result is drawn with no "Sample" label. Sample title also lost its
    Example: prefix, so a saved picture of a sample carries no marking.
- 2026-12-25 14:41 IST (Claude, interface): the welcome page's label is shown before the sample is drawn, moving or not, and reads "Sample, not your recording". With reduced motion the sample waits for its Play button. Saved pictures and films of a sample say so in their caption. Web check "BUG-20261225-119".

### BUG-20261225-120 (P3, PR #44) — Recorded filename contradicts "files keep ISO"

- Status: RESOLVED (same commit as this entry)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-serve/src/web/record.js
- Wrong result: name changed Recorded 2026-11-04 09.15.wav →
    Recorded 04-11-26 09.15.wav, while the PR body and docs/WEB.md say
    files keep 2026-11-04. Breaks name-sort chronology; risks filename-date
    parsers reading it as yy-mm-dd/mm-dd-yy.
- 2026-12-25 14:41 IST (Claude, interface): recordings made in the page are named "Recorded 2026-11-04 09.15.wav" again, so they sort by date. Web check "Record here".

### BUG-20261225-121 (P3, PR #38) — readme_shots.js silently no-ops on a typo'd name

- Status: RESOLVED (same commit as this entry)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: tools/readme_shots.js
- Wrong result: ONLY filters SHOTS and skips the banner, so
    node tools/readme_shots.js <url> locat exits 0 having taken nothing.
- 2026-12-25 14:41 IST (Claude, interface): an unknown name now lists the pictures there are and exits with 2 (tried with `locat`).

### BUG-20261225-W1 (P1) — On Windows every search among nearby flights stopped with "Access is denied"
- Status: RESOLVED (commit `5af75ec`, PR #39)
- Found: 2026-12-25 11:03 IST, by the owner, in the Windows app
- Where: `crates/dp-core/src/app/flights.rs` (`hold`)
- Wrong result: "Locking ...\data\adsb/area\lock: Access is denied. (os error 5)". Windows locks only a file that is open
  for reading or writing, and the lock file was opened for appending alone. Linux allows it, and CI ran only there. The
  page then advised checking the time zone.
- 2026-12-25 11:30 IST (Claude, flight data): the lock file is opened for reading too. With Windows added to CI and nothing
  else changed (`58f7f8c`), `a_change_to_the_area_store_waits_for_searches_reading_it` failed there with this same error;
  after the fix all 328 tests pass on Windows. The packaged app, on Windows, found the bundled example twice, with the
  download and from the cache; the Windows app workflow now does this before it publishes. No other file is locked. Renames
  and removals wait while another program holds the file (`files.rs`). A search that broke off gets advice about files or the
  connection (web check "A search that broke off gives advice about that").

### BUG-20261225-W2 (P2) — A phone recording with stray bytes at its end could not be opened
- Status: RESOLVED (same commit as this entry)
- Found: 2026-12-25 13:22 IST, on an iPhone Voice Memos recording
- Where: `crates/dp-core/src/audio/decode.rs` (`open`)
- Wrong result: "unrecognised container: end of stream" for an M4A that other players open. Three bytes followed its last
  box, and the MP4 reader took them for the start of another.
- 2026-12-25 13:33 IST (Claude): up to 7 bytes after the last whole box, too few for a box, are left out. Test
  `stray_bytes_after_the_last_box_are_left_out`; the recording itself now opens and all of it is read.
- 2026-12-25 14:45 IST (Claude, flight data): that test is now part of `stray_bytes_and_leading_padding_are_kept_from_the_reader`.

### BUG-20261225-112 (P2, PR #45) — Small trailing box + stray bytes still refused (residual W2)

- Status: RESOLVED (commit `3fdf390`)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-core/src/audio/decode.rs (boxes_only())
- Wrong result: the walk requires len - at >= 16 to examine a box, so a
    tail of (last box + stray) under 16 bytes is never consumed and
len - at >= 8 returns the file uncut. ftyp+moov+8-byte free box
3 stray bytes → same "unrecognised container: end of stream" refusal
W2 claimed fixed. Any last box of 8-12 bytes with 1-7 stray bytes hits it.
- 2026-12-25 14:45 IST (Claude, flight data): boxes are walked as long as 8 bytes, the least a box can be, are left. Test
  `stray_bytes_and_leading_padding_are_kept_from_the_reader` has last boxes of 8, 12 and 15 bytes with 0 to 7 stray bytes. An
  ffmpeg M4A with an 8-byte `free` box and 3 stray bytes was refused before and now decodes to the same samples as without.

### BUG-20261225-113 (P3, PR #45) — MP4 not starting with ftyp not cut (residual W2)

- Status: RESOLVED (commit `3fdf390`)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-core/src/audio/decode.rs (boxes_only())
- Wrong result: at == 0 && head[4..8] != b"ftyp" breaks with at = 0,
    file returned whole. An MP4/M4A starting with a legitimate
free/wide/skip/styp box plus stray tail bytes is still refused.
- 2026-12-25 14:45 IST (Claude, flight data): `free`, `skip`, `wide` and `styp` may come before `ftyp`. Cutting the tail wasn't enough: the reader (symphonia
  0.5.5) refuses every file with padding before `ftyp`, stray bytes or not, so the two are now read in the other order; all
  other bytes keep their place. An ffmpeg M4A with a `free` box in front, with and without stray bytes, was refused before
  and now decodes to the same samples as the plain file. Same test as 112. A file without any `ftyp` stays refused.

### BUG-20261225-114 (P3, PR #45) — Cut::seek diverges from File

- Status: RESOLVED (commit `3fdf390`)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-core/src/audio/decode.rs (Cut::seek)
- Wrong result: SeekFrom::End(d) with d < -len saturates to Ok(0)
    instead of erroring like std::fs::File; Start/Current beyond len
    unclamped. Whether symphonia seeks that way is unproven; likely harmless.
- 2026-12-25 14:45 IST (Claude, flight data): seeking to before the start is an error, and past the end is allowed and reads nothing, as with a file. Same test.

### BUG-20261225-115 (P3, PR #39) — Genuine permission errors delayed ~3 s per operation

- Status: RESOLVED (commit `4744544`)
- Found: 2026-12-25 13:45 IST, at main 4af8872
- Where: crates/dp-core/src/files.rs (held())
- Wrong result: retries on any Windows error 5/32/145, including real
    ACL/read-only failures waiting cannot mend; ingest_day stacks three
    such ops (~9 s) before failing. Final error still correct; delay only.
- 2026-12-25 14:45 IST (Claude, flight data): "access denied" is told at once when nothing can be written beside the file either, or the target is a
  read-only file; a file in use is still waited for. Windows test `what_the_user_may_not_change_is_told_at_once` denies
  access with icacls. Left: a file that alone is denied in a folder that isn't still takes 3 seconds, as Windows gives the
  same error for both.


### BUG-20261225-129 (P3, PR #47) — Outdoor-clips note cannot be repeated exactly as written
- Status: RESOLVED (commit `3033a4c`)
- Found: 2026-12-25 14:33 IST, at main `b0c817c`
- Where: docs/research/outdoor_recordings_2026-12-25.md ("Repeating it")
- Wrong result: clips were cut moved by up to 30 s at random and centres moved up to 2/5 km, but no per-clip start
  times, offsets or centre coordinates are listed, so the stated commands cannot reproduce the runs.
- 2026-12-25 14:47 IST (Claude): the note now lists, for each clip, the file, where it is cut, and the start time and centre of both
  searches. Centres are metres from the place in the clip's Zenodo record, so the volunteers' coordinates are not copied here.
  Proof: all 20 searches, run again from the table with the clips as cut before and a newly ingested flight log, gave the
  same answers. The clips themselves were not cut again.

### BUG-20261225-122 (P2, PR #48) — Download published from an unmerged PR
- Status: RESOLVED (commit `c9b52fb`)
- Found: 2026-12-25 14:33 IST, at PR #48 head `361e2d9`
- Where: `.github/workflows/mac-app.yml` and `windows-app.yml` (`publish.if`)
- Wrong result: a passing PR replaced the public pre-release zip before review and merge.
- 2026-12-25 17:25 IST (Claude): both workflows publish from `main` only. On this PR every `publish` job was skipped.

### BUG-20261225-123 (P2, PR #48) — App download goes stale after engine changes
- Status: RESOLVED (commit `c9b52fb`)
- Found: 2026-12-25 14:33 IST, at PR #48 head `361e2d9`
- Where: the same workflows (`paths`)
- Wrong result: only launcher changes led to a rebuild, so merged engine and site fixes never reached the downloads.
- 2026-12-25 17:25 IST (Claude): a push to `main` that touches the engine, site, assets, dependencies or launcher rebuilds, tests and publishes both. It can only be seen working after the merge.

### BUG-20261225-124 (P3, PR #48) — TEMPORARY quarantine screenshot step left in workflow
- Status: RESOLVED (commit `87fd8df`)
- Found: 2026-12-25 14:33 IST, at PR #48 head `361e2d9`
- Where: `.github/workflows/mac-app.yml` (`try`)
- Wrong result: every run opened a second copy and the Security settings, for pictures only used while the app was written.
- 2026-12-25 17:25 IST (Claude): removed. It showed that macOS 15 and 26 stop a downloaded copy with "Apple could not verify", as the README says, and that a copy marked as approved starts and serves the page on both.

### BUG-20261225-125 (P2, PR #48) — Takeover only checks port 8737, alternate-port server orphaned
- Status: RESOLVED (commit `b9dbef2`)
- Found: 2026-12-25 14:33 IST, at PR #48 head `361e2d9`
- Where: `tools/mac/Dopplerprint.applescript`
- Wrong result: after a forced quit with the server on another port, a second server started on the same data folder and the first could no longer be stopped.
- 2026-12-25 17:25 IST (Claude): the app looks for its server by program and data folder, not by port, and stops one left over before it starts. `tools/mac/smoke.sh` forces a quit with the server on 8738 (another has 8737) and checks that one new server remains.

### BUG-20261225-126 (P3, PR #48) — Pid file adoption can claim and kill an unrelated dopplerprint
- Status: RESOLVED (commit `b9dbef2`)
- Found: 2026-12-25 14:33 IST, at PR #48 head `361e2d9`
- Where: `tools/mac/Dopplerprint.applescript`
- Wrong result: a reused pid was adopted and killed on Quit, and a foreign server on 8737 was shown as the app's own.
- 2026-12-25 17:25 IST (Claude): there is no pid file any more, and a foreign server on 8737 makes the app use the next port. `tools/mac/smoke.sh` runs another `dopplerprint` beside the app and checks that Quit leaves it running.

### BUG-20261225-127 (P3, PR #48) — Quit kills without waiting and deletes the pid file first
- Status: RESOLVED (commit `b9dbef2`)
- Found: 2026-12-25 14:33 IST, at PR #48 head `361e2d9`
- Where: `tools/mac/Dopplerprint.applescript` (`on quit`)
- Wrong result: a server that was slow to stop was left running and could not be found again.
- 2026-12-25 17:25 IST (Claude): Quit waits up to 5 seconds and then forces it. `tools/mac/smoke.sh` checks that no server is left after Quit.

### BUG-20261225-128 (P3, PR #48) — macOS 11 claim vs newer-macOS-only first-open steps
- Status: RESOLVED (commit `8075521`)
- Found: 2026-12-25 14:33 IST, at PR #48 head `361e2d9`
- Where: README "On a Mac", `tools/mac/build.sh`
- Wrong result: the steps name settings that macOS 11 and 12 don't have, and neither was tested.
- 2026-12-25 17:25 IST (Claude): the app asks for macOS 13 or newer, where these steps apply. The README says that 15 and 26 are the ones tested.

### BUG-20261225-130 (P3, PR #48) — build.sh resolves a relative out folder after cd to repo root
- Status: RESOLVED (commit `8075521`)
- Found: 2026-12-25 14:33 IST, at PR #48 head `361e2d9`
- Where: `tools/mac/build.sh`
- Wrong result: run from another directory, it built into the repository instead of the caller's folder.
- 2026-12-25 17:25 IST (Claude): the folder is resolved before changing directory.

### BUG-20261225-131 (P3, PR #52) — Wholly future first window searched, future_from names day 1

- Status: RESOLVED (commit `86b3f6b`)
- Found: 2026-12-25 15:33 IST, at main e710a16
- Where: crates/dp-core/src/app/days.rs (Plan::new, lo > now && !p.windows.is_empty())
- Wrong result: start tomorrow --days 7 ±10 min: day 0 is included
    despite being future, future_from_utc is day 1, estimate counts 1 day
    searched. The future part is neither left out nor correctly named
    (residual of BUG-101).
- 2026-12-26 00:46 IST (Claude, many days): partly so. A start given for tomorrow is refused before any window is
  made, in the search and the estimate: "--start … is in the future" (run with `--days 7`, 10 minutes either side).
  What did get through was a time written in the file by a clock up to a day ahead. That asks for the start now. Test
  `a_file_from_the_future_asks_for_the_start`. A given start may still be up to 10 minutes ahead, for clocks that
  differ a little.

### BUG-20261225-132 (P3, PR #52) — Nationwide rivals not deduplicated; same flight can doubt itself

- Status: RESOLVED (commit `ddb3f88`)
- Found: 2026-12-25 15:33 IST, at main e710a16
- Where: crates/dp-core/src/app/nationwide.rs (find_area, each)
- Wrong result: every window's best within AMBIGUITY_MARGIN is retained
    with no dedup by flight set/track ids/clock. Overlapping windows
    finding the same flight at the same time give duplicate possible tabs
    and an other_time inconclusive result for one match (cf. run.rs
    comment that side-by-side windows often find the same flight).
- 2026-12-26 00:46 IST (Claude, many days): the same flights within 5 km, the smallest area looked at closely, are one
  match, and no longer put themselves in doubt. The same flights further apart are still two, since they give two
  places. Test `the_same_flights_over_the_same_spot_are_one_match`.

### BUG-20261225-133 (P3, PR #52) — Nationwide rival tabs silently cap at MAX

- Status: RESOLVED (commit `ddb3f88`)
- Found: 2026-12-25 15:33 IST, at main e710a16
- Where: crates/dp-core/src/app/nationwide.rs (message), rivals.rs (take(MAX))
- Wrong result: message says flights at each.len() times fit equally
    well, but only MAX get a tab/map and the omission is not stated,
    overclaiming "a tab and map each" (residual of BUG-111).
- 2026-12-26 00:46 IST (Claude, many days): with more than five the message ends "The best 5 are shown." No test has
  six.

### BUG-20261225-134 (P3, PR #52) — Disk-refused rerun without start resubmits with no estimate/allowance

- Status: RESOLVED (commit `5af25dc`)
- Found: 2026-12-25 15:33 IST, at main e710a16
- Where: crates/dp-serve/src/web/scope.js (form()/unseen()), form.js (submit)
- Wrong result: ordinary tight search, empty start, after a disk refusal:
    form() is null so unseen() is false and submit validation does not
    require start; pressing Locate resubmits without estimate or allowance
    despite the "fill in the start time" text (residual of BUG-104/105).
- 2026-12-26 00:46 IST (Claude, many days): such a search asks for the start and doesn't go before it. Choosing
  another recording lifts that. Web check "An unknown date comes back…".

### BUG-20261225-135 (P3, PR #52) — Future-truncated stretch labelled as a whole missing UTC date

- Status: RESOLVED (commit `86b3f6b`)
- Found: 2026-12-25 15:33 IST, at main e710a16
- Where: crates/dp-core/src/app/days.rs (keep())
- Wrong result: "whole" is judged on windows left after future
    truncation. Any-time from today noon UTC, now 13:00: remaining
    00:00-14:00 windows with no flight data are labelled simply today's
    date in skipped, implying the whole date lacked data though
    14:00 onward is future (residual of BUG-107).
- 2026-12-26 00:46 IST (Claude, many days): a date with hours still to come is named by its times. Test
  `a_missing_day_that_isnt_over_is_named_by_its_times` has this case.

### BUG-20261225-136 (P3, PR #52) — Duplicate-hit retention unbounded

- Status: RESOLVED (commit `ddb3f88`)
- Found: 2026-12-25 15:33 IST, at main e710a16
- Where: crates/dp-core/src/app/run.rs (KEPT retention, take_while)
- Wrong result: every hit whose flight set is among the first six
    distinct sets is kept, so hundreds of windows finding the same flight
    retain hundreds of rankings (memory + possible::pick() sort), where
    six were kept before. Same set in different track_ids order also
    counts as distinct.
- 2026-12-26 00:46 IST (Claude, many days): at most six different sets of flights, in any order, and six repeats of
  them. The first match that differs from the best is always kept, since it can put the best in doubt. Test
  `many_searches_that_find_the_same_flight_are_not_all_kept`.

### BUG-20261225-137 (P3, PR #52) — Nationwide possible report understates "Flights compared"

- Status: RESOLVED (commit `ddb3f88`)
- Found: 2026-12-25 15:33 IST, at main e710a16
- Where: crates/dp-core/src/app/rivals.rs (tracks_considered = tracks.len() after retain)
- Wrong result: tracks are filtered to the candidate's own ids before
    counting, so a nationwide rival's page can claim 1-2 flights compared
    though the nationwide search considered far more.
- 2026-12-26 00:46 IST (Claude, many days): the count is of all flights the nationwide search compared, for that
  stretch on a match's own page and in total on the search's. Test `nationwide_matches_on_two_days_are_shown`.

### BUG-20261225-138 (P3, PR #49) — dayFirst still renames spaced filenames with unlisted extensions

- Status: RESOLVED (commit `cf7327d`)
- Found: 2026-12-25 15:33 IST, at main e710a16
- Where: crates/dp-serve/src/web/when.js (dayFirst DATE regex)
- Wrong result: node probe of patch code — "2026-11-04 recording.mov"
    -> "04/11/26 recording.mov", likewise .txt/.aiff/.jpg; only listed
    extensions are protected (residual of BUG-118).
- 2026-12-26 00:46 IST (Claude, many days): a date followed by one word with any ending of 2 to 5 letters or digits is
  a file name, unless the ending is a website's, as in "from adsb.lol". A name with several words after the date can't
  be told from a sentence and still turns. Web check "BUG-20261225-116 to 118…".

### BUG-20261225-139 (P3, PR #49) — readme_shots.js prototype names still silently no-op

- Status: RESOLVED (commit `897b474`)
- Found: 2026-12-25 15:33 IST, at main e710a16
- Where: tools/readme_shots.js line 50 (!SHOTS[ONLY], SHOTS a plain object line 16)
- Wrong result: node tools/readme_shots.js <url> toString (also
    constructor/proto/hasOwnProperty) passes the guard, takes nothing,
    exits 0 (residual of BUG-121; node probe confirms !!SHOTS[k]).
- 2026-12-26 00:46 IST (Claude, many days): only the names of pictures count now. `toString` lists the pictures and
  exits with 2 (tried).

### BUG-20261225-140 (P3, PR #48) — PR description still claims macOS test-suite CI
- Status: RESOLVED (commit `96231a2`)
- Found: 2026-12-25 16:33 IST, at PR #48 head `7ecbded`
- Where: PR #48 description
- Wrong result: it said that CI runs the test suite on macOS, which `701e0f0` had dropped.
- 2026-12-25 17:25 IST (Claude): the description is corrected. The suite passed once on macOS, at `8075521`.

### BUG-20261225-141 (P3, PR #48) — build.sh missing arguments crash on unbound variable
- Status: RESOLVED (commit `96231a2`)
- Found: 2026-12-25 16:33 IST, at PR #48 head `7ecbded`
- Where: `tools/mac/build.sh`
- Wrong result: missing arguments ended in "unbound variable" instead of the usage message.
- 2026-12-25 17:25 IST (Claude): anything but two arguments prints the usage. Tried without any and with `compile` alone.

### BUG-20261225-142 (P3, PR #48) — smoke.sh missing arguments crash on unbound variable
- Status: RESOLVED (commit `8e43ce2`)
- Found: 2026-12-25 17:33 IST, at PR #48 head `4045cf6`
- Where: `tools/mac/smoke.sh`
- Wrong result: missing arguments ended in "unbound variable" instead of the usage line.
- 2026-12-25 18:45 IST (Claude): anything but three arguments prints the usage. Tried with none and with one.

### BUG-20261225-143 (P3, PR #48) — vendored tiny_http SSL features cannot compile
- Status: RESOLVED (commit `8e43ce2`)
- Found: 2026-12-25 17:33 IST, at PR #48 head `4045cf6`
- Where: `vendor/tiny_http/Cargo.toml`
- Wrong result: it declared two HTTPS features without the libraries they need, so switching one on could not compile.
- 2026-12-25 18:45 IST (Claude): the features are gone, as the app doesn't use them. The dp-serve tests pass.

### BUG-20261225-W3 (P2) — Now and then the page never gets one of its files and stays at "Loading the map"
- Status: RESOLVED (commit `4045cf6`)
- Found: 2026-12-25 16:52 and 17:21 IST, by the Windows app check on PR #48 (`map.js` still loading after 60 seconds)
- Where: tiny_http 0.12, `src/util/task_pool.rs` (`spawn`)
- Wrong result: a thread woken for one connection still counted as free for the next one. The second connection then waited until
  another closed, and browsers keep theirs open. On all systems, in every version since the first web server.
- 2026-12-25 17:25 IST (Claude): a copy of the library in `vendor/tiny_http` counts the tasks already queued. New test
  `connections_opened_together_are_all_answered`: without the fix it stops in the 2nd of 40 rounds, with it all 40 pass, 8 runs of 8.

### BUG-20261225-W4 (P3) — The test for stopping a search fails on a slow computer
- Status: RESOLVED (same commit as this entry)
- Found: 2026-12-25 18:48 IST, by CI on Windows, PR #48
- Where: `crates/dp-serve/tests/http.rs` (`deleting_a_recording_being_analysed_stops_the_search`)
- Wrong result: it stopped the running search and then deleted the waiting one, which could have started by then (202, not 200).
  The server was right.
- 2026-12-25 18:52 IST (Claude): the test deletes the waiting one first, while the other still runs.

### BUG-20261225-144 (P3, PR #48) — W4 test still assumes the first job starts within 100 ms
- Status: RESOLVED (commit `6829d53`)
- Found: 2026-12-25 19:33 IST, at PR #48 head `9d4add8`
- Where: `crates/dp-serve/tests/http.rs` (`deleting_a_recording_being_analysed_stops_the_search`)
- Wrong result: on a slow computer the first job could still be queued after 100 ms, and deleting it answered 200, not 202.
- 2026-12-25 19:45 IST (Claude): the test waits, up to 10 seconds, until the job is running.

### BUG-20261225-145 (P3, PR #48) — vendored tiny_http still advertises a nonexistent ssl feature
- Status: RESOLVED (commit `6829d53`)
- Found: 2026-12-25 19:33 IST, at PR #48 head `9d4add8`
- Where: `vendor/tiny_http/src/lib.rs`
- Wrong result: asking the copy for HTTPS told the caller to switch on a feature that it no longer has.
- 2026-12-25 19:45 IST (Claude): the message now says that this copy has no HTTPS. The unused files stay, so that the copy is easy to compare with the original.

### BUG-20261225-146 (P3, PR #48) — vendored tiny_http ssl field doc still promises SSL

- Status: RESOLVED (commit `21b38fa`)
- Found: 2026-12-25 20:33 IST, at PR #48 head a8e2786
- Where: vendor/tiny_http/src/lib.rs:178-189 (ServerConfig.ssl
    doc, SslConfig), mod ssl at line 124
- Wrong result: BUG-145 fixed the error message, but the public doc
    still says "If Some, then the server will use SSL to encode the
    communications" while passing Some(...) always errors ("This
    copy of tiny_http has no HTTPS"). dp-serve never sets it, so the
    app is unaffected; the vendored API doc still advertises HTTPS
    the copy cannot provide.
- 2026-12-26 00:46 IST (Claude, many days): `ServerConfig.ssl` and `SslConfig` say that this copy has no HTTPS and
  that the field stays `None`.

### BUG-20261226-01 (P3, PR #53) — metadata start time shifts 1 hour in the fall-back repeated hour
- Status: RESOLVED (commit `00bf91e`)
- Found: 2026-12-26 00:21 IST, at PR #53 head `95c69cb`
- Where: `crates/dp-serve/src/web/when.js`, `look.js`
- Wrong result: a moment in an hour that comes twice was shown and sent an hour off.
- 2026-12-26 00:42 IST (Claude): the wall time and the offset sent now both come from the moment itself (`isoAt`), and so does the time of "Record here" and "Use that time". One correction to the report: 2026-10-25T00:30Z in London is 01:30 +01:00, as the clocks go back at 01:00Z. Proof: the web check "BUG-20261226-01".

### BUG-20261226-02 (P3, PR #53) — "covers both" tolerance is only 15 minutes when the length is unknown
- Status: RESOLVED (commit `00bf91e`)
- Found: 2026-12-26 00:21 IST, at PR #53 head `95c69cb`
- Where: `crates/dp-serve/src/web/look.js`
- Wrong result: the page said that start and end were covered when they might not be.
- 2026-12-26 00:42 IST (Claude): the browser's own length is used when the engine has none. With neither, the page says that the length isn't known and to set the start earlier if the time is the end. Proof: the web check "BUG-20261226-02".

### BUG-20261226-03 (P3, PR #53) — superseded /api/look uploads are never cancelled
- Status: RESOLVED (commit `00bf91e`)
- Found: 2026-12-26 00:21 IST, at PR #53 head `95c69cb`
- Where: `crates/dp-serve/src/web/look.js`, `crates/dp-serve/src/http.rs`
- Wrong result: files already replaced were still saved and listened to.
- 2026-12-26 00:42 IST (Claude): the page calls off its old request; the server stops saving a replaced file, skips listening to it, and takes at most 4 looks at once. A file already being listened to is finished. Proof: `a_newer_look_replaces_the_pages_older_one_and_the_rest_are_limited` and the web check "BUG-20261226-03".

### BUG-20261226-04 (P3, PR #53) — truncated bext chunk reads its date/time from the following chunk
- Status: RESOLVED (commit `3a753e0`)
- Found: 2026-12-26 00:21 IST, at PR #53 head `95c69cb`
- Where: `crates/dp-core/src/app/filetime.rs`
- Wrong result: a made-up time could be filled in.
- 2026-12-26 00:42 IST (Claude): a chunk under 338 bytes is passed over, and one without a valid time no longer ends the search. Proof: `broadcast_wav_time_has_no_zone`.

Answers to the "Needs verification" list of 2026-12-26 00:21 IST (2026-12-26 00:42 IST, Claude): the `(UTC)` form of an AudioMoth comment is read, and now has a
test. An AudioMoth comment now wins whatever the order of the tags (`3a753e0`). A time zone chosen before the file is kept, and pass times are held
within the recording (`00bf91e`, `3a753e0`). "Give or take" was already left alone when someone changed it after the fill (`clear` in `look.js`).

### BUG-20261226-R1 (P2) — One damaged spot makes a recording unusable, or crashes the decoder
- Status: RESOLVED (commit `a8ca900`)
- Found: 2026-12-26, by the robustness thread, trying to break the app
- Where: `crates/dp-core/src/audio/decode.rs`
- Wrong result: in 900 damaged copies of 15 files, AAC was refused for one bad packet, 21 of 60 MKV files panicked in symphonia, files cut short were refused, and absurd sample values crashed the pass finder.
- 2026-12-26 01:50 IST (Claude, robustness): damaged packets become silence of the same length, cut-short files give the sound they have, and what stays unreadable is said plainly. Proof: the new tests in `audio/tests.rs`.

### BUG-20261226-R2 (P2) — Opus in an MP4 is 0.29 s late
- Status: RESOLVED (commit `a8ca900`)
- Found: 2026-12-26, by the robustness thread, trying to break the app
- Where: `crates/dp-core/src/audio/priming.rs`
- Wrong result: the pre-skip was read with its bytes in the wrong order, which shifts every pass.
- 2026-12-26 01:50 IST (Claude, robustness): read in the order MP4 uses. The length now equals the Ogg and WebM copies of the same sound. Proof: the pre-skip test in `audio/priming.rs`.

### BUG-20261226-R3 (P3) — Opus recordings take very long to read
- Status: RESOLVED (commit `ef901a8`)
- Found: 2026-12-26, by the robustness thread, trying to break the app
- Where: opus-decoder 0.1.1, `celt/kiss_fft.rs`
- Wrong result: 8 s for 40 s of sound, because its Fourier transform was a plain sum.
- 2026-12-26 01:50 IST (Claude, robustness): a copy in `vendor/opus-decoder` uses rustfft: 0.1 s, within 1.5e-5 of libopus.

### BUG-20261226-R4 (P2) — A lost connection ends the search, and what was fetched is read again
- Status: RESOLVED (commit `2df8327`)
- Found: 2026-12-26, by the robustness thread, trying to break the app
- Where: `crates/dp-core/src/app/{http,fetch,flights}.rs`, `dem/download.rs`, `weather/openmeteo.rs`
- Wrong result: a drop of a few seconds failed a download of hundreds of MB; a sign-in page could be kept as data; stopping did nothing during a download; a slow line hit a total time limit.
- 2026-12-26 01:50 IST (Claude, robustness): downloads wait up to about two minutes, say so, go on from the same byte, check what they get and stop when told. Tried on real adsb.lol data with the connection cut for 14 s, and with the app killed: the next search went straight to the missing tracks. Proof: the tests in `app/http.rs` and `dem/download.rs`.

### BUG-20261226-R5 (P2) — A full disk gives raw system errors and can stop the server
- Status: RESOLVED (commit `2df8327` and `360c381`)
- Found: 2026-12-26, by the robustness thread, trying to break the app
- Where: `crates/dp-core/src/app/{cache,trouble}.rs`, `crates/dp-serve/src/jobs/store.rs`
- Wrong result: "os error 28", a search that never ended for the page, and a panic when the log could not be written.
- 2026-12-26 01:50 IST (Claude, robustness): free space is checked before downloading and shown with the search's needs; a full disk is named; the server goes on and recordings can still be deleted. Tried on a 700 MB disk. Proof: `app::trouble::tests`, `a_search_ends_for_the_page_even_when_nothing_can_be_saved`, the web check about a disk without room.

### BUG-20261226-R6 (P2) — A crash or power cut can hide a recording
- Status: RESOLVED (commit `360c381`)
- Found: 2026-12-26, by the robustness thread, trying to break the app
- Where: `crates/dp-serve/src/jobs/store.rs`, `upload.rs`
- Wrong result: a half-written `job.json` made the recording vanish from the list, half uploads stayed on disk, and an upload cut off was searched as if whole.
- 2026-12-26 01:50 IST (Claude, robustness): files are flushed before they replace the old one, a damaged one is rebuilt with a message, half uploads are cleared or refused. Proof: `what_a_crash_leaves_is_cleared_up_or_saved`, `an_upload_that_was_cut_off_is_not_kept`.

### BUG-20261226-R7 (P2) — Starting the app twice lets two servers change the same recordings
- Status: RESOLVED (commit `360c381`)
- Found: 2026-12-26, by the robustness thread, trying to break the app
- Where: `crates/dp-serve/src/lib.rs`
- Wrong result: the second start marked the running search as broken off.
- 2026-12-26 01:50 IST (Claude, robustness): one server per jobs folder, on a file lock; the second start opens the first. Proof: `a_second_server_on_the_same_recordings_says_where_the_first_is`.

### BUG-20261226-05 (P3, PR #55) — dayFirst still renames filenames whose ending is 1, 6+ or all-digit characters
- Status: RESOLVED (commit `50b6379`)
- Found: 2026-12-26 01:44 IST, at main `47baaa9`
- Where: `crates/dp-serve/src/web/when.js`
- Wrong result: "2026-11-04 recording.backup", "2026-11-04 a.x" and "2026-11-04 recording.123456" were turned into 04/11/26.
- 2026-12-26 02:00 IST (Claude, robustness): an ending may have any length. A word without a letter ("3.5"), one that ends in a full stop ("e.g.") and the websites named still count as text. Names of several words still turn. Proof: the web check "BUG-20261225-116 to 118", with the three names added.

### BUG-20261226-06 (P3, PR #55) — nationwide rival message counts matches but says "times searched"
- Status: RESOLVED (commit `5ee5b94`)
- Found: 2026-12-26 01:44 IST, at main `47baaa9`
- Where: `crates/dp-core/src/app/nationwide.rs`
- Wrong result: "flights at 2 of the times searched" although three or more times fit.
- 2026-12-26 02:00 IST (Claude, robustness): it now says "2 different matches". Proof: `the_same_flights_over_the_same_spot_are_one_match`.

### BUG-20261226-07 (P3, PR #53) — a look refused with 503 silently fills nothing and says nothing
- Status: RESOLVED (commit `af08db0`)
- Found: 2026-12-26 01:44 IST, at main `47baaa9`
- Where: `crates/dp-serve/src/web/look.js`
- Wrong result: with four other checks under way, no start time was filled in and nothing said why.
- 2026-12-26 02:00 IST (Claude, robustness): the page says that it waits, asks again for up to 30 seconds, and then shows the engine's reason. Other answers of the engine, such as a full disk, are shown too. Proof: the web check "BUG-20261226-07".

### BUG-20261226-R8 (P2) — One damaged file in the flight cache blocks its date for good
- Status: RESOLVED (commit `82bf28d`)
- Found: 2026-12-26, by the robustness thread, damaging a real cache file by file
- Where: `crates/dp-core/src/adsb/manifest.rs`, `ingest.rs`, `crates/dp-core/src/files.rs`
- Wrong result: after a file was cut short or blanked, as a power cut can do, every search of that date ended with "Parquet error: Invalid Parquet file. Corrupt footer". A blank manifest blocked the other dates too.
- 2026-12-26 02:30 IST (Claude, robustness): such a day counts as missing and is fetched again, using the tracks still there; new files are flushed before they get their final name. Tried on real data: with one file cut in half, the next search fetched 0.14 GB and found the plane. Damaged ground heights and aircraft tables already mended themselves. Damage in the middle of a file is still only reported. Proof: `a_damaged_day_counts_as_missing_and_leaves_the_others`.

### BUG-20261226-R9 (P3) — A place name that can't be looked up ends in a raw network error
- Status: RESOLVED (commit `6f2a079`)
- Found: 2026-12-26, by the robustness thread, at main `f418d29`
- Where: `crates/dp-core/src/app/geocode.rs`
- Wrong result: "GET https://nominatim.openstreetmap.org/search: CONNECT proxy failed", without a word on how to go on.
- 2026-12-26 02:55 IST (Claude, robustness): the message says that latitude,longitude needs no look-up. Names over 300 characters are turned down without asking the server. Proof: `parses_nominatim_and_serves_from_cache`.

### BUG-20261226-R10 (P3) — The command line lists an unmatched pass as an unknown aircraft at 0 Hz
- Status: RESOLVED (commit `6f2a079`)
- Found: 2026-12-26, by the robustness thread, at main `f418d29`
- Where: `crates/dp-core/src/app/text.rs`
- Wrong result: "unknown closest … tone 0 Hz match z 0.0" for a pass that no flight fits. The site had it right.
- 2026-12-26 02:55 IST (Claude, robustness): it says "no flight searched fits it". Proof: `a_pass_without_a_flight_claims_none`.

### BUG-20261226-R11 (P3) — A stereo recording with one channel reversed counts as silent
- Status: RESOLVED (commit `8b59f12`)
- Found: 2026-12-26, by the robustness thread, at main `f418d29`
- Where: `crates/dp-core/src/audio/packet.rs`, `crates/dp-serve/src/web/trim.js`
- Wrong result: the two channels cancel each other out in the mean, so nothing is heard, shown or kept when a part is cut out.
- 2026-12-26 02:55 IST (Claude, robustness): the loudest channel is used when the mean is 20 dB below it. The sample with one channel reversed is now found at the same place as the original. Proof: `channels_that_cancel_out_leave_the_louder_one` and the web check "BUG-20261226-R11".

Tried on the same day without finding anything wrong: a 3-hour recording (4 minutes, 0.9 GB of memory), 0.05 s and 1 s of sound, silence, a constant level,
one steady tone, noise, 4 kHz and 192 kHz sampling, 60 dB too loud, 70 dB too quiet, and some 30 malformed requests to the server.

### BUG-20261226-08 (P2, PR #56) — damaged flight-cache day still counts whole after first check in a running server
- Status: RESOLVED (commit `c38cda8`)
- Found: 2026-12-26 02:44 IST, at main `f418d29`
- Where: `crates/dp-core/src/adsb/manifest.rs`
- Wrong result: a file damaged after the first check was reported as corrupt until the app was restarted.
- 2026-12-26 03:15 IST (Claude, robustness): the size and time of every file are compared, and a change has them all checked again. Proof: `a_damaged_day_counts_as_missing_and_leaves_the_others`.

### BUG-20261226-09 (P2, PR #56) — chunked sign-in page can be spliced into a resumed download
- Status: RESOLVED (commit `4c5fb54`)
- Found: 2026-12-26 02:44 IST, at main `f418d29`
- Where: `crates/dp-core/src/app/http.rs`
- Wrong result: the start of a page and the end of the file could be kept as one good file.
- 2026-12-26 03:15 IST (Claude, robustness): an answer that gives no length goes to a file of its own that is never resumed. Proof: `a_page_without_a_length_is_not_gone_on_with`.

### BUG-20261226-10 (P3, PR #56) — damaged packet's silence is the previous packet's length
- Status: RESOLVED (commit `e81f245`)
- Found: 2026-12-26 02:44 IST, at main `f418d29`
- Where: `crates/dp-core/src/audio/decode.rs`
- Wrong result: later sound moved when the first packet was damaged or packets differ in length.
- 2026-12-26 03:15 IST (Claude, robustness): the silence follows the packet's own length, measured by a good packet; damaged ones at the start are made up for at the first good one. Proof: `silence_lasts_as_long_as_the_packet_it_stands_for`, `damaged_spots_become_silence_of_the_same_length`.

### BUG-20261226-11 (P3, PR #56) — raw archive deleted on any non-disk-full ingest error
- Status: RESOLVED (commit `1833c00`)
- Found: 2026-12-26 02:44 IST, at main `f418d29`
- Where: `crates/dp-core/src/app/fetch.rs`, `adsb/ingest.rs`
- Wrong result: a good archive of gigabytes was fetched again.
- 2026-12-26 03:15 IST (Claude, robustness): it is deleted only when reading it failed or it holds no traces. Proof: `a_damaged_archive_is_told_from_a_store_that_cannot_be_written`.

### BUG-20261226-12 (P2, PR #56) — salvaged recording can be deleted on next restart
- Status: RESOLVED (commit `055e707`)
- Found: 2026-12-26 02:44 IST, at main `f418d29`
- Where: `crates/dp-serve/src/jobs/store.rs`
- Wrong result: the sound was deleted when the disk was full at the start before; a folder without sound stayed for good.
- 2026-12-26 03:15 IST (Claude, robustness): a renamed job.json is salvaged again, and a folder without sound is cleared. A job.json that another program holds is left alone. Proof: `a_saved_recording_outlives_the_next_restart`.

### BUG-20261226-13 (P3, PR #56) — WorkDir claim race and same-pid collision delete active work
- Status: RESOLVED (commit `c741e9e`)
- Found: 2026-12-26 02:44 IST, at main `f418d29`
- Where: `crates/dp-core/src/files.rs`
- Wrong result: work in progress could be deleted.
- 2026-12-26 03:15 IST (Claude, robustness): folders are claimed one at a time under a lock and each has a name of its own. Proof: `work_left_behind_is_cleared_up_and_work_in_progress_is_not`, with 8 threads.

### BUG-20261226-14 (P3, PR #56) — dayFirst still turns "2026-11-04 a.x." at sentence end
- Status: RESOLVED (commit `4363c1b`)
- Found: 2026-12-26 02:44 IST, at main `f418d29`
- Where: `crates/dp-serve/src/web/when.js`
- Wrong result: the date in a file name was turned.
- 2026-12-26 03:15 IST (Claude, robustness): a full stop after the ending no longer matters; e.g., i.e., a.m., p.m. and u.s. are named instead. Proof: the web check "BUG-20261225-116 to 118".

Answers to two points of the "Needs verification" list of 2026-12-26 02:44 IST (2026-12-26 03:15 IST (Claude, robustness)): the changed file of opus-decoder now says that it was changed. The page's
own spectrogram shows each pitch relative to its own usual level, so the mean instead of the sum changes nothing in it.

### BUG-20261226-23 (P3, PR #57) — orphaned .unsure download never cleaned up
- Status: RESOLVED (commit `650163a`)
- Found: 2026-12-26 03:33 IST, at PR #57 head `13e2c61`
- Where: `crates/dp-core/src/app/http.rs`
- Wrong result: an app killed in the middle of a download without a length left a file of up to gigabytes for good.
- 2026-12-26 03:56 IST (Claude, robustness): the next download of the same file removes it first. Proof: `a_page_without_a_length_is_not_gone_on_with`.

### BUG-20261226-31 (P3, PR #61) — duplicate detection misses same-batch and restored duplicates
- Status: RESOLVED (commit `1af7f86`)
- Found: 2026-12-26 03:33 IST, at PR #61 head `98438bd`
- Where: `web/several.js` known()
- Wrong result: two copies in one folder, or a file whose row came back after a reload, were searched twice, while different recordings with the same name, size and time were refused.
- 2026-12-26 11:00 IST (Claude, thread "Locate many recordings at once"): files with the same name, size and time are compared by their bytes in three places (start, middle, end). A row that came back has no bytes to compare, so there the first three decide. Copies in different subfolders count once. Proof: the web check "BUG-20261226-31 to 35".

### BUG-20261226-32 (P3, PR #61) — cancel/send race on the several-recordings page
- Status: RESOLVED (commit `1af7f86`)
- Found: 2026-12-26 03:33 IST, at PR #61 head `98438bd`
- Where: `web/several.js` rest(), send()
- Wrong result: pressing Search before "Don't search the rest" had finished could send rows that were then deleted, or let them escape.
- 2026-12-26 11:00 IST (Claude, thread "Locate many recordings at once"): nothing can be sent until the rest is taken back. A search that began in that moment stays in the table as a stopped one. Proof: the web check "BUG-20261226-31 to 35".

### BUG-20261226-33 (P3, PR #61) — dropped-folder truncation at 5,000 files is silent
- Status: RESOLVED (commit `1af7f86`)
- Found: 2026-12-26 03:33 IST, at PR #61 head `98438bd`
- Where: `web/files.js`, `web/several.js` add()
- Wrong result: recordings beyond the limit went missing without a word.
- 2026-12-26 11:00 IST (Claude, thread "Locate many recordings at once"): the page says that only the first 5,000 were read. The folder picker needs no limit, as the browser has already made the list; the table's limit of 100 counts there too, and is said. Proof: the web check "BUG-20261226-31 to 35".

### BUG-20261226-34 (P3, PR #61) — deleted-job ids resurrect from localStorage; restored rows can exceed 100
- Status: RESOLVED (commit `1af7f86`)
- Found: 2026-12-26 03:33 IST, at PR #61 head `98438bd`
- Where: `web/several.js` follow()
- Wrong result: the row of a deleted recording came back and vanished at every reload.
- 2026-12-26 11:00 IST (Claude, thread "Locate many recordings at once"): its id is forgotten, and at most 100 are read back. Proof: the web check "BUG-20261226-31 to 35".

### BUG-20261226-35 (P3, PR #61) — files dropped with no engine silently discarded
- Status: RESOLVED (commit `1af7f86`)
- Found: 2026-12-26 03:33 IST, at PR #61 head `98438bd`
- Where: `web/several.js`, `web/app.js` many()
- Wrong result: the selection vanished.
- 2026-12-26 11:00 IST (Claude, thread "Locate many recordings at once"): files dropped before the engine has answered wait for it. Without an engine the page says they weren't added. Proof: the web check "BUG-20261226-31 to 35".

### BUG-20261226-C1 (P3) — a traced line runs on after the plane has faded
- Status: RESOLVED (in the commit that adds this entry)
- Found: 2026-12-26 16:57 IST by the owner, on a real recording (phone clip N451EE_R45), in the released engine
- Where: `crates/dp-core/src/events/track.rs`: the tracker follows sound above its usual level, and gusts raise every pitch
- Wrong result: the line ended at 0:28, though the plane fades at about 0:23.
- 2026-12-26 (Claude, thread "Stop curves running past the plane"): ends are cut back to where the tone last stood out from the pitches beside it (`events/ends.rs`).
  On 44 real recordings, each with two setups: 39 right before and after, 19 wrong before and 17 after; better with the time known to 10 s, slightly worse at 2 minutes. It doesn't change the
  answer for the owner's recording, which was decided by the chance check ([measurements](docs/research/line_ends_2026-12-26.md)).
  Proof: `a_line_ends_where_the_plane_fades_not_where_the_wind_does`, `only_a_lasting_fade_at_the_end_counts`.

### BUG-20261226-15 (P2, PR #58) — the same sound can back itself
- Status: RESOLVED (commit `8b754eb`)
- Found: 2026-12-26 02:44 IST, at PR #58 head 1b7a97b
- Where: dp-core/app/together.rs refuse (no dedup), dp-serve/http.rs known() (dedups only by job source id); docs/WEB.md claims "the same sound twice" is refused
- Trigger: locate a.wav --also "a.wav@<same start>", a copy of the file, or re-uploading the same audio in the web UI
- Wrong result: identical evidence counted twice — score and passes double, both copies pass the decoy check, backed > 1 bypasses the weak-fit branch and mirror logic. Needs content identity (hash), not path/source.
- 2026-12-26 20:38 IST (Claude, beta release thread): the samples are compared, whatever the file is called, and a second copy is refused with both names. Proof: the last part of `recordings_of_one_spot_are_searched_as_one`.

### BUG-20261226-16 (P2, PR #58) — a phone can't tell this computer from an impostor
- Status: RESOLVED (commit `4c73dfb`)
- Found: 2026-12-26 02:44 IST, at PR #58 head 1b7a97b
- Where: dp-serve/phone.rs certificate (self-signed per switch-on, no fingerprint shown/pinned), web/phone.js (instructs clicking through "connection isn't private", checking only IP:port)
- Trigger: attacker on the same network spoofs the shown IP:port with their own self-signed cert
- Wrong result: indistinguishable warning; attacker reads the /open/<secret> path and gains see/search/delete (in fact everything the page can do) until toggled off. UI warns "only on a network you trust", but WEB.md's "how it is kept safe" overstates safety against an active LAN attacker.
- 2026-12-26 20:38 IST (Claude, beta release thread): a certificate that nobody vouches for can't rule this out, so the page now shows its SHA-256 fingerprint to compare with the one on the phone, and docs/WEB.md says plainly that someone active on the same network could learn the secret. The risk stays for a person who doesn't compare. Proof: `a_phone_gets_in_over_https_with_the_code_only_while_it_is_on`. How phones show the fingerprint was not tried on a real one.

### BUG-20261226-17 (P3, PR #58) — bench_together reuses results of another build
- Status: RESOLVED (commit `70b1596`)
- Found: 2026-12-26 02:44 IST, at PR #58 head 1b7a97b
- Where: tools/bench_together.py cache key (setup/k/seed/n/arm only)
- Trigger: rerun after code or clip changes
- Wrong result: old JSON (possibly mismatched result.geojson) reused; printed summary also lacks the research table's medians/farthest/mirror counts, so S1 numbers are not reproducible from the tool alone.
- 2026-12-26 20:38 IST (Claude, beta release thread): the name of a kept run holds a hash of the build, the sounds and every argument, and the summary gives the median, the farthest and how often the mirror spot wasn't ruled out. The tables in the research note were made with the tool as it was.

### BUG-20261226-18 (P3, PR #58) — --also misreads names with an @
- Status: RESOLVED (commit `8b754eb`)
- Found: 2026-12-26 02:44 IST, at PR #58 head 1b7a97b
- Where: dp-core/app/together.rs Also::from_str (splits on last @ unless whole string is an existing file)
- Trigger: not-yet-existing filename containing @, or a file literally named x.wav@2026-… given as FILE@START
- Wrong result: wrong path/start, or start silently ignored and metadata time used.
- 2026-12-26 20:38 IST (Claude, beta release thread): Proof: `a_name_with_an_at_sign_isnt_taken_for_a_start`. When both readings are existing files, it asks for one to be renamed.

### BUG-20261226-19 (P3, PR #58) — turning the phone's address off lets a running upload finish
- Status: RESOLVED (commit `4c73dfb`)
- Found: 2026-12-26 02:44 IST, at PR #58 head 1b7a97b
- Where: dp-serve/phone.rs Switch::off (only unblocks accept loop)
- Trigger: phone mid-upload or DELETE when switched off (or off→on rotation)
- Wrong result: already-accepted request threads run to completion and enqueue; "off" is not immediate revocation.
- 2026-12-26 20:38 IST (Claude, beta release thread): every request asks whether the address is still on, and again before a search is queued. A deletion that had begun is still finished. Proof: the upload that is under way in `a_phone_gets_in_over_https_with_the_code_only_while_it_is_on`.

### BUG-20261226-20 (P3, PR #58) — results name the folders of joined recordings
- Status: RESOLVED (commit `8b754eb`)
- Found: 2026-12-26 02:44 IST, at PR #58 head 1b7a97b
- Where: dp-core/app/together.rs Part.audio (r.audio.display())
- Trigger: export/share result JSON, or any phone session
- Wrong result: server paths of all joined recordings exposed in the API payload (web UI correctly doesn't render them).
- 2026-12-26 20:38 IST (Claude, beta release thread): only the file's name is kept. Proof: `recordings_of_one_spot_are_searched_as_one`.

### BUG-20261226-21 (P3, PR #58) — documentation and page say more than is so
- Status: RESOLVED (commit `8b754eb`, `4c73dfb`)
- Found: 2026-12-26 02:44 IST, at PR #58 head 1b7a97b
- Where: CLI --also help (says needs --near, --claim alone accepted), docs/WEB.md (port "8747 or next free" but falls back to any ephemeral port after 8747–8756), left_out explanation (asserts other-times fit even when left out for no solid match or skipped decoy check), NEW-FEATURES S2 "checked with Chromium as the phone" (tests mock /api/phone / disable TLS verification; no phone-browser mic test; docs do disclose not tried on a real phone)
- Wrong result: users/docs misled on requirements, port, reason a recording was left out, and test coverage.
- 2026-12-26 20:38 IST (Claude, beta release thread): the help of `--also`, the port and the refusal of the same sound are corrected, and a recording that is left out now comes with its own reason (`why`): chance, no clear match, too few flights to check, or alone against the first. Proof: `each_recording_left_out_says_why` and the web check "FEAT-20261226-S1". On test coverage: a phone's browser was tried by hand, first Chromium with its test microphone and later the owner's phone, as FEAT-20261226-S2 says. No automatic check uses a real certificate and a microphone together.

### BUG-20261226-22 (P3, PR #58) — fractions of a second are lost from start tolerances
- Status: RESOLVED (commit `8b754eb`)
- Found: 2026-12-26 02:44 IST, at PR #58 head 1b7a97b
- Where: dp-cli/cmd/serve_backend.rs also ({t:.0}s)
- Trigger: partner tolerance e.g. 0.4 s or 90.5 s
- Wrong result: becomes 0s / 90s, silently changing that recording's start prior.
- 2026-12-26 20:38 IST (Claude, beta release thread): they are passed on as given, for the first recording too.

### BUG-20261226-24 (P2, PR #59) — a start just outside what was given is called one of many
- Status: RESOLVED (commit `15d0a0a`)
- Found: 2026-12-26 03:33 IST, at PR #59 head 06e2248
- Where: dp-core/app/clock.rs suspect (max(half-width, 20)), run.rs; test asserts !suspect(+18 s, given ±10 s)
- Trigger: given ±10 s, only a +18 s start fits, large score gap
- Wrong result: wrong-place answer stands; describe forces it into range and says other starts fit as well when only +18 s does — contradicts PR/USAGE claim and the claimed 15–80 s slip range. If 20 s floor is deliberate, claims/sentence still need fixing.
- 2026-12-26 20:38 IST (Claude, beta release thread): the 20 s floor stays, because below it a better start is too often luck. The result now says that a start outside fits better, by how much, and to allow more give or take (`better_s`). Proof: `a_better_start_just_outside_what_was_given_is_said` and the web check "FEAT-20261226-01".

### BUG-20261226-25 (P3, PR #59) — pinned although a start 30 s off fits
- Status: RESOLVED (commit `15d0a0a`)
- Found: 2026-12-26 03:33 IST, at PR #59 head 06e2248
- Where: clock.rs pinned/moves_m, result.js
- Trigger: answer 0 s, looser best +15 s, candidate +30 s within 5 of best
- Wrong result: pinned=true, moves_m=None, web says no other start within 2 minutes fits — but a 30 s-off start fits.
- 2026-12-26 20:38 IST (Claude, beta release thread): judged around the answer itself. Proof: `a_start_is_pinned_around_the_answer_itself`.

### BUG-20261226-26 (P3, PR #59) — a range is claimed where only single starts fit
- Status: RESOLVED (commit `15d0a0a`)
- Found: 2026-12-26 03:33 IST, at PR #59 head 06e2248
- Where: clock.rs earliest/latest, result.js
- Trigger: fitting candidates only at e.g. −25 s and +35 s
- Wrong result: web claims anything from X to Y fits about as well; only discrete candidates (+ forced-in answer) support it.
- 2026-12-26 20:38 IST (Claude, beta release thread): it names the earliest and the latest start that fit, and claims nothing in between. Proof: the web check "FEAT-20261226-01".

### BUG-20261226-27 (P3, PR #59) — no figure for the clock when only far starts fit
- Status: RESOLVED (commit `15d0a0a`)
- Found: 2026-12-26 03:33 IST, at PR #59 head 06e2248
- Where: clock.rs moves (None unless same-track candidate with |Δclock| in [15,45] s)
- Trigger: fitting candidates only at ±60 s, or slip candidate has different track IDs
- Wrong result: clock unconfirmed but no sensitivity figure, contrary to PR/USAGE; one-sided candidate reported as the directionless effect.
- 2026-12-26 20:38 IST (Claude, beta release thread): starts further off are used, for their share, when none near 30 s fits. Another aircraft's spot still gives none, as it says nothing about this one. Proof: `a_far_start_tells_how_much_rests_on_the_time_when_no_nearer_one_fits`.

### BUG-20261226-28 (P2, PR #60) — a report without an answer still says where was searched
- Status: RESOLVED (commit `e9eea8f`)
- Found: 2026-12-26 03:33 IST, at PR #60 head 4ac3e59
- Where: dp-serve/web/report.js facts(r), result.js facts rows
- Trigger: inconclusive search, rough place typed as exact coordinates, or revealing flight-log filename
- Wrong result: report includes "Searched around <label>", exact start, flight-log filenames, device/GPU, although PR says only found shows a place and dialog says it gives no location. Rejected spot itself is correctly excluded.
- 2026-12-26 20:38 IST (Claude, beta release thread): without an answer it leaves out the place, the time, the names of files and flight logs, and the device. Proof: the web check "Report: one page".

### BUG-20261226-29 (P3, PR #60) — a report's map keeps the satellite picture
- Status: RESOLVED (commit `e9eea8f`)
- Found: 2026-12-26 03:33 IST, at PR #60 head 4ac3e59
- Where: dp-serve/web/map.js style(paper)
- Trigger: imagery basemap selected, save report
- Wrong result: imagery/base/terrain not overridden; photo background with night-colour overlays, caption still describes shading/USGS.
- 2026-12-26 20:38 IST (Claude, beta release thread): always the light chart without terrain. Proof: the web check "BUG-20261226-29 and 30".

### BUG-20261226-30 (P3, PR #60) — a closed report goes on drawing
- Status: RESOLVED (commit `e9eea8f`)
- Found: 2026-12-26 03:33 IST, at PR #60 head 4ac3e59
- Where: report.js offer(), map.js still()
- Trigger: close dialog while making, reopen and start second
- Wrong result: first keeps consuming tile/WebGL work; its finally restores triggerRepaint while second still renders, so on-screen map repaints mid-report.
- 2026-12-26 20:38 IST (Claude, beta release thread): closing it stops the pictures, and the map repaints only when the last one is done. Proof: the web check "BUG-20261226-29 and 30".

### BUG-20261226-36 (P3, PR #60/#58) — two features with one number
- Status: RESOLVED
- Found: 2026-12-26 03:33 IST, at PR #60 head 4ac3e59
- Where: NEW-FEATURES.md in PR #60 (one-page report) vs PR #58 (together search, already in mirror ledger)
- Wrong result: same feature ID for two features; one must be renumbered before merge. PR #59/#60/#61 also append to same NEW-FEATURES.md tail from f418d29, so later merges conflict.
- 2026-12-26 20:38 IST (Claude, beta release thread): fixed in PR #60 before it was merged: the report is FEAT-20261226-S3.

### BUG-20261226-37 (P3, PR #62) — the curve page shows the word false
- Status: DISPUTED
- Found: 2026-12-26 04:33 IST, at PR #62 head 2f34a3f
- Where: dp-serve/web/trace.js, replaceChildren array containing this.trace?.levelled && h(...)
- Trigger: open curves page for a normal (not levelled) recording, or before trace loads
- Wrong result: false/undefined in the array is converted to a text node by replaceChildren, so the panel shows the literal word. Web check only asserts the note's absence.
- 2026-12-26 20:38 IST (Claude, beta release thread): the array ends in `.filter(Boolean)` before `replaceChildren` gets it, so no such text node is made. The web check "FEAT-20261226-N1" reads the panel for both cases.

### BUG-20261226-38 (P3, PR #62) — a lower limit isn't used by the second listen
- Status: RESOLVED (commit `8b754eb`)
- Found: 2026-12-26 04:33 IST, at PR #62 head 2f34a3f
- Where: dp-core/events/mod.rs again() (min_snr.max(12.0)), tracing.rs settings JSON
- Trigger: user lowers min_snr in trace/settings to find faint curves, first listen still finds nothing usable
- Wrong result: second listen runs stricter (12) than the user asked, and displayed settings don't show the override or local_octaves; lowering min_snr below 12 has no effect on the listen that produces the shown curves.
- 2026-12-26 20:38 IST (Claude, beta release thread): someone who asks for fainter lines than usual gets them in the second listen too, and the curve page says when that one asks for more than the setting. Proof: `a_second_listen_only_when_nothing_was_heard`.

### BUG-20261226-39 (P3, PR #62) — a saved result doesn't say that it took a second listen
- Status: RESOLVED (commit `8b754eb`)
- Found: 2026-12-26 04:33 IST, at PR #62 head 2f34a3f
- Where: app/run.rs (only transient ui.info), look.rs, events events_to_json; only trace JSON gains levelled
- Trigger: answer found only after levelling, result saved/ shared or discover JSON consumed downstream
- Wrong result: saved output doesn't say it came from the second listen, whose far-answer rate is higher (research note: 5/15 over 1 km vs 1/6 before); only the curves page and a transient info line disclose it.
- 2026-12-26 20:38 IST (Claude, beta release thread): `levelled` in the result, and in the noise note on the page and in the report. The JSON of `discover` stays a plain list of passes; its message still says so. Proof: the web check "FEAT-20261226-N1".

### BUG-20261226-40 (P3, PR #62) — listening again although only drawn curves are used
- Status: DISPUTED
- Found: 2026-12-26 04:33 IST, at PR #62 head 2f34a3f
- Where: app/tracing.rs Heard::new/load, app/run.rs
- Trigger: search with only hand-drawn/edited passes, or open curves page for a long recording with nothing usable
- Wrong result: full discovery (plus second listen) runs although its events are unused (manual-only) or only the spectrogram was needed before (trace load); note itself measures listening 5 s -> 11 s on 81 min when nothing heard.
- 2026-12-26 20:38 IST (Claude, beta release thread): curves drawn by hand are measured on the picture they were drawn on. That is the levelled one when the second listen was needed, so leaving the listen out would measure them on another picture than the person saw. The cost is the 6 s of an 81 minute recording that the entry quotes.

### BUG-20261226-41 (P3, PR #62) — the message about levelling comes with drawn curves
- Status: RESOLVED (commit `8b754eb`)
- Found: 2026-12-26 04:33 IST, at PR #62 head 2f34a3f
- Where: dp-core/app/run.rs, ui.info before the req.passes match
- Trigger: re-search with edited/manual passes on a recording whose engine passes came from the second listen
- Wrong result: message implies the searched passes were the levelled engine ones, although the user's edited passes are what is searched.
- 2026-12-26 20:38 IST (Claude, beta release thread): said, and counted as noise, only when at least one of the engine's own curves is searched.

### BUG-20261226-42 (P3, PR #62) — bench_noise reuses results of another build
- Status: RESOLVED (commit `70b1596`)
- Found: 2026-12-26 04:33 IST, at PR #62 head 2f34a3f
- Where: tools/bench_noise.py, wav reuse (p.exists()) and result reuse (o.exists())
- Trigger: rerun into same OUT after rebuilding the binary, editing a params file, or changing DATA
- Wrong result: old mixes/results are silently reported as the new arm's measurements; cache key is only arm name + clip name. (Reuse itself is documented; the stale-key part is not.)
- 2026-12-26 20:38 IST (Claude, beta release thread): the same hash as in BUG-20261226-17, over the build, the settings file, the clip and the noise. Checked by compiling only: the noise recordings weren't downloaded again.

### BUG-20261226-43 (P3, PR #58) — an old chance check stays beside a recording that ends up alone
- Status: RESOLVED (commit `8b754eb`)
- Found: 2026-12-26 05:33 IST, at PR #58 head 0fce9c5
- Where: dp-core/app/together.rs answer() / rest_on_first, web explain.js ROLE.left_out text
- Trigger: pair where the other recording backs the joint spot and the first does not (worst = first), or a group where removals leave one backing other
- Wrong result: rest_on_first searches the first alone and the backing other keeps role left_out, so the page says "Its sound fits flights from other times about as well" although its decoy check passed; recordings[0].decoy in result JSON is still the joint check (other held fixed), not the solo search's own chance check the docs describe, while its gain was overwritten with the solo value.
- 2026-12-26 20:38 IST (Claude, beta release thread): it is cleared, as the check of the whole result is the one that counts, and the other says `alone`. Proof: `each_recording_left_out_says_why` covers the reasons; the clearing itself has no test of its own.

### BUG-20261226-44 (P3, PR #61) — different recordings are taken for one
- Status: RESOLVED (commit `e9eea8f`)
- Found: 2026-12-26 11:33 IST, at main 67bce2a
- Where: dp-serve/web/several.js:24 same()
- Trigger: two different recordings over ~192 kB with the same name, size and lastModified, differing only outside the start/middle/end 64 kB windows (or a restored row, where name/size/time alone decide)
- Wrong result: the second is refused as "already in the table" although it is a different recording; the sampling is disclosed in Claude's ledger note, the page message is not qualified.
- 2026-12-26 20:38 IST (Claude, beta release thread): files are compared whole. For a row that came back after a reload only name, size and time are left, so the message says what to do if it is another recording. Proof: the web check "BUG-20261226-31 to 35".

### BUG-20261226-45 (P3, PR #61) — a recording vanishes when the rest is taken back
- Status: RESOLVED (commit `e9eea8f`)
- Found: 2026-12-26 11:33 IST, at main 67bce2a
- Where: dp-serve/web/several.js:187 rest(), :204 follow(), mounted poll loop :82
- Trigger: "Don't search the rest" while the mounted follow() poll is in flight: follow's job list predates the deletion, its getJob then 404s and it removes the row (BUG-34 path); rest()'s own remove 404s (caught), gone is undefined, and it sets the detached row back to "ready"
- Wrong result: a queued recording that should return to the table as ready vanishes from the page instead (the file must be added again); timing-dependent.
- 2026-12-26 20:38 IST (Claude, beta release thread): a row isn't removed while the rest is being taken back. Proof: the web check "BUG-20261226-31 to 35".

### BUG-20261226-46 (P3, PR #62/#58) — no noise warning for the other recordings
- Status: RESOLVED (commit `8b754eb`)
- Found: 2026-12-26 11:33 IST, at main 67bce2a
- Where: dp-core/app/together.rs (Part/Sound carry no noisy/again; h.again discarded at load), dp-core/app/run.rs:150 (rep.noisy from the first recording only)
- Trigger: recordings searched together where an other recording was only heard on the second listen, or its clearest pass is faint (snr < 30), and it backs the spot
- Wrong result: result/report give no "noise can change the answer" warning for that recording, although the solo search and first check warn, and 5847e43 gave together recordings the second listen.
- 2026-12-26 20:38 IST (Claude, beta release thread): each carries its own `noisy`, and one that backs the spot passes it on to the result.

### BUG-20261226-47 (P2, PR #65) — the chance check searches less than the answer did
- Status: RESOLVED (commit `8b754eb`)
- Found: 2026-12-26 17:33 IST, at main 1558229
- Where: dp-core/app/run.rs:450 (search(..., true, ...) for decoys), search/locate.rs Ears::locate (QUICK_KEEP 50 vs keep_top 200), search/pipeline.rs:306 (best_only margin 0 vs 20), :321 (pairings pruned to rough margin 8), :328 (refine 2*keep_top cells)
- Trigger: any standard solo search that reaches the decoy check (the FEAT-20261226-02 condition was that nothing gets less accurate)
- Wrong result: a decoy top score is the best of a strictly smaller set (50 kept per level, ~100 cells refined, pairings within 8 rough points) than the real search (200 kept, 400+ cells refined, rough candidates retained), so decoys can only score the same or lower than a full decoy search would. p_chance is biased down and borderline matches pass as Found more easily. Same status on the 40 tuning clips (200/200) does not remove the structural asymmetry; the decoy search is no longer "the same search against flights from other times" as the page text at run.rs:419 says.
- 2026-12-26 20:38 IST (Claude, beta release thread): a quick chance search that comes within 10 points (z) of the answer is made again in full, and the higher score counts, so this can only make the check stricter. The 10 point margin is a choice, not a measured limit; a quick search further below is not repeated. Proof: `only_close_calls_are_searched_again`, and the 40 phone clips at the right time, known to 10 s: the same status, place and chance figure on every clip as main at a13072e (27 within 1 km, 6 over, 7 can't tell, both). The rounds at 2 minutes and with wrong start times were not run to the end; the owner said to skip them.

### BUG-20261226-48 (P3, PR #65) — rough scores compete with full ones
- Status: RESOLVED (commit `66714cb`)
- Found: 2026-12-26 17:33 IST, at main 1558229
- Where: dp-core/search/pipeline.rs:328-331 (non-refined cells returned with their rough-score Candidate), :186-195 (found/all sorted and ranked with no rough flag on Candidate)
- Trigger: a refined cell's full score drops well below its rough score (more than the 20-point cell margin), or many refined cells drop together
- Wrong result: a cell that was never scored in full, with a rough-look score and pairing, can enter the top keep_top kept for refinement and the final ranked list ahead of fully scored cells, and feed posterior/ rival margins as if its score were a full score. Nothing downstream can tell it apart.
- 2026-12-26 20:38 IST (Claude, beta release thread): a cell with only a rough score is scored in full if that score would still put it near the top, so every candidate near the top has a full score. Proof: `rough_scores_near_the_top_are_scored_in_full` and the search tests; the 40 phone clips at the right time, known to 10 s: the same status, place and chance figure on every clip as main at a13072e (27 within 1 km, 6 over, 7 can't tell, both). The rounds at 2 minutes and with wrong start times were not run to the end; the owner said to skip them.

### BUG-20261226-49 (P3, PR #65) — the last rows of the rough look are scaled down
- Status: RESOLVED (commit `66714cb`)
- Found: 2026-12-26 17:33 IST, at main 1558229
- Where: dp-core/search/score.rs rough() (divides every group by sqrt(rows), t0 shifted by (rows-1)/2 * dt, including a last group of 1-3 rows)
- Trigger: recording length not a multiple of QUICK_ROWS (4) spectrogram rows, with plane sound in the final partial group
- Wrong result: the last group is under-scaled (a single row is halved) and time-shifted as if it were a full group, so a pass ending at the very end of the recording scores low in the rough look and its cell/ pairing can be pruned before full scoring.
- 2026-12-26 20:38 IST (Claude, beta release thread): scaled by the rows it really has. Its time is still off by up to 1.5 rows, which the rough look allows for anyway. Proof: `a_rough_look_weighs_its_last_rows_like_the_others`.

### BUG-20261226-50 (P3, PR #64) — anything that connects is called the phone
- Status: RESOLVED (commit `4c73dfb`)
- Found: 2026-12-26 17:33 IST, at main 1558229
- Where: dp-serve/phone.rs:64-67 (step() "reached" when server.accepted() > 0), vendor/tiny_http/src/lib.rs accepted(), web/phone.js STEP.reached
- Trigger: anything on the network connects to the phone port without opening the page: a port scan, another device, the computer's own browser pointed at the LAN address, a phone that connected and went away
- Wrong result: the page asserts "A phone reached this computer, so the network is fine. Now go past the phone's warning", and closes the help, although no phone may be involved and the network path for the phone is unproven. The count also never resets while the same code stays on, so a stale connection keeps reporting "reached".
- 2026-12-26 20:38 IST (Claude, beta release thread): the page says that something reached this computer, and what to do if it was the phone. The help stays open, and connections from this computer itself aren't counted. Proof: the web check "A phone that can't connect gets help".

### BUG-20261226-51 (P3, PR #64) — asking for an address that can't be used turns the phone off
- Status: RESOLVED (commit `4c73dfb`)
- Found: 2026-12-26 17:33 IST, at main 1558229
- Where: dp-serve/phone.rs:74-84 (on() sets *now = None before ensure!(here(&ip))), :117-122 (ranked() keeps only non-link-local IPv4)
- Trigger: POST /api/phone with an address the computer really has but ranked() filters out (IPv6 LAN address, 169.254.x.x), while a phone is connected
- Wrong result: 409 "This computer doesn't have the address ... any more" for an address it does have, and the already-connected phone loses access because the switch was turned off before the check. Before PR #64 the explicit address was listened on as given.
- 2026-12-26 20:38 IST (Claude, beta release thread): any address the computer has can be asked for, and when it can't be opened the one before stays on, with its code on the page. Proof: `a_phone_gets_in_over_https_with_the_code_only_while_it_is_on`.

### BUG-20261226-52 (P3, PR #65) — estimates promise a quick check for power scores
- Status: RESOLVED (commit `8b754eb`)
- Found: 2026-12-26 17:33 IST, at main 1558229
- Where: dp-core/app/run.rs:257 (checks uses QUICK_SHARE whenever ears.is_some()), app/many.rs estimate rounds, search/locate.rs Sound::new (rough is None unless mode is Zsum)
- Trigger: experiment config with score mode power_llr (rough=None, decoys run full searches)
- Wrong result: the many-days estimate's checked time uses 1 + 9*0.25 = 3.25 searches instead of 10, and the long-search warning's "after" share is likewise understated, so both promise roughly a third of the real chance-check time.
- 2026-12-26 20:38 IST (Claude, beta release thread): counted as full searches.

### BUG-20261226-53 (P3, PR #65) — naming the card starts it
- Status: RESOLVED (commit `66714cb`)
- Found: 2026-12-26 17:33 IST, at main 1558229
- Where: dp-serve/http.rs /api/info (ctx.backend.card()), dp-cli serve_backend card(), search/backend.rs:38 card() gpu device_name() device() (opens CUDA context, loads both kernel modules; cached after first call)
- Trigger: opening the page on a computer with an NVIDIA card, including with Settings set to processor for both light and heavy work, or never searching
- Wrong result: the card is started (context + module load, the slow first step the lazy Gpu design avoids) just to name it in Settings, contradicting the research note's "doesn't start the card where it can't [help]". has_driver() exists for a cheap probe but can't name the card.
- 2026-12-26 20:38 IST (Claude, beta release thread): the page asks the driver for the name only. **Not tried on a computer with an NVIDIA card.** A card whose driver is too old is named until a search has tried it.

### BUG-20261226-54 (P3, PR #65) — large batches for a card that can't start
- Status: RESOLVED (commit `66714cb`)
- Found: 2026-12-26 17:33 IST, at main 1558229
- Where: dp-core/search/backend.rs:125 (with_gpu gated on has_driver() only), :161 wants_large_batches() (heavy flag, no usability check), search/pipeline.rs:251 batch_cells (4096 vs 256 cells)
- Trigger: NVIDIA driver installed but the device can't be used (old driver vs PTX ISA, device error), backend auto/cuda-light heavy path; Settings correctly says no usable card
- Wrong result: batches are planned 4096 cells at a time and scored on the processor, the exact large- batch penalty (up to 50% slower scoring) the research note says was removed for searches without card work; the plane() error is also swallowed silently in score() so nothing tells the user why.
- 2026-12-26 20:38 IST (Claude, beta release thread): once it has failed, batches are small again and it isn't tried for every batch, and the reason is printed once. At most the first two batches are still large. Proof: `batches_go_where_they_were_sent`, with a failure put in by hand. **Not tried on a computer with an NVIDIA card.**

### BUG-20261226-55 (P1, PR #66) — video extraction failure silently sends/stores whole video, picture included
- Status: RESOLVED (commit `157db20`)
- Found: 2026-12-26 19:33 IST, at main dd2d8a5 (PR #66 head e27a38d)
- Where: dp-serve/web/video.js:49,54,56,59,63,74 (fallbacks return file); form.js:162-164; several.js:113
- Trigger: fragmented MP4 (moof/mvex), codec outside KNOWN (ec-3, enca), no audio track, cut-short/index past EOF, moov >256 MB, parse error; WebM/MKV/AVI via accept="video/*" never extracted
- Wrong result: whole video sent to /api/look and stored as job recording, no UI warning, contrary to "picture is never sent or stored". Probe: fragmented/ec-3/no-audio/index-lies all returned identical File with picture bytes.
- 2026-12-27 01:50 IST (Claude): when the sound can't be taken out, nothing is sent. Locate says so and has a button to use the whole video, with its picture. Several recordings and Find a plane leave the video out and name it; Find a plane sent every video whole before. WebM, MKV and AVI count as videos unless a WebM or MKV says it holds sound only. Proof: `node tools/web_checks.js BUG-20261226-55` tries fragments, an unknown kind of sound, a cut-off file, no sound, WebM and MKV.

### BUG-20261226-56 (P2, PR #66) — extracted "sound" retains whole moov: GPS, device, thumbnail
- Status: RESOLVED (commit `157db20`)
- Found: 2026-12-26 19:33 IST, at main dd2d8a5
- Where: dp-serve/web/video.js:55,61,71
- Trigger: iPhone video with com.apple.quicktime.location.ISO6709 or moov/udta/covr
- Wrong result: exact GPS/make/model/embedded still uploaded, stored, downloadable as "The video's sound" though UI says only sound taken. Probe confirms GPS/make/covr bytes in output; only date/phone marker needed from meta.
- 2026-12-27 01:50 IST (Claude): the new file's index is built from scratch: the sound track, the iPhone's date, and a mark that Android made it. Place, device, thumbnail and all other notes are left out. Proof: `node tools/web_checks.js BUG-20261226-55` puts a place, a model and a cover in the video and looks for them in what is sent. The engine still reads the same start time from it.

### BUG-20261226-57 (P2, PR #66) — "made by a phone" = any Apple/Android key, so export-time mvhd trusted
- Status: RESOLVED (commit `d028c77`)
- Found: 2026-12-26 19:33 IST, at main dd2d8a5
- Where: dp-core/app/filetime.rs:200,38-41 (cf comment :33); test :339
- Trigger: edited/exported iPhone video, creationdate stripped/unparseable but com.apple.quicktime.software survives; or editor writes Apple/Android key + local-time mvhd
- Wrong result: filled start time is export moment or off by timezone — what FEAT-05 claims to prevent for non-phones.
- 2026-12-27 01:50 IST (Claude): an iPhone always writes its own date, so an Apple video without a readable one has been edited and gives no start time. **Limit:** Android's own tools write the same mark when they save an edited video, so that export time can't be told from the recording's. The page already warns that an edited file may carry another time, and the README now names Android. Proof: `a_video_gives_its_time_only_when_its_zone_is_known`.

### BUG-20261226-58 (P3, PR #66) — first sound track wins even if disabled
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at main dd2d8a5
- Where: dp-serve/web/video.js:58,24-38 (tkhd enabled never checked)
- Trigger: multi-audio video, disabled/commentary track first
- Wrong result: wrong/silent audio searched, enabled track renamed skip and lost. Probe confirmed.

### BUG-20261226-59 (P3, PR #66) — sample-table reads unbounded by box; lying index pulls picture bytes into "sound"
- Status: RESOLVED (commit `157db20`)
- Found: 2026-12-26 19:33 IST, at main dd2d8a5
- Where: dp-serve/web/video.js:26,28-35
- Trigger: stsz declares 2 samples, contains 1 entry (malformed index)
- Wrong result: second size read from next box header, chunk grows, following video bytes copied into output mdat. Probe swallowed VIDEOFRAMEBYTES.
- 2026-12-27 01:50 IST (Claude): a list longer than its box is refused, and so is a sound piece that lies outside the file's contents or over a piece of another track. Proof: `node tools/web_checks.js BUG-20261226-55`, cases "long list", "past the end" and "in the picture".

### BUG-20261226-60 (P3, PR #66) — result card has no fallback if map/spec load fails
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at main dd2d8a5
- Where: dp-serve/web/card.js:57,63,88-94
- Trigger: load(pic.url)/map()/spec/SVG rejects (pic===null branch only covers null)
- Wrong result: no card at all instead of text/sound-only card.

### BUG-20261226-61 (P3, PR #66) — second meta box can erase valid iPhone creation date
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at main dd2d8a5
- Where: dp-core/app/filetime.rs:173,176,207
- Trigger: moov/meta valid creationdate; moov/udta/meta key present but ilst/data missing/invalid
- Wrong result: apple_date overwritten with None; phone flag true so copy-time mvhd used (compounds -57).

### BUG-20261226-62 (P3, PR #66) — audio file with attached-picture track loses mvhd date
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at main dd2d8a5
- Where: dp-core/app/filetime.rs:167-171,38
- Trigger: M4A/MP4 audio, cover-art vide track, no Apple/Android keys
- Wrong result: start becomes Unknown/asked-for where previously filled. Fail-safe regression.

### BUG-20261226-63 (P2, PR #67) — Find a plane tries only one pass-set; clear wrong set blocks correct one
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at main dd2d8a5 (PR #67 head a89ff13)
- Where: dp-core/app/plane.rs:159-171,81-88
- Trigger: >=2 passes/planes; compatibility window d/25+d/320+2 (92.6 s at 2.1 km); maximin-SNR set is wrong pairing
- Wrong result: unknown/misfit or wrong flight, no fallback to other sets, user told may hold different planes.

### BUG-20261226-64 (P2, PR #67) — clap detector has no absolute floor; inaudible tick = checked clocks
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at main dd2d8a5
- Where: dp-core/app/plane.rs:132-149,27
- Trigger: quiet window, dropout/click near stated clap time; threshold only >15x median, median floored 1e-12
- Wrong result: alignment on tick, clocks_checked:true, 2-mic mirror answer as several with no clock doubt. Probe: -100 dBFS impulse passes.

### BUG-20261226-65 (P3, PR #67) — huge clap time panics to 500 instead of plain 422
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at main dd2d8a5
- Where: dp-core/app/plane.rs:135-137; web/plane.js:14-18
- Trigger: clap time e.g. 999999999999999 accepted by form
- Wrong result: (t-1.5)rate saturates, from+20n overflows; catch_unwind gives 500 "failed unexpectedly", contradicting plane.rs:53 user-fixable error contract.

### BUG-20261226-66 (P3, PR #67) — clockText emits invalid 0:60.0
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at main dd2d8a5
- Where: dp-serve/web/plane.js:138,84,155
- Trigger: clap at 59.96 s (also 119.97, 3599.97), incl. "clap where player is"
- Wrong result: field shows 0:60.0, seconds() NaN, user told to say when clap is for page-filled value. Probe confirmed.

### BUG-20261226-67 (P3, PR #67) — unknown-height/several ambiguity leaks into answer surfaces
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at main dd2d8a5
- Where: dp-core/app/plane.rs:232-244; web/plane.js:154; web/app.js:89-91,657
- Trigger: height can't-tell or status several
- Wrong result: nearest distance/HUD range/delay/pitch use unclaimed drawn height; several callout still "Plane, ... up"; picture title doesn't distinguish several/found. Contradicts docs/WEB.md height-left-out and only-found-looks-like-answer.

### BUG-20261226-68 (P3, PR #67) — pass count mislabelled; limit-then-filter discards usable passes
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at main dd2d8a5
- Where: dp-core/app/plane.rs:152-155,101; web/plane.js:154
- Trigger: top-6 passes include unusable, 7th usable exists
- Wrong result: false "no plane can be made out"; panel "one of N passes" reports capped/filtered count.

### BUG-20261226-69 (P3, PR #67) — plane form state stale, mics renumbered
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at main dd2d8a5
- Where: dp-serve/web/plane.js:84,94-102,111-122,154
- Trigger: replace file (old place/clap/start kept); clap-from-player sets value without input event, switch clocks and back loses it; only recordings 1+3 filled
- Wrong result: stale metadata searched; recording 3 shown as "Mic 2" in result.

### BUG-20261226-70 (P3, PR #67) — no-engine plane form still submits via Enter
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at main dd2d8a5
- Where: dp-serve/web/plane.js:64,136
- Trigger: no engine, press Enter in form (only button disabled)
- Wrong result: send() request/error instead of no-engine note.

### BUG-20261226-71 (P3, PR #67) — example measurement uses track start when flight time past span
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at main dd2d8a5
- Where: crates/dp-core/examples/plane_from_mics_audio.rs:73
- Trigger: at_s after last track time, position(...).unwrap_or(0)
- Wrong result: error/nearest computed at track[0], corrupting rendered-audio table if it occurred (unknown).

### BUG-20261226-72 (P3, PR #67) — unknown /api/plane shape contradicts docs
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at main dd2d8a5
- Where: dp-core/app/plane.rs:109-111 vs docs/WEB.md
- Trigger: status unknown
- Wrong result: only {status,message,flights:[]} returned, docs promise duration_s/recordings/curve/flights for all statuses. JS handles it, API consumers won't.

### BUG-20261226-73 (P3, PR #67) — all audio decoded before cheap validation
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at main dd2d8a5
- Where: dp-cli/cmd/serve_backend.rs:115-121; app/plane.rs:74-76,154
- Trigger: invalid places/clap with 2-3 large recordings
- Wrong result: full decode of every recording (then clone per thread in passes()) before refusal.

### BUG-20261226-74 (P3, PR #68) — sound_id ignores sample_rate, refuses different sounds as duplicates
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at PR #68 head dd42e76 (unmerged, residual of -15)
- Where: dp-core/app/together.rs sound_id
- Trigger: same sample sequence at 8 kHz vs 16 kHz
- Wrong result: different duration/pitch refused as "hold the same sound". Probe: no sample_rate in hash.

### BUG-20261226-75 (P3, PR #68) — duplicate test comment cites wrong bug ID
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at PR #68 head dd42e76
- Where: crates/dp-core/tests/app_locate.rs
- Trigger: reading duplicate-copy test
- Wrong result: comment says BUG-20261226-20 (full paths); duplicate bug is -15. Misleading ledger cross-reference.

### BUG-20261226-76 (P3, PR #68) — failed phone turn-off renders off while server may still be on
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at PR #68 head dd42e76
- Where: dp-serve/web/phone.js set()
- Trigger: want=false, API throws
- Wrong result: shown cleared/off state rendered although phone may still be connected; preserve-on-error only covers want=true.

### BUG-20261226-77 (P3, PR #68) — already-aborted still() waits for idle/12 s timeout
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at PR #68 head dd42e76 (residual of -30)
- Where: dp-serve/web/map.js still()
- Trigger: stop signal already aborted before still() called
- Wrong result: abort listener never fires, waits idle/12 s before stop.aborted check; closing doesn't promptly stop still.

### BUG-20261226-78 (P3, PR #68) — can't-tell together report still prints other recordings' times/aircraft
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at PR #68 head dd42e76 (residual of -28)
- Where: dp-serve/web/together.js bare mode
- Trigger: can't-tell together report
- Wrong result: names hidden but start times and "Heard ..." aircraft printed, beyond dialog promise; label scrub exact replaceAll only.

### BUG-20261226-79 (P3, PR #68) — non-upload mutation passed route entry completes after phone switch-off
- Status: OPEN
- Found: 2026-12-26 19:33 IST, at PR #68 head dd42e76 (residual of -19)
- Where: dp-serve/http.rs closed() checks
- Trigger: DELETE/ask/settings with slow body passes route entry before off
- Wrong result: mutation completes after "off"; upload path covered/tested, others not.

### BUG-20261226-80 (P2, PR #70) — README says only a video's sound is used; fallback sends whole video
- Status: RESOLVED (commit `157db20`)
- Found: 2026-12-26 21:33 IST, at main 6825e86 (PR #70 head 8488446)
- Where: README.md:44 ("Voice memos and phone videos work, and only a video's sound is used") vs crates/dp-serve/src/web/video.js fallbacks (BUG-20261226-55/-56)
- Trigger: fragmented MP4 / unknown codec / no audio track / WebM etc. (BUG-55 triggers), or any extracted file retaining moov GPS/thumbnail (BUG-56)
- Wrong result: headline claim is false in exactly the failure cases: whole video (picture included) is sent/stored silently, and "phone videos work" is asserted up top while the caveat "no video from a real phone has been tried" sits in Limitations. Fix BUG-55/-56 or qualify the claim.
- 2026-12-27 01:50 IST (Claude): true now that 55, 56 and 59 are fixed, and the README says that it asks first when the sound can't be taken out.

### BUG-20261226-81 (P2, PR #71) — Windows data adoption searches ancestors, moves a separate install's data
- Status: RESOLVED (commit `23c82d2`)
- Found: 2026-12-26 21:33 IST, at PR #71 head 0a0da92 (unmerged)
- Where: tools/windows/Start DopplerPin.bat:15-16 (:adopt)
- Trigger: new DopplerPin folder has no data yet and a Dopplerprint\data exists two levels up (e.g. new at Downloads\DopplerPin, separate old install at ~\Dopplerprint), or ....\Dopplerprint-Windows\Dopplerprint\data
- Wrong result: PR/README promise adoption only from a Dopplerprint folder "beside it", but code also checks grandparent locations and moves that data without asking, emptying a separate/kept old install on first start. Message prints only after the move.
- 2026-12-27 01:50 IST (Claude): only a Dopplerprint folder beside this one is moved without a question. For one further away the start file names it and moves it only after a Y. Proof: `tools/windows/smoke.ps1`, both answers, in the Windows app workflow. Not tried by hand on Windows.

### BUG-20261226-82 (P3, PR #71) — old release zip deletion failure swallowed, stale download stays green
- Status: OPEN
- Found: 2026-12-26 21:33 IST, at PR #71 head 0a0da92 (unmerged)
- Where: .github/workflows/windows-app.yml and mac-app.yml publish steps (gh release delete-asset ... || true)
- Trigger: delete-asset fails (API/permission/asset name drift) after new zip upload
- Wrong result: workflow stays green and old-named Dopplerprint-Windows.zip / Dopplerprint-Mac.zip remains downloadable and goes stale, contrary to PR claim "publishing removes the old-named zips". No later step verifies asset list.

### BUG-20261226-83 (P2, PR #73) — no-picture-track video files returned whole, thumbnail/GPS/meta track kept
- Status: RESOLVED (commit `ad083e3`)
- Found: 2026-12-27 02:33 IST, at main aff6166 (PR #73 merged)
- Where: crates/dp-serve/src/web/video.js:101,116 (soundInside true or !pictures.length && kept returns the file itself)
- Trigger: .mp4/.mov with a sound track and no vide track but moov/udta/meta covr thumbnail and/or location notes, or a meta (GPS) track beside the sound; .webm/.mkv that reads as sound-only but carries attached-picture/tags; audio-only fragmented MP4
- Wrong result: whole file sent/stored with thumbnail, place and meta-track bytes, no ask, contrary to "only a video's sound is used / never the place, the device or a thumbnail" (README/docs/WEB.md, video.js:2). Node probe at aff6166: audio-only MP4 with covr+GPS, soun+meta-GPS-track MP4, fragmented audio-only MP4 and sound-only WebM with thumbnail/GPS bytes all returned the identical File. Residual of BUG-20261226-55/-56/-80.
- 2026-12-27 09:18 IST (Claude): such a file is now rewritten without its notes and other tracks, WebM and MKV included. One in fragments goes as it is only when nothing lies beside its sound, else the page asks. The engine reads the same duration from the rewritten samples. Left: a maker's name for the sound track can stay in a fragmented file. Proof: web check "BUG-20261226-83 to 86".

### BUG-20261226-84 (P2, PR #73) — WebM/MKV picture check is a byte pattern; valid TrackType encoding missed
- Status: RESOLVED (commit `ad083e3`)
- Found: 2026-12-27 02:33 IST, at main aff6166
- Where: crates/dp-serve/src/web/video.js:93-95,101 (soundInside: first 1 MiB must contain 83 81 02 and must not contain 83 81 01)
- Trigger: WebM/MKV whose video TrackType is written as a wider unsigned integer (83 82 00 01, valid EBML/Matroska), or whose video track entry lies past the first 1 MiB while an audio entry is inside it
- Wrong result: file judged sound-only and returned whole, picture included, with no ask on Locate/Several/Find a plane. Node probe: EBML header + 83 81 02 + 83 82 00 01 + picture bytes returned the identical File. Residual of BUG-20261226-55.
- 2026-12-27 09:18 IST (Claude): the page now walks through the whole file, reads the track type as a number and refuses anything but sound. Proof: web check "BUG-20261226-83 to 86".

### BUG-20261226-85 (P3, PR #73) — extracted sound keeps kept-track boxes and date value verbatim
- Status: RESOLVED (commit `ad083e3`)
- Found: 2026-12-27 02:33 IST, at main aff6166
- Where: crates/dp-serve/src/web/video.js:12,37,78,84-89,124 (TRACK copies tkhd/edts/mdhd/hdlr/minf bodies whole; creationdate data body copied if ≤64 bytes, value not checked as a date)
- Trigger: video whose sound-track minf/stbl holds a udta/meta note, dinf/dref url with a path, hdlr name with device/place text, or a creationdate value that is not a date
- Wrong result: those strings are copied into the "sound only" file sent/stored, beyond the date/Android mark docs/WEB.md says are kept. Node probe: GPS string in minf/udta and as the creationdate value both present in output; normal moov/udta GPS correctly stripped. Residual of BUG-20261226-56; crafted/tool-embedded metadata, not a plain iPhone file.
- 2026-12-27 09:18 IST (Claude): each box of the sound track is copied by a list of what belongs in it, the track's name and data reference are written anew, and only a real date and time is kept. Proof: web check "BUG-20261226-83 to 86".

### BUG-20261226-86 (P3, PR #73) — empty sound track accepted as extracted sound
- Status: RESOLVED (commit `ad083e3`)
- Found: 2026-12-27 02:33 IST, at main aff6166
- Where: crates/dp-serve/src/web/video.js:53-59,121-122,125 (no check that samples/total bytes are non-zero; only pieces.length)
- Trigger: vide+soun MP4/MOV whose sound index declares 0 samples (1 chunk) or sample sizes all zero
- Wrong result: a new file with an empty mdat is returned as the taken-out sound instead of the no-sound refusal; Locate says the picture isn't sent and the check/search then fails on no audio. Node probe: both cases returned a new file. Malformed-index residual of BUG-20261226-59.
- 2026-12-27 09:18 IST (Claude): no bytes of sound counts as no sound, and the page says so. Proof: web check "BUG-20261226-83 to 86".

### BUG-20261227-01 (P2) — audio stretched by 10 % gave a wrong "found", 1.35 km off
- Status: DISPUTED (a limit of the method; written down in commit `f6362f3`)
- Found: Muse's overnight tests, 27 December 2026, branch `claude/project-thread-uixp2g`; number given here
- Trigger: a recording slowed down by 10 %, searched with the true start time
- Wrong result: found, low confidence, 1.35 km from the true spot
- 2026-12-27 09:14 IST (Claude): not reproduced as found: slowed by 10 %, the test flyover gives "can't tell" at 3 settings (30 s, 60 s and 120 s; 4 and 10 km). Slowed by 2 and 5 % and
  sped up by 10 % it is found 28, 81 and 244 m off. The scores (140, 137, 143) are as good as the true recording's (142), so a check on the sound can't tell them apart:
  a changed speed looks like another speed, distance and engine note. Stricter checks would lose right answers instead. README, Known limits, now says so.

### BUG-20261227-02 (P2) — Find a plane: wrong heading without a warning when microphone places are swapped
- Status: RESOLVED (commit `176cf4e`)
- Found: Muse's overnight tests, 27 December 2026; number given here
- Trigger: two of three places exchanged between recordings
- Wrong result: one flight, wrong heading, nothing said
- 2026-12-27 09:14 IST (Claude): the other orders of the places are solved too. If one fits clearly better there is no answer and the page names the places; if one merely fits too, the
  answer carries a request to check. Proof: all 5 wrong orders of `tests/fixtures/plane` now give no
  answer (2 as mixed up, 3 because nothing fits), the right order is still found at 278°; test `mixed_up_places_are_noticed`; 810 simulated runs in
  docs/research/plane_from_microphones_2026-12-25.md. Left: an exchange that fits equally well (2 to 9 %) is answered wrongly, with the request to check. Two microphones always do.

### BUG-20261227-03 (P2) — long digital silence stops the plane from being heard
- Status: RESOLVED (commit `c9b8689`)
- Found: Muse's overnight tests, 27 December 2026; number given here
- Trigger: as much silence (zeros) as sound, or more
- Wrong result: no aircraft pass found
- 2026-12-27 09:14 IST (Claude): reproduced with 120 to 600 s of zeros around the 120 s test flyover, 0 passes each. Frames without any sound are now left out of every running level. Proof: the
  same five files give the one pass at the same moment and note; test `digital_silence_does_not_hide_a_pass`, and `silence_does_not_change_how_the_sound_looks` for the second
  engine. The passes found in the 40 phone clips are byte for byte the same as before.

### BUG-20261227-04 (P3) — start time in some WAV files is ignored
- Status: RESOLVED (commit `8d85f76`)
- Found: Muse's overnight tests, 27 December 2026; number given here
- Trigger: WAV with an `ICRD` date that ends in a zero byte, as ffmpeg writes it
- Wrong result: start time unknown
- 2026-12-27 09:14 IST (Claude): the zero byte was read as part of the date. Proof: test `wav_date_ending_in_a_zero_byte_is_read`.
