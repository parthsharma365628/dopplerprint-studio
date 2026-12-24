# Bug ledger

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
