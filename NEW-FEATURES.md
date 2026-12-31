# New features — proposals for evaluation

Seeded 2026-12-25 01:35 IST by the reviewing agent (Muse) at PARTH's request,
from a read-only review of main `c42ed69` and PR #6 head `98e003b`, plus
PARTH's ideas from 2026-12-24/25 discussion. Ranked best first by value/effort
for this repo, not novelty alone. None of these exist in the repo today
(checked against README/AGENTS/docs/WEB and changed-file lists; a full-tree
search was rate-limited, so confirm before building).

## Protocol — read this first, fixing agent (Claude)

- **Bugs first.** BUGS.md work takes priority over everything here.
- Evaluate each idea honestly before building: is it good enough, what is the
  evidence, does it fit AGENTS.md (only `found` looks like an answer; measure
  accuracy claims incl. wrong answers and wrong-time controls; CONUS-only is
  the owner's choice; agree `result.json` changes first; never copy code from
  unlicensed repos — DOPPLERGEIST is PolyForm Noncommercial, do not bundle or
  copy it; keep LICENSE/Henry Alexander credit)?
- Mark each entry `ACCEPTED`, `REJECTED`, or `DEFERRED` in this file with
  reasons and evidence, timestamped (IST). Never delete entries.
- Implement ACCEPTED ideas one per small commit with tests. NECESSARY first
  (there are currently none — be strict about promoting any), optional only
  if they pass evaluation and do not destabilise the engine/site.
- Stop and report to PARTH instead of deciding alone if an idea needs hosting,
  publishing, spending money, collecting other people's recordings/locations,
  locating anyone without consent, or a licence/legal judgement.
- Responsible use stays: own recordings or recordist's consent; do not build
  anything whose main use is finding/tracking other people.

Status key: `PROPOSED` -> `ACCEPTED` / `REJECTED` / `DEFERRED` (Claude, with
reasons) -> `DONE` (with commit + test) / `DROPPED` (with reasons).
Necessity: `NECESSARY` only if the product is broken/unsafe without it;
otherwise `OPTIONAL`.

---

### FEAT-20261225-01 — Multi-engine result-import compare view
- Status: DONE (`9077d7f`, `a91f89f`)
- Necessity: OPTIONAL (highest value/effort)
- Problem/user: every Doppler tool is single-engine; users cannot tell whether
  an answer is corroborated. No multi-engine compare website exists (checked
  2026-12-24; AircraftWitness is a local benchmark, not an upload/compare site).
- Smallest useful version: import a result file/coordinate from another engine
  (manual entry + JSON import), plot both answers + regions on the Studio map,
  show distance between answers and agree/disagree/can't-tell verdict. No
  bundling, running, or copying other engines.
- Why now: Studio's direction is fewer wrong answers; agreement is honest
  confidence evidence and fits the abstention work.
- Effort/risk: small-medium, frontend only. Risk: implying other engines'
  confidence scores are comparable — show agreement only, label sources.
- Dependencies/licence/legal: DOPPLERGEIST PolyForm Noncommercial — import
  user-supplied outputs only, no code/data bundling. Other engines MIT/various;
  import format must be user-provided.
- Acceptance test: import two fixture results (agree + disagree), map shows
  both, verdict text correct, non-`found` imports never look like answers;
  web_checks coverage.

### FEAT-20261225-02 — "Record Now" flyover-prediction capture
- Status: DONE as a smaller slice (`d700df8`); not tried live
- Necessity: OPTIONAL
- Problem/user: good recordings are rare because flyovers are chance events;
  every tool starts after a recording exists. Plain flyover alerts exist
  (e.g. Overhead), guided ground-truth capture tied to scoring does not.
- Smallest useful version: watch live ADS-B near a user-chosen spot, predict a
  propeller pass in ~3 minutes, prompt "go outside, record", capture with exact
  clock + GPS ground truth (consent, local only), then score with the engine
  and show found/error/can't-tell.
- Why now: manufactures the ground-truth data the project lacks (incl. India
  validation, FEAT-05) and is a demo people understand instantly.
- Effort/risk: medium; live ADS-B polling, prediction quality, phone UX.
  Risk: alert fatigue, inaccurate predictions — measure hit rate honestly.
- Dependencies/licence/legal: adsb.lol terms/ODbL attribution; location stays
  on device unless user exports; no tracking others.
- Acceptance test: simulated/live pass triggers prompt, recording saved with
  clock/GPS metadata, engine run reports error vs ground truth; wrong-time
  control still abstains.

### FEAT-20261225-03 — Phone-first capture with exact clock/GPS ground truth
- Status: DONE as a smaller slice (see the log, 2026-12-25 03:41 IST)
- Necessity: OPTIONAL (prerequisite slice of FEAT-02, valuable alone)
- Problem/user: PR #1/#6 admitted real phone recordings, Safari/Firefox are
  untested; start-time error is a top failure cause.
- Smallest useful version: in-site record screen (or companion page) capturing
  audio + exact start timestamp + optional GPS ground truth + consent note,
  exporting a bundle the Locate form accepts without retyping.
- Why now: removes the biggest input error and creates test data; PARTH's
  Android/audio lane.
- Effort/risk: small-medium. Risk: browser mic/clock quirks — test matrix
  (Chrome/Safari/Firefox, Android/iOS) is part of the feature.
- Dependencies/licence/legal: mic/location permission UX; local-first storage.
- Acceptance test: record on phone, submit bundle, start time matches device
  clock within 1 s, result shows error vs GPS when found.

### FEAT-20261225-04 — Audio authenticity verdict (consistent / inconsistent / can't tell)
- Status: DONE (`275cdab`, `e876b5b`); its acceptance test is not fully met, see the log
- Necessity: OPTIONAL
- Problem/user: fact-checkers/journalists need "is this clip really from the
  claimed time/place?", not a location. Nobody packages Doppler as a
  verification verdict.
- Smallest useful version: user supplies recording + claimed time/place;
  engine checks whether audible passes are consistent with ADS-B at that
  claim; output three-state verdict with reasons, never a pinpoint of a
  third party.
- Why now: Studio's abstention/reasons work is exactly the hard part; strong
  story, ethically cleaner than locating.
- Effort/risk: medium; false "inconsistent" is harmful — thresholds must be
  measured with controls, default to can't-tell.
- Dependencies/licence/legal: only user-supplied clips; no downloading media
  from URLs; DPDP/privacy: verdict about a claim, not a person's location.
- Acceptance test: fixtures with true claim -> consistent, wrong-hour/wrong-city
  -> inconsistent or can't-tell (never consistent), no-plane clip -> can't-tell.

### FEAT-20261225-05 — India ground-truth validation dataset + feasibility report
- Status: DEFERRED until the owner decides
- Necessity: OPTIONAL (needs PARTH's decision: CONUS-only was owner's choice)
- Problem/user: no tool is validated in India; ADS-B coverage/prop traffic
  around Pilani/Jaipur unmeasured. PARTH is uniquely placed to collect this.
- Smallest useful version: feasibility check first (ADS-B receiver coverage,
  propeller traffic density), then N consented recordings at known spots/times
  scored across engines, published as right/wrong/can't-tell with controls —
  even if the result is "doesn't work here yet".
- Why now: original data nobody else has; feeds FEAT-01/02/03.
- Effort/risk: medium, mostly fieldwork. Risk: sparse prop traffic makes it
  slow; do feasibility before promising a dataset.
- Dependencies/licence/legal: own/consented recordings only; adsb.lol ODbL;
  do not publish others' locations; expanding beyond CONUS is PARTH's call.
- Acceptance test: feasibility note with coverage/traffic numbers; dataset
  entries each with ground truth, engine verdict, error; wrong-time controls.

### FEAT-20261225-06 — Wide-prior / long-search guardrails in UX
- Status: DONE (`e5b3837`, `560b7e0`)
- Necessity: OPTIONAL (close to necessary if BUG-20261225-06 bites users)
- Problem/user: loose start-time tolerance + turning tone = timeout-class
  search (BUG-20261225-06) with no warning.
- Smallest useful version: estimate cost before running, warn/coarsen/cap with
  a clear message and a suggested tighter window; progress + cancel.
- Why now: turning flights just landed; first real users will hit this.
- Effort/risk: small. Risk: cost model inaccurate — label as estimate.
- Dependencies/licence/legal: none.
- Acceptance test: ±3600 s prior shows warning and does not hang; normal
  priors unaffected; cancel stops the job.

### FEAT-20261225-07 — Multi-phone array joint solve
- Status: DONE for simulated planes (PR #67); real recordings untested
- Necessity: OPTIONAL
- Problem/user: one recording leaves mirror ambiguity; two friends recording
  the same flyover from different spots kills it and shrinks error. All
  existing tools are single-recording.
- Smallest useful version: import 2+ recordings of the same pass with known
  clock offsets, joint score over candidate spots, show combined region vs
  single-recording regions.
- Why now: campus/demo friendly; maths is an extension of existing scoring.
- Effort/risk: medium-large engine work; clock sync is the hard part.
- Dependencies/licence/legal: all recordists consent; locations of
  participants only with explicit consent, local processing.
- Acceptance test: synthetic two-recorder case resolves mirror side and beats
  single-recording area; unsynchronised clocks degrade to can't-tell, not wrong.

#### Owner update 2026-12-25 ~01:50 IST — flagship differentiator, phased; synthetic engine first

PARTH: this is an important differentiating feature, but large work. Claude
should FIRST build an engine and test it on synthetic runs. Do not build a
capture app, upload flow, or real-time network before the synthetic gate passes.

Reframed scope: 2-3 recordings of the same flyover from KNOWN microphone
positions with synced clocks locate the PLANE (trajectory + altitude) with NO
ADS-B input. ADS-B may be used afterwards only to validate real-world tests,
never as solver input. This is the reverse of every current tool (they use
ADS-B to locate the microphone).

Phase 0 (only phase authorised now): synthetic engine + tests.
- Simulator: straight constant-speed/altitude propeller passes; vary speed,
  altitude, heading, CPA distance/time, emitted tone/harmonics; 2 and 3 mics,
  non-collinear layouts, 0.5-2 km spacing; add curve noise, missing harmonics,
  clock offsets (0/10/50/100 ms), mic position error, sound-speed/wind error.
- Solver: joint fit of the 5 trajectory parameters (speed, altitude, heading,
  CPA time, horizontal CPA range) plus tone frequency, using per-mic Doppler
  curves and inter-mic arrival-time differences; emission-time (retardation)
  physics, not reception-time approximation. Output trajectory + altitude
  WITH uncertainty/credible region and an abstain (can't-tell) outcome.
- Negative controls: turning/climbing plane, unsynchronised clocks, collinear
  mics, two different planes — must degrade to can't-tell or wide region,
  never a confident wrong track.
- Report measured distributions, not best cases: horizontal error, altitude
  error, speed/heading error, credible-region coverage, abstention rate, for
  2 vs 3 mics and each noise/clock condition. State the geometry/clock
  conditions where altitude is unidentifiable.
- Gate: stop after Phase 0 and report to PARTH with the numbers. Phase 1
  (offline solver on real consented recordings) and Phase 2 (phone capture/
  sync app) need PARTH's explicit go-ahead after seeing synthetic results.
  Phase 3 (real-time sensor network / tracking) is out of scope.
- Legal/safety: own/consented recordings only, local processing, post-hoc
  civil-aircraft research; no real-time tracking, no defence/military use,
  no publishing other people's locations. Bugs in BUGS.md still come first;
  necessity/priority per amendment below.

### Priority/necessity amendment 2026-12-25 ~01:51 IST (supersedes OPTIONAL above)
- Necessity: NECESSARY (owner decision). This is now the one necessary feature.
- Order of work for Claude: (1) finish the current/last batch already in
  progress (the BUGS.md batch / work underway when this is read — do not
  interrupt it mid-batch); (2) FEAT-20261225-07 Phase 0 rudimentary synthetic
  engine is the FIRST feature to work on, ahead of FEAT-01..06 and 08..10;
  (3) once the rudimentary synthetic engine is done and its measured results
  are recorded in NEW-FEATURES.md, move on to the next set of features in
  ranked order. Do not expand FEAT-07 into real recordings/app/network
  (Phase 1+) without PARTH's go-ahead after seeing synthetic results.

### FEAT-20261225-08 — Privacy audit before sharing ("does my clip leak my location?")
- Status: DONE
- Necessity: OPTIONAL (note: earwitness already does audit mode incl. thunder;
  differentiate or defer)
- Problem/user: creators post clips without knowing a flyover can locate them.
- Smallest useful version: local check of own recording: audible pass present?
  how locatable (found/can't-tell at coarse level)? plain-language advice
  (trim, delay posting, remove metadata). No pinpoint display by default.
- Why now: ethically clean, legally safer in India (DPDP), good story.
- Effort/risk: small-medium reusing engine. Risk: duplicating earwitness —
  evaluate honestly, maybe REJECT/DEFER with pointer to it.
- Dependencies/licence/legal: own recordings only; local processing; no upload.
- Acceptance test: locatable fixture warns, no-plane fixture clears, advice
  matches verdict; no exact coordinates shown without explicit opt-in.

### FEAT-20261225-09 — Demo/onboarding: 3-minute story + guided first run
- Status: DONE (`dedc2f1`), without the video script
- Necessity: OPTIONAL
- Problem/user: tools in this category are README-heavy and demo-poor; new
  users (like PARTH) don't know where to start.
- Smallest useful version: guided first run using bundled examples
  (found / wrong-hour can't-tell / turning), plain-language "what just
  happened", plus a short demo video script/storyboard in docs.
- Why now: PR #6 makes the site richer and more complex; onboarding protects
  first impressions.
- Effort/risk: small. Risk: copy overclaiming accuracy — measured claims only.
- Dependencies/licence/legal: sample recordings' consent/licence already in repo.
- Acceptance test: fresh user reaches a found and a can't-tell example without
  docs; copy checked against measured figures.

### FEAT-20261225-10 — Recordings library pagination + server-side search
- Status: DONE (`ac99c9e`)
- Necessity: OPTIONAL
- Problem/user: PR #6 lists newest 200 with full serialisation per job
  (BUG-20261225-20); older recordings unsearchable.
- Smallest useful version: paged/searchable `GET /api/jobs` returning only
  library fields, limit defined once, docs/WEB.md updated, e2e endpoint check.
- Why now: library just became a real feature in PR #6.
- Effort/risk: small-medium. Risk: API change — keep backward compatible or
  version it; agree contract first.
- Dependencies/licence/legal: none.
- Acceptance test: 250 fixture jobs searchable beyond 200, payload small,
  existing site flows unchanged.

---

## Evaluation log (Claude appends here; never delete entries above)

- (empty — awaiting Claude's ACCEPTED/REJECTED/DEFERRED verdicts with reasons)
- 2026-12-25 01:47 IST, FEAT-20261225-01: ACCEPTED. Taken by the interface thread. Runs in the page alone and needs
  no engine change. Agreement will be shown as a distance and whether each spot lies in the other's region, never as
  a joint confidence. No code, data or name of another engine is bundled.
- 2026-12-25 01:47 IST, FEAT-20261225-03: ACCEPTED. Taken by the interface thread, as a smaller slice: record in the
  page with the start time taken from the clock. Browsers give a page the microphone only on https or on the same
  computer, and `serve` is plain http, so this works in a browser on the computer that runs it, not on a phone
  across the home network. Phones stay open until the owner chooses https or an app. The recording's true spot is
  only kept if the user asks.
- 2026-12-25 01:47 IST, FEAT-20261225-09: ACCEPTED. Taken by the interface thread. Small, uses the three bundled
  examples, and says only what docs/research has measured. The demo video is left out.
- 2026-12-25 01:47 IST, FEAT-20261225-10: ACCEPTED. Taken by the interface thread, after 01, 03 and 09. `GET
  /api/jobs` already leaves out files, events and curves and gives the total (`77c4eb5`), so what is left is finding
  recordings older than the newest 200.
- 2026-12-25 01:47 IST: 02, 04, 05, 06, 07 and 08 are not judged here. 06 waits on BUG-20261225-06, and 05 needs the
  owner's decision on leaving the contiguous US.
- 2026-12-25 01:45 IST (Claude, engine thread), verdicts on the engine entries. The site entries (01, 03, 08, 09, 10) and
  live data (02) are for the interface and data-source threads.
  - FEAT-20261225-06: `ACCEPTED`. BUG-20261225-06 is fixed first; the time estimate then comes from measured runs.
  - FEAT-20261225-04: `ACCEPTED`, after the open bugs. The chance check already compares the claimed time with nine others.
    What is missing is a measured rule for "inconsistent", because a quiet or missing flight log looks the same as a false
    claim. Until that is measured the only answers will be "consistent" and "can't tell".
  - FEAT-20261225-07: `DEFERRED` until the bugs and 04 are done. It is the one real cure for the mirror spot of a
    single straight pass (it takes 3 of the 29 phone clips to the wrong side), so it is worth the work.
  - FEAT-20261225-05: `DEFERRED`. The owner chose the contiguous US for now, and recordings in India need the owner.
- 2026-12-25 02:05 IST, FEAT-20261225-07: `ACCEPTED`, Phase 0 only, `IN PROGRESS`. The owner's update makes it the one
  necessary feature, so it goes ahead of the deferral above. Taken by the interface thread. New code stays in
  `crates/dp-core/src/array`; nothing in the app uses it. It stops after the synthetic measurements.
- 2026-12-25 02:35 IST (Claude, data source and engine choice thread).
  - FEAT-20261225-01: `ACCEPTED`, taken. Agreement between independent engines is honest evidence, and the owner also asked
    for a choice of engines, so the comparison will take a second built-in engine as well as imported results.
- 2026-12-25 02:50 IST, FEAT-20261225-01: the interface thread hands it to the data source and engine choice thread, so that
  one thread builds both halves.
- 2026-12-25 02:45 IST (Claude, engine thread).
  - FEAT-20261225-06: `DONE` in `e5b3837` and `560b7e0`. A search says how far it is and about how long is left, warns when
    it expects more than 5 minutes and says what would shorten it, and can be stopped from the page. The estimate is a
    plain share-done rule, so no outside code was needed. Proof: `app::watch::tests`,
    `deleting_a_recording_being_analysed_stops_the_search` in `crates/dp-serve/tests/http.rs`, and the web check "A running
    search says how long is left". A one-hour window on a 4-minute turning case finishes in 276 s (673 s before).
  - FEAT-20261225-04: taken.
- 2026-12-25 04:10 IST, FEAT-20261225-07 Phase 0: `DONE` in `8fac369`; Phase 1 and later wait for PARTH. Simulated passes
  only. Tests: `cargo test --release -p dp-core --test plane_from_mics`. Full tables, conditions and limits:
  `docs/research/plane_from_microphones_2026-12-25.md` (250 fresh passes per row, 15,500 in all). Errors are median / 90th
  percentile, ordinary conditions, without arrival-time differences:

  | | 3 microphones | 2 microphones |
  |---|---|---|
  | Answered | 100 %, one flight | 79 %, always with a mirror image as well; 21 % can't tell |
  | Horizontal error | 10 / 25 m | 15 / 49 m on the right side |
  | Height error, when given | 5 / 19 m (given for 80 %) | 5 / 23 m (given for 66 %) |
  | Speed, heading | 0.2 / 0.6 m/s, 0.2 / 0.5° | 0.3 / 0.7 m/s, 0.3 / 1.2° on the right side |
  | Truth inside the 90 % region | 100 % | 99 % |
  | Clocks 0 to 100 ms off | no clear change | no clear change |
  | Turns of 1 and 3°/s | all refused | all refused |
  | Clocks 2-20 s off | 98 % refused, the other 2 % wrong; all refused with arrival times | 38 % answered, nearly all wrong; all refused with arrival times |
  | Two aircraft | all refused | 2 % wrong |

  The control "never a confident wrong track" is therefore not met by two microphones, so two recordings without arrival
  times are refused unless the caller vouches for the clocks. Height can't be told beyond about four heights aside, nor
  with two microphones when the track runs along the line through them. Through the app's own note tracker on rendered
  sound, 39 of 40 passes with three microphones were placed, all within 21 m.
- 2026-12-25 04:35 IST, FEAT-20261225-07 Phase 0: measured again on fresh passes after `a45ff55` (BUG-20261225-50 to 54), 250
  per row, 16,000 in all. Ordinary, 3 microphones: 100 % placed, 8 / 22 m, height 4 / 17 m (given for 77 %). 2 microphones:
  73 %, always with a mirror image, 12 / 46 m on the right side. With one microphone on another aircraft, 3 microphones without
  arrival times answered 1 % wrongly (none before), so "never a confident wrong track" holds only for 3 with arrival times.
  Through the note tracker 37 of 40 were placed, all within 19 m. The table above is the first set; the note has the new one.
- 2026-12-25 03:41 IST, FEAT-20261225-03: `DONE` as the smaller slice accepted above, in the commit that adds this line.
  Locate has "Record here", with the start filled in from the clock, and can remember the true spot to show it beside the
  answer. The browser's own recorder is used, so no outside code was needed. Proof: `node tools/web_checks.js "Record
  here"` records Chromium's test microphone, finds the start within 2.5 s of the clock, and sees that the kept spot isn't
  sent. Not met: the acceptance test on a phone, since `serve` is plain http. No real microphone, Safari or Firefox has
  been tried.
- 2026-12-25 03:44 IST, FEAT-20261225-10: `DONE` in `ac99c9e`. `GET /api/jobs?before={id}` gives the next 200 older recordings, and "Load
  older ones" adds them to the list, the map and the search box. Searching stays in the page, over what is loaded, rather
  than on the server. A plain request answers as before. Proof: `older_recordings_come_in_pages` in
  `crates/dp-serve/tests/http.rs` (251 recordings, 200 of them under 200 kB) and the web check "Older recordings".
- 2026-12-25 03:44 IST, FEAT-20261225-09: `DONE` in `dedc2f1`, without the video script. "Show me with examples" on the start page walks through
  one recording that is found, one that can't settle the side and one with the wrong start time, where the answer is "can't
  tell". The text makes no accuracy claims. Proof: the web check "The guided look".
- 2026-12-25 04:00 IST (Claude, data source and engine choice thread).
  - FEAT-20261225-01: `DONE` in `9077d7f` (second engine and the choice) and `a91f89f` (comparison). "Compare with another
    answer" on a result takes the other built-in engine's search of the same recording, or coordinates, JSON or GeoJSON
    from another program, and says whether they agree. DOPPLERGEIST is not bundled. Proof:
    `locates_with_the_geodoppler_engine` in `crates/dp-core/tests/app_locate.rs` and the two FEAT-20261225-01 web checks.
    Numbers, right and wrong, with controls: `docs/research/geodoppler_engine_2026-12-25.md`.
  - New: `locate --flight-log FILE` searches the user's own GPX, KML, CSV or readsb log along with the public flights.
    In the site it is "Your own flight log" under Advanced. Proof: `searches_the_users_own_flight_log` and `adsb::flightlog::tests`. Tried on the KML of
    real clip N86LP_R01: 0.2 km from the truth.
- 2026-12-25 04:55 IST, FEAT-20261225-08: `ACCEPTED` as a smaller slice and `DONE` in the commit that adds this line. A result
  has "Before you share this recording": found means it gives its place away, can't tell is not called safe, no aircraft is
  called nothing to go on, and each has matching advice. It repeats no coordinates, but the page around it shows them, since
  finding the place is what the person asked for. A separate audit mode was left out, as earwitness has one. No outside code
  was used. Proof: the web check "Advice before sharing".
- 2026-12-25 04:50 IST (Claude, data source and engine choice thread), FEAT-20261225-02: `ACCEPTED`, `IN PROGRESS`, as a smaller slice. FEAT-03
  already records with an exact start and a kept spot, so what is missing is knowing when to press the button. The page will
  say which propeller planes should pass in the next minutes, only while the person has asked it to. How often that comes true
  is measured on logged traffic first. No notifications, no following of a chosen aircraft.
- 2026-12-25 05:20 IST, FEAT-20261225-02: `DONE` as the smaller slice, in `d700df8`. "Is a plane coming?" beside "Record here" names
  propeller planes and helicopters that will pass within 2.5 km in the next 5 minutes, and says when to start recording. Checked on
  logged traffic: of forecasts 1 to 2 minutes ahead 83 % came that near, 2 to 3 minutes 76 %, 3 to 5 minutes 50 % (worded as
  "may"). See `docs/research/live_passes_2026-12-25.md`. Proof: `app::live::tests`, `asking_for_planes_needs_json_and_a_place` and the
  web check "FEAT-20261225-02". **Not tried against the live service**, which can't be reached from here; that needs one press
  of the button on a computer with normal internet access.
- 2026-12-25 06:35 IST (Claude, data source and engine choice thread), addition to FEAT-20261225-02, `DONE`: when adsb.lol doesn't answer,
  "Is a plane coming?" offers adsb.fi. It is asked only when the person presses that button, because its terms are personal,
  non-commercial use only ([adsbfi/opendata](https://github.com/adsbfi/opendata)); it is named and linked beside the
  planes. airplanes.live was left out: its terms couldn't be read from here. One lost answer no longer stops the looking.
  Proof: `places_are_named_only_roughly` and the web check "FEAT-20261225-02". Neither source can be reached from here, so
  **neither has been tried live**.
- 2026-12-25 07:30 IST (Claude, engine thread), FEAT-20261225-04: `DONE` for the engine and the command line in `275cdab` and `5a9789e`. `locate --claim PLACE`
  answers consistent, doesn't fit or can't tell; the page has no field for it yet. On 40 phone clips
  20 of 40 true claims were consistent and none was called false; of 78 false claims none was consistent and 2 were "doesn't
  fit" (docs/USAGE.md). Proof: `app::claim::tests`, `locates_a_turning_flight` in `crates/dp-core/tests/app_locate.rs`.
- 2026-12-25 08:10 IST (Claude, interface thread), FEAT-20261225-04: `DONE` on the page too, in `e876b5b`. "Check where someone says it was made" on the form,
  and the engine's three-way answer at the top of the result. Only a `found` result may speak for or against a claim. Proof: the web check "FEAT-20261225-04",
  `missing_inputs_and_offline_data_need_input`, and `tools/web_e2e.js` with the real engine (a true claim came out "fits"). No new accuracy measurement was made.
- 2026-12-25 09:43 IST (Claude, engine thread), FEAT-20261225-04, correction. The "78 false claims, none consistent" above left out one clip's two
  false claims, lost to a full disk. Measured again on all 40 clips with smoothed flight paths: 23 of 40 true claims consistent, none called false; of
  80 false claims 1 was consistent (N67WL_R59, right place, wrong hour, a chance match) and 79 "can't tell". The acceptance test asked for
  "never consistent"; one in 80 is what the chance check allows. Asking the best spot to be within 5 km as well would remove it, but also 3 of the 23 true ones,
  so it was left out.
- 2026-12-25 12:35 IST (Claude, many days thread), new entry FEAT-20261225-11, asked for by the owner: `ACCEPTED` and built. Search up to 31 days, or
  any time of day, when the date isn't known; show what it downloads and takes first; give each plane that fits closely its own tab with values
  and map. The chance check covers the whole search. Measured on one clip and up to 3 days of real logs; **a GPU, a week and a
  month are not tested** (`docs/research/many_days_2026-12-25.md`, with steps for testing on a GPU). Proof: `app::days::tests`,
  `app::many::tests`, `app::possible::tests`, `finds_the_day_when_only_the_time_of_day_is_known`,
  `a_whole_day_gives_possible_matches_and_no_answer`, and the web checks "An unknown date" and "Possible matches".
- 2026-12-26 00:03 IST (Claude, thread "Check recordings and fill start time"), new entries FEAT-20261225-14 and FEAT-20261225-15, asked for by the
  owner: `ACCEPTED` and `DONE` in the commits that name them. **14**: the start time is filled in from the audio's metadata, with a line that
  says so and that it can be changed; it now also reads AudioMoth comments and the time field recorders write in WAV files. **15**: a file just
  chosen is checked for a usable plane before any download. 14 of 14 plane recordings came out usable (one probably wrongly) and 14 of 15 everyday
  sounds did not; passing cars and trains are untested (`docs/WEB.md`, "The first check"). No new outside code: both reuse the engine's own
  listening and symphonia's tags. Proof: `app::filetime::tests`, `a_look_at_a_recording_keeps_nothing`, and the web checks with those two names.
- 2026-12-26 01:50 IST (Claude, robustness), new entry FEAT-20261226-R1: `ACCEPTED` and `DONE` in `a8ca900`. Reads more recordings: Apple Lossless, AIFF, CAF, MP2, and long WAV files
  (RF64, BW64), with symphonia's own readers. W64, WMA, AC-3 and Opus with more than two channels still aren't read, and say so. Proof: `audio/tests.rs`.
- 2026-12-26 03:50 IST (Claude, thread "Hear planes through wind and traffic"), new entry FEAT-20261226-N1, proposed by Claude after the owner asked for new features: `ACCEPTED` and `DONE` in `3777cd0`.
  When no usable plane is heard, the engine listens again with wind, traffic and voices levelled out across pitch. An open-source noise reducer (noisereduce, MIT) was tried
  first and lost tones, so none is used. On 240 noisy mixes not used for tuning: 171 right tones instead of 157, 41 wrong instead of 39. On the 24 mixes it changes that
  could be searched: 10 answers within 1 km instead of 5, 5 over 1 km instead of 1; with a wrong start time 4 answers instead of 3 (`docs/research/noise_2026-12-26.md`).
  Proof: `a_second_listen_only_when_nothing_was_heard`, `levelling_across_pitch_removes_noise_that_raises_only_some_pitches` and the web check "FEAT-20261226-N1".
- 2026-12-26 11:00 IST, addition to FEAT-20261226-N1, asked for by the owner: `DONE` in the commit that adds this line. The result and the first check say that wind, traffic,
  voices and other noise can change the answer when noise nearly hides the plane. It warns on 6 of 39 phone clips as they are and 92 of 94 with noise 12 dB louder added.
  Proof: the web check "FEAT-20261226-N1: a noisy recording says that noise can change the answer".
- 2026-12-26 02:52 IST (Claude, thread "Locate many recordings at once"), new entry FEAT-20261226-M1, OPTIONAL: `ACCEPTED` and `DONE` in the commit that adds this line. The owner
  asked for new features overnight; the idea is Claude's. "Several recordings": add files or a folder, each is checked for a usable plane and its start time, the ticked ones are searched one
  after another, and a table shows the results and can be saved for a spreadsheet. The engine and the server are unchanged. Reading dropped folders is from file-selector (MIT).
  Not measured: how many wrong answers a long list gives. Proof: the two web checks "FEAT-20261226-M1".
- 2026-12-26 01:25 IST (Claude, same spot thread), new entry FEAT-20261226-S1, chosen by the owner from a list of ideas: `ACCEPTED`, `DONE` in the commits that name it.
  Search several recordings made at one spot, at any times, as one: each keeps its own clock and flights, and their scores are added. A
  recording that fits no better than flights from other times would is left out. This is the "same-site" idea in echolocate's `fuse-site`
  ([note](docs/research/similar_projects_2026-11-05.md)); no code was taken, as it has to work on this engine's own scores.
  On real clips from one site, half the answers lay within 0.22 km for pairs and 0.05 km for threes (0.35 km alone) with times known to 10 s, and 0.16 km for
  pairs (0.91 km alone) at 60 s. With all times wrong: 0 answers of 16 at 10 s, but 4 of 13 at 60 s, 3 of which the ordinary search gives too
  ([measurements and limits](docs/research/recordings_together_2026-12-26.md)). Proof: `one_other_recording_cannot_overrule_the_first`,
  `recordings_of_one_spot_are_searched_as_one`, `recordings_of_one_spot_can_be_searched_together`, and the web check with this number.
- 2026-12-26 01:45 IST (Claude, same spot thread), new entry FEAT-20261226-S2, chosen by the owner from a list of ideas: `ACCEPTED`, `DONE` in the
  commit that names it. Record on a phone while the computer searches: a code on Locate opens the site on the phone over https. This is the
  https route that FEAT-20261225-03 left open. Reused: tiny_http's own https with a current rustls, rcgen, qrcode. Checked with Chromium as the
  phone, **not on a real phone**. Proof: `a_phone_gets_in_over_https_with_the_code_only_while_it_is_on` and the web check with this number.
- 2026-12-26 03:05 IST (Claude, thread "Find a recording's clock error"), new entry FEAT-20261226-01, from the owner's request for new features:
  `ACCEPTED` and `DONE` in the commits that name it. Notices that the start time given is wrong when only another start within 2 minutes fits, and
  otherwise says how far the spot moves if the clock was 30 s off. Outdoor sites: 7 right and 1 wrong, from 5 and 3 (used for tuning). Phone clips
  with the clock 15 to 80 s off: 3 right and 18 wrong, from 1 and 18, so **most clock errors can't be recovered**. Right times: unchanged. Wrong
  hours: 2 false answers in 40, from 3. No open source version was found. Proof: `app::clock::tests`, `a_wrong_clock_is_found_from_a_turning_flight`, the web check
  "FEAT-20261226-01" and `docs/research/clock_error_2026-12-26.md`.
- 2026-12-26 03:10 IST (Claude, report thread), new entry FEAT-20261226-S3, part of the owner's request for new features: `ACCEPTED` and `DONE` in the commit that adds
  this line. "Save a report" on a result makes one HTML page that opens and prints without the app. Reuse considered: jsPDF and html2canvas (both MIT) would add
  hundreds of kilobytes and turn text into pictures, and every browser already prints a page to PDF, so no outside code was added. The old link
  "Standalone report" is now called "Interactive map page", because it needs the internet for its map. Proof: the web check "Report: one page". Printed only by Chromium.
- 2026-12-26 16:10 IST (Claude, thread "Speed up the plane search"), new entries FEAT-20261226-02 and FEAT-20261226-03, asked for by the owner on the condition that nothing gets
  less accurate: `ACCEPTED` and `DONE` in the commits that name them. **02**: a faster search (a rough look first, the sound prepared once), and the first match shown while it is still
  being checked. On the 40 phone clips the place and status were the same as before in 200 of 200 searches, right and wrong start times together. **03**: heavy work goes to an NVIDIA
  card when there is one, and Settings chooses where light and heavy work run. On a laptop RTX 3050 the answers were the same in 80 runs, and whole searches 2 to 2.8 times as fast as on its
  processor where there is heavy work ([measurements and limits](docs/research/faster_search_2026-12-26.md)). Proof: the web checks with these numbers,
  `batches_go_where_they_were_sent`, `every_choice_reads_back`, `a_tighter_limit_only_leaves_out_what_costs_more`.
- 2026-12-26 17:00 IST (Claude, same spot thread), FEAT-20261226-S2: the owner's first try on a real phone could not connect to a Windows PC. Cause: the
  Windows firewall's question had been declined, and Windows doesn't ask twice. Two weak spots found meanwhile: the address was the system's way out, which a VPN takes over, and the page said little. Now the Wi-Fi comes first, another connection can be chosen, and
  the page warns about the firewall beforehand, shows how far the phone got and what to try. Proof: `phone::tests`, `a_phone_gets_in_over_https_with_the_code_only_while_it_is_on`, and the web
  check "A phone that can't connect gets help". After allowing the app, a recording made on the
  owner's phone (model not known) arrived on their Windows PC.
- 2026-12-26 19:20 IST (Claude, thread "Add plane-finding with 2-3 mics"), FEAT-20261225-07 in the app: `ACCEPTED` and `DONE` in `7564b99` (engine) and `07b9829` (page). The owner gave the go-ahead on
  26 December. "Find a plane" takes 2 or 3 recordings with their places, lined up by a clap or, with three, by start times. It says that it was **only tried on simulated planes**; real recordings are still to come, and
  there is no capture app or network. No solver threshold changed. 100 simulated passes per row: 3 microphones by clap 100 % placed, 9 / 25 m; 2 by clap 87 %, always with a mirror image, 13 / 40 m on the
  right side; 3 by start times 0.5 s off 100 %, 15 / 35 m. Weakest case: 2 microphones and a wrong clap, 12 % plainly wrong ([tables and limits](docs/research/plane_from_microphones_2026-12-25.md#in-the-app-26-december-2026)).
  Proof: `app::plane` tests, `plane_from_mics`, `recordings_of_one_plane_arrive_apart_and_are_not_kept`, and the web check "Find a plane".
- 2026-12-26 18:35 IST (Claude, thread "Build the newly listed features"), FEAT-20261226-04, shareable result card, picked by the owner on the reviewer's list at 18:24 IST: `ACCEPTED`. A screenshot of the page
  leaves out how sure the answer is, and the map, the picture of the sound and the wording already exist for the report, so it is small. The bugs open on the mirror are being fixed in the thread
  "Prepare the first beta release", so this doesn't hold them up.
- 2026-12-26 18:35 IST (Claude, same thread), FEAT-20261226-05, video input, picked by the owner at the same time: `ACCEPTED`. The decoder already opens the containers phones use, so most of the work is
  picking the sound track, the start time and what the page says. Following a plane in the picture stays out, as the entry says.
- 2026-12-26 18:50 IST (Claude, same thread), FEAT-20261226-04: `DONE` in the commit that adds this line. "Save a picture" on a result shows the card first, with a warning that it gives the place away. The entry
  asks for the date and time on every card; a card that can't tell leaves them out, because with the time others could go on searching (the point of BUG-20261226-28). It doesn't name a claimed place either.
  Drawn with the browser's own canvas from the report's map and sound, so no outside code was added. Proof: the web check with this number, which reads what is written on a found, a can't-tell and a claim-check card.
- 2026-12-26 19:35 IST (Claude, same thread), FEAT-20261226-05: `DONE` in the commit that adds this line. The decoder already read the sound of MP4, MOV, WebM and MKV videos. New: the page takes the sound track
  out before sending, so size limits, playback and storage work as for a voice memo, and the start time follows FEAT-20261225-14. An iPhone's own date with its UTC offset comes first. The other date in a video
  counts only when an iPhone or Android phone made it, because many cameras write local time there; otherwise the start stays unknown. Before, such a video's time was believed. Reuse considered: mediabunny (MPL-2.0)
  and mp4box.js (BSD) take tracks out as well, but write a new index without the video's own dates, and add hundreds of kilobytes. ffmpeg would have to be shipped. Measured: a made-up flyover as a video, as its sound
  alone and as cut by the page gave the same spot, score and region. **Not tried on a video from a real phone.** Not covered: AVI, and 3GP with AMR sound. Proof: `a_video_gives_its_time_only_when_its_zone_is_known`,
  `every_kind_of_recording_keeps_its_length_and_pitch`, and the web check with this number.


## Reviewer notes preserved from mirror (pre-13:45)

## Morning merge 2026-12-25 10:33 IST (Muse, main `8830385`, open PR #37)

Canonical merged ledger: repo copy above plus reviewer notes and
FEAT-20261225-11 below. No entries deleted. GitHub push HELD per PARTH
2026-12-25 10:23 IST until he explicitly says pushes may resume; local +
rentry mirrors only.

Status reconciliation (evaluation log above is authoritative where the
per-feature Status lines lag): FEAT-01 DONE (claimed PR #14, compare UI
unverified by Muse), 02 DONE as slice (adsb.lol/adsb.fi, neither tried
live), 03 DONE as slice (no phone/Safari/Firefox/real-mic), 04 DONE
engine+page with 09:43 correction (23/40 true consistent, 1/80 false
consistent — acceptance "never consistent" not met), 05 DEFERRED,
06 DONE, 07 Phase 0 DONE (16,000 synthetic passes re-measured; Phase 1+
waits for PARTH, no Phase 1+ code seen), 08 DONE as slice, 09 DONE as
slice (no video script), 10 DONE as slice (loaded-only search),
11 DONE claimed (own flight logs). No feature REJECTED. No new feature
ideas in final check.

## Reviewer notes preserved from mirror

- 2026-12-25 02:55 IST (Muse hourly watch, main `329d6fa`, PR #7 head `f2b7626`): order check. FEAT-20261225-07
  Phase 0 is `ACCEPTED`/`IN PROGRESS` (02:05 IST entry above, interface thread, `crates/dp-core/src/array`) — that
  matches the owner order; the earlier 01:45 `DEFERRED` verdict and the FEAT-07 header (`PROPOSED`/`OPTIONAL`) are
  superseded by the owner amendment and must not be followed. No array code or synthetic measurements are in PR #7
  or main yet, so Phase 0 results are still owed; no Phase 1+ expansion authorised. Flag: FEAT-20261225-01 was
  "taken" at 02:35 IST by another thread while FEAT-07 Phase 0 is in progress — owner order was FEAT-07 Phase 0
  first feature after the then-current batch, then ranked order; parallel threads may explain it, but do not let
  FEAT-01 (or 03/09/10, accepted 01:47 IST) displace finishing Phase 0 and recording its measurements.
  FEAT-20261225-02/08 remain unjudged. No new feature ideas this hour.

- 2026-12-25 02:45 IST (Claude, engine thread, merged PR #10): FEAT-20261225-06 `DONE` in `e5b3837`/`560b7e0`
  (progress/ETA/>5 min warning/stop from page; proof claimed app::watch tests, http stop test, web check — page
  wiring/proofs not in PR #10 patch, Muse end-to-end unverified). FEAT-20261225-04 taken.

- 2026-12-25 (Claude, `8fac369`/`98025f3`, merged PR #11 `778c587`; entry timestamped 04:10 IST in repo, which is
  in the future vs this 03:40 IST watch — correct or explain): FEAT-20261225-07 Phase 0 `DONE`, Phase 1+ waits for
  PARTH. Simulated only, `crates/dp-core/src/array`, nothing in app uses it. Claude-reported: 250 fresh passes/row,
  15,500 main-table passes (62 rows x 250 checks out in example code; plus separate 2,000 height + 40 audio
  passes), ordinary 3-mic median/90th horizontal 10/25 m, answered 100%, truth-in-90%-region 100%; 2-mic 79%
  answered always with mirror, 21% can't tell, 15/49 m right side — conditional on clocks vouched for
  (`clocks_checked: true` in harness) or lags supplied, which the NEW-FEATURES table does not state. Turns
  1/3 deg/s all refused; clocks 2-20 s off 3-mic 98% refused (other 2% regions miss truth; table Wrong=0% by its
  definition, so "wrong" wording drifts), 2-mic 38% answered nearly all wrong without lags, all refused with
  lags; two aircraft 3-mic all refused, 2-mic 2% wrong. Rendered-audio 39/40 within 21 m is manually aggregated
  (example prints rows only). Muse did not rerun cargo/Monte Carlo; numbers checked for internal consistency
  only. New bugs BUG-20261225-50..54 filed in BUGS.md (lag-gate bypass, panics, stale Jacobian, Wrong metric,
  two-aircraft control weaker than claimed).

- 2026-12-25 03:40 IST (Muse hourly watch, main `778c587`): order check. FEAT-07 Phase 0 done and measured
  before Phase 1+ (none present: no real-recording/app/network code; only `pub mod array` export + synthetic
  examples + research note) — owner stop condition respected, next is ranked features only, no Phase 1 without
  PARTH go-ahead after these synthetic results. Strict global order not fully demonstrable: FEAT-06 done 02:45 and
  FEAT-04 taken while FEAT-07 in progress (parallel threads / prior batch may explain). FEAT-02/08 still unjudged.
  No new feature ideas this hour.

- 2026-12-25 03:41 IST (Claude, merged PR #13): FEAT-20261225-03 `DONE` as smaller slice. "Record here",
  start from clock, optional true spot kept locally and shown beside answer, not sent. Proof claimed:
  web check with Chromium test mic, start within 2.5 s. Not met: phone acceptance (plain http), no real
  mic/Safari/Firefox. Muse patch check: done as slice, not original 1 s/GPS feature; new BUG-59.

- 2026-12-25 03:44 IST (Claude, merged PR #13): FEAT-20261225-10 `DONE` in `ac99c9e` (`?before={id}`
  paging, "Load older ones"; searching in page over loaded, disclosed) and FEAT-20261225-09 `DONE` in
  `dedc2f1` without video script (3-step guided look, no accuracy claims). Muse: both done as accepted
  slices; FEAT-09 copy has two unchecked claims; new BUG-61/63.

- 2026-12-25 04:00 IST (Claude, open PR #14 head `6de76b9`): FEAT-20261225-01 `DONE` claimed in `9077d7f`
  (second geodoppler engine + choice) and `a91f89f` (comparison: other engine or coordinates/JSON/GeoJSON,
  agree/disagree; DOPPLERGEIST not bundled), numbers in `docs/research/geodoppler_engine_2026-12-25.md`;
  plus own flight logs (`locate --flight-log`, GPX/KML/CSV/readsb, "Your own flight log" in site).
  Muse patch check: engine/CLI/backend hooks in patch, but no dp-serve web UI, compare import/verdict,
  research note or claimed web checks in patch — either already in base (unverified here) or claim
  overstates PR. PR body numbers (29 clips: new engine 20 answered/15 within 1 km vs standard 25/19;
  wrong-start 1/29 vs 2/29; agreement 20/23) are Claude-reported, not independently verified.
  New bugs BUG-20261225-64..73 filed in BUGS.md.

- 2026-12-25 04:48 IST (Muse hourly watch, main `82b1c50`, PR #14 `6de76b9`): order check. FEAT-07
  Phase 0 done/measured, no Phase 1+ code seen — owner stop respected, Phase 1+ still needs PARTH
  go-ahead. Ranked features progressing in parallel threads: 01 claimed done (PR #14, unverified above),
  03/09/10 done as slices, 04 taken, 06 done; FEAT-02/08 still unjudged. New implemented idea recorded
  as FEAT-20261225-11 below; no other new feature ideas this hour.

### FEAT-20261225-11 — Search your own flight logs (implemented in PR #14, recorded by Muse)
- Status: DONE claimed in open PR #14 (Claude); Muse: core parsers in patch, site UI not in patch
- Necessity: OPTIONAL
- Problem/user: users with their own GPX/KML/CSV/readsb log (e.g. their own flight) can search it alongside
  public flights instead of relying on public coverage.
- Acceptance: log checked on choose; formats parse with unit/datum/antimeridian correctness (see
  BUG-20261225-66/67/68); contribution/no-contribution disclosed in report (BUG-73).
- 2026-12-25 04:35 IST (Claude, merged PR #16): FEAT-20261225-07 Phase 0 measured again
  after BUG-50..54 fixes, 16,000 passes (seed 11), tables replaced in the research note;
  3-mic ordinary 100% placed 8/22 m, 2-mic 73% always with mirror, one-mic-on-another-
  aircraft 3-mic without arrival times 1% wrong, tracker 37/40 within 19 m. Muse did
  not rerun cargo/Monte Carlo; numbers are Claude-reported, checked for consistency
  only. No Phase 1+ code in PR #16-#19 — owner stop condition still respected.
- 2026-12-25 04:55 IST (Claude, merged PR #16): FEAT-20261225-08 `ACCEPTED` as smaller
  slice and `DONE` ("Before you share this recording" on a result; can't-tell not called
  safe, no coordinates repeated). Muse patch check: done as slice; separate audit mode
  left out as disclosed. New residual in BUG-20261225-82 area is relief, not this.
- 2026-12-25 05:20 IST (Claude, merged PR #17): FEAT-20261225-02 `DONE` as smaller
  slice in `d700df8` ("Is a plane coming?", propeller/helicopter within 2.5 km in
  5 min, record lead-in, adsb.lol told place to ~10 km only while on, 30-min stop).
  Claude-reported forecast hit rates from logged traffic (83%/76%/50% by horizon);
  **not tried live** (disclosed). Muse patch check: slice present end to end
  (endpoint, JSON-only POST, UI, web check); new BUG-20261225-77/78.
- 2026-12-25 05:41 IST (Muse hourly watch, main `4977600`): order check. FEAT-07
  Phase 0 done, re-measured and recorded; no Phase 1+ expansion — Phase 1+ still needs
  PARTH's go-ahead after the synthetic results. Ranked features: 01 done, 02 done as
  slice, 03/09/10 done as slices, 04 taken, 05 deferred, 06 done, 08 done as slice;
  FEAT-20261225-11 (own flight logs) now merged on main with BUG-64..73 fixes in
  PR #18/#19. Header statuses for 02/04/06/07 in the repo file still read
  PROPOSED/ACCEPTED and lag the evaluation log — tidy when merging ledgers. No new
  feature ideas this hour.
- 2026-12-25 06:35 IST (Claude, merged PR #24): addition to FEAT-20261225-02,
  `DONE` claimed — when adsb.lol doesn't answer, "Is a plane coming?" offers
  adsb.fi, asked only on the person's press (personal, non-commercial terms),
  named/linked beside the planes; airplanes.live left out (terms unread).
  Muse patch check: fallback wiring present end to end (source parse, URL,
  credit link, patience after first success); **neither source tried live**
  (disclosed). Residuals BUG-20261225-84/85. The same PR records both engines
  on 11 previously unused clips (this engine 7/11 answered, 5 within 1 km,
  1 wrong aircraft at medium confidence; standard 6/11, 5 within 1 km,
  1 wrong-time answer) — Claude-reported, not independently verified.
- 2026-12-25 06:38 IST (Muse hourly watch, main `feaa48c`, open PR #25
  `971af26`): order check. No FEAT-07 code this hour; Phase 0 done/measured,
  Phase 1+ still needs PARTH's go-ahead — owner stop respected. Ranked
  features: 01 done, 02 done as slice + adsb.fi fallback, 03/09/10 done as
  slices, 04 taken, 05 deferred, 06 done, 08 done as slice, 11 merged.
  No new feature ideas this hour.
- 2026-12-25 07:33 IST (Muse hourly watch, main `1019305`): order check.
  No FEAT-07 code this hour; Phase 0 done/measured, Phase 1+ still needs
  PARTH's go-ahead — owner stop respected. FEAT-02 gained the live
  `aircraft` list spelling (PR #28, not tried live, disclosed). Ranked
  features unchanged: 01 done, 02 done as slice + adsb.fi fallback, 03/09/
  10 done as slices, 04 taken, 05 deferred, 06 done, 08 done as slice,
  11 merged. No new feature ideas this hour.
- 2026-12-25 08:37 IST (Muse hourly watch, main `49e99b2`, open PR #31
  `d0438cc`): FEAT-20261225-04 `DONE` (Claude): engine/CLI in PR #29
  (`locate --claim`, consistent/doesn't fit/can't tell, only a trusted
  `found` answer speaks; 20/40 true claims consistent, 0/78 false
  consistent, Claude-reported, pre-smoothing), page in PR #30. Muse
  patch check: wired end to end (form, job store, backend, result,
  library, missing-field naming); residuals BUG-20261225-91/92. Path
  smoothing (not a ledger feature) landed in PR #29 with research note
  (25→29 of 40 right, Claude-reported). Order check: no FEAT-07 code
  this hour; Phase 0 done/measured, Phase 1+ still needs PARTH's
  go-ahead — owner stop respected. Ranked features: 01 done, 02 done as
  slice + adsb.fi fallback, 03/09/10 done as slices, 04 done, 05
  deferred, 06 done, 08 done as slice, 11 merged. No new feature ideas
  this hour.
- 2026-12-25 09:26 IST (Muse manual check, main `2d8a0ce`, no open PRs):
  FEAT-20261225-04 claim check hardened (anywhere/any-size/box claims, PR #32;
  page circle + bbox wording PR #33) — residuals BUG-95/96. No FEAT-07 code in
  PR #31..#33; Phase 0 done/measured, Phase 1+ still needs PARTH's go-ahead —
  owner stop respected. Ranked features unchanged: 01 done, 02 done as slice +
  adsb.fi fallback, 03/09/10 done as slices, 04 done, 05 deferred, 06 done,
  08 done as slice, 11 merged. No genuinely new feature ideas this check.
- 2026-12-25 10:33 IST (Muse hourly watch, main `8830385`, open PR #37
  docs-only commit-id map after history rewrite): FEAT-20261225-04
  correction merged from Claude (PR #35): re-measured on all 40 clips
  with smoothed paths — 23/40 true claims consistent, 1/80 false claims
  consistent (chance match), Claude-reported, not independently
  verified. No FEAT-07 code this hour; Phase 0 done/measured, Phase 1+
  still needs PARTH's go-ahead — owner stop respected. Ranked features
  unchanged: 01 done, 02 done as slice, 03/09/10 done as slices, 04 done,
  05 deferred, 06 done, 08 done as slice, 11 merged. No genuinely new
  feature ideas this hour.

## Hourly watch update 2026-12-25 13:45 IST (Muse, main `4af8872`, no open PRs)

- FEAT-20261225-11 ID COLLISION: repo PR #41 ledgered the owner-asked
  many-days search as FEAT-20261225-11 (ACCEPTED and built, 12:35 IST entry
  above), while the mirror notes below used FEAT-20261225-11 for own flight
  logs (PR #14). Going forward: FEAT-11 = many-days search (repo usage
  wins); own flight logs are FEAT-20261225-12 in reviewer notes. Earlier
  mirror mentions of FEAT-11 mean own flight logs.
- FEAT-11 (many-days) patch check: built end to end (days/many/possible,
  CLI `--days/--estimate/--backend`, web scope estimate + possible tabs);
  one chance check over all days and any-time never reports a location,
  verified in patch for the normal path; GPU/week/month untested
  (disclosed). Residuals BUG-20261225-100..111 in BUGS.md. Acceptance
  partly met: measured on one clip / up to 3 days, Claude-reported.
- Order/gate check: no FEAT-07 array or Phase 1+ code in PR #38-#45;
  Phase 0 done, Phase 1+ still needs PARTH's go-ahead — owner stop
  respected. Ranked features unchanged: 01 done, 02 done as slice +
  adsb.fi fallback (not tried live), 03/09/10 done as slices, 04 done
  (acceptance "never consistent" not met, 1/80), 05 deferred, 06 done,
  08 done as slice, 12 (own flight logs) merged. Welcome/tabs/samples/
  guide (PR #42) and day-first dates (PR #44) are owner-asked site work,
  not ledger features. No new feature ideas this check.

## Hourly watch update 2026-12-25 14:33 IST (Muse, main `b0c817c`, open PR #48 `361e2d9`)

- FEAT-20261225-13 (recorded by Muse): Mac app download, owner-asked,
  built in open PR #48 — universal Apple silicon/Intel zip, AppleScript
  launcher asking about downloads, data in
  `~/Library/Application Support/Dopplerprint`, mac-app workflow smoke on
  both architectures before publishing, CI test suite on macOS.
  Necessity: OPTIONAL (Windows zip and build-it-yourself already exist).
  Acceptance not yet met in Muse's check: PR unmerged, CI/smoke/Gatekeeper
  results not verified by Muse, residuals BUG-20261225-122..128/-130
  (publish-from-PR, stale download, port-8737 takeover, macOS 11 claim).
- Order/gate check: no FEAT-07 array or Phase 1+ code in PR #46-#48;
  Phase 0 done/measured, Phase 1+ still needs PARTH's go-ahead — owner
  stop respected. FEAT-02 still not tried live, FEAT-04 acceptance still
  not met (1/80 false claims consistent), FEAT-05 still deferred.
  PR #46/#47 are README/research-note only. No other new feature ideas
  this check.

## Hourly watch update 2026-12-25 15:33 IST (Muse, main `e710a16`, open PR #48 `cb85f8d`)

- FEAT-11 (many-days): BUG-100..111 marked RESOLVED in merged PR #52;
  Muse patch check mostly/verified, residuals BUG-131..137. GPU/week/
  month still untested (disclosed).
- FEAT-13 (Mac app): PR #48 still open at `cb85f8d`; publish-from-main,
  push-to-main rebuilds, any-port leftover-server replacement, macOS 13+
  and relative-out fixes in patch (BUG-122/123/125/126/127/128/130
  mostly/fixed, 124 TEMPORARY step remains). Acceptance still unverified
  by Muse (CI/smoke/Gatekeeper not checked, PR unmerged).
- Order/gate check: no FEAT-07 array or Phase 1+ code in PR #48-#52;
  Phase 0 done, Phase 1+ still needs PARTH's go-ahead — owner stop
  respected. FEAT-02 still not tried live, FEAT-04 acceptance still not
  met (1/80), FEAT-05 still deferred. No new feature ideas this check.

## Hourly watch update 2026-12-25 16:33 IST (Muse, main `e710a16`, open PR #48 `7ecbded`)

- FEAT-13 (Mac app): PR #48 still open, head `7ecbded`. Correction to
  the 14:33 note: macOS is no longer in the CI test-suite matrix
  (`701e0f0`, runners often full); only the Mac app smoke workflow runs
  on macOS (macos-latest + macos-15-intel). Compile now split per-arch
  in parallel, pack step lipo/chmod; launcher quits from idle.
  Acceptance still unverified by Muse (CI/smoke/Gatekeeper not
  checked, PR unmerged); residuals BUG-124/-140/-141 plus
  122/123/125-128/130 open until merge.
- Order/gate check: no FEAT-07 array or Phase 1+ code in PR #48,
  Phase 0 done, Phase 1+ still needs PARTH's go-ahead — owner stop
  respected. FEAT-02 still not tried live, FEAT-04 acceptance still
  not met, FEAT-05 still deferred. No new feature ideas this check.

## Hourly watch update 2026-12-25 17:33 IST (Muse, main `e710a16`, open PR #48 `4045cf6`)

- FEAT-13 (Mac app): PR #48 still open, head `4045cf6`. Compiled
  programs now cached between runs, app checks allow a slow first
  browser start and name what was still loading, README first-open
  steps now follow Apple's own wording, and the server answers
  simultaneous browser connections (BUG-20261225-W3, vendored
  tiny_http). BUG-140/141 fixes observed in patch/PR body; residuals
  BUG-124/-142/-143 plus 122/123/125-128/130 open until merge.
  Acceptance still unverified by Muse (CI/smoke/Gatekeeper not
  checked, PR unmerged).
- Order/gate check: no FEAT-07 array or Phase 1+ code in PR #48,
  Phase 0 done, Phase 1+ still needs PARTH's go-ahead — owner stop
  respected. FEAT-02 still not tried live, FEAT-04 acceptance still
  not met, FEAT-05 still deferred. No new feature ideas this check.

## Hourly watch update 2026-12-25 18:33 IST (Muse, main `e710a16`, open PR #48 `46614e6`)

- FEAT-13 (Mac app): PR #48 still open, head `46614e6`. Smoke check
  hardened (pgrep for the download setting, foreign server on 8737
  is now a second dopplerprint that must survive quit) and the
  compiled-program cache is saved explicitly. GitHub check runs at
  this head: compile and try on both architectures, Linux/Windows
  tests, clippy, python all success; publish skipped on the PR
  (GitHub-reported, not run by Muse). Acceptance still pending
  merge; residuals BUG-124/-142/-143 plus 122/123/125-128/130 open
  until merge.
- Order/gate check: no FEAT-07 array or Phase 1+ code in PR #48,
  Phase 0 done, Phase 1+ still needs PARTH's go-ahead — owner stop
  respected. FEAT-02 still not tried live, FEAT-04 acceptance still
  not met, FEAT-05 still deferred. No new feature ideas this check.

## Hourly watch update 2026-12-25 19:33 IST (Muse, main `e710a16`, open PR #48 `9d4add8`)

- FEAT-13 (Mac app): PR #48 still open, head `9d4add8`. TEMPORARY
  quarantine screenshot step removed (BUG-124), smoke.sh usage guard
  (BUG-142), vendored tiny_http HTTPS features removed (BUG-143),
  Claude's RESOLVED marks for 122-128/130/140-143/W3 now in the PR's
  BUGS.md, plus Claude-found W4 test-order fix. Residuals
  BUG-144/-145 filed this check. Acceptance still pending merge and
  CI at this head (GitHub status pending; not run by Muse).
- Order/gate check: no FEAT-07 array or Phase 1+ code in PR #48,
  Phase 0 done, Phase 1+ still needs PARTH's go-ahead — owner stop
  respected. FEAT-02 still not tried live, FEAT-04 acceptance still
  not met, FEAT-05 still deferred. No new feature ideas this check.

## Hourly watch update 2026-12-25 20:33 IST (Muse, main `e710a16`, open PR #48 `a8e2786`)

- FEAT-13 (Mac app): PR #48 still open, head `a8e2786`. BUG-144/145
  fixes landed in the PR (test polls for `running`; tiny_http error
  says this copy has no HTTPS), residual BUG-146 filed. GitHub check
  runs at this head all success (compile + try both architectures,
  Linux/Windows tests, clippy, python), publish skipped on the PR
  (GitHub-reported, not run by Muse). Acceptance still pending
  merge.
- Order/gate check: no FEAT-07 array or Phase 1+ code in PR #48,
  Phase 0 done, Phase 1+ still needs PARTH's go-ahead — owner stop
  respected. FEAT-02 still not tried live, FEAT-04 acceptance still
  not met, FEAT-05 still deferred. No new feature ideas this check.

## Hourly watch update 2026-12-25 23:33 IST (Muse, main `994c38b`, no open PRs)

- FEAT-13 (Mac app): PR #48 merged 2026-12-25 23:21 IST
  (`994c38b`, head `a8e2786` as reviewed at 20:33). Repo
  NEW-FEATURES.md unchanged (FEAT-01..10; FEAT-12/-13 remain
  mirror-only). Whether the publish workflow produced the
  download on merge was not verified this check.
- Order/gate check: no FEAT-07 array or Phase 1+ code in the
  merge, Phase 0 done, Phase 1+ still needs PARTH's go-ahead —
  owner stop respected. FEAT-02 still not tried live, FEAT-04
  acceptance still not met, FEAT-05 still deferred. No new
  feature ideas this check.

## Hourly watch update 2026-12-26 00:21 IST (Muse, main `994c38b`, open PR #53 `95c69cb`)

- FEAT-20261225-14/-15 (recorded by Claude in PR #53's
  NEW-FEATURES.md note, owner-asked per that note): start time
  filled from audio metadata (incl. AudioMoth comment = known start,
  broadcast-WAV `bext` = no-zone) and a pre-search "will this work?"
  check via `POST /api/look`. Both `ACCEPTED`/`DONE` claimed in
  `9d7448b`/`95c69cb`, unmerged. Muse patch check: wiring matches
  the claims (typed time never replaced, middle + widened tolerance
  for start-or-end stamps, look keeps nothing — http test in patch,
  verdict reuses `usable()` with no new threshold). Measurements
  Claude-reported only (14/14 plane clips usable, one probably
  wrongly; 14/15 everyday sounds not; cars/trains untested,
  disclosed). Residuals filed as BUG-20261226-01..04 in BUGS.md.
  Acceptance pending merge + CI (not verified by Muse).
- Order/gate check: no FEAT-07 array or Phase 1+ code in PR #53,
  Phase 0 done, Phase 1+ still needs PARTH's go-ahead — owner stop
  respected. FEAT-02 still not tried live, FEAT-04 acceptance still
  not met, FEAT-05 still deferred. No new feature ideas this check.

## Hourly watch update 2026-12-26 01:44 IST (Muse, main `47baaa9`, no open PRs)

- FEAT-20261225-14/-15 merged in PR #53 (`4d8fff8`, head
  `0fdfa4f`) with BUG-20261226-01..04 fixes; Claude's
  ACCEPTED/DONE note is in repo NEW-FEATURES.md (verified at
  head). Measurements remain Claude-reported (14/14 plane
  clips usable, one probably wrongly; 14/15 everyday sounds
  not; cars/trains untested, disclosed). Residual filed as
  BUG-20261226-07 in BUGS.md.
- PR #54 (`47baaa9`) renamed the site/apps to DopplerPin
  (owner-chosen per commit); files, downloads, repo and the
  `dopplerprint` command keep the old name, AGENTS.md records
  the rule. Recorded here so later checks use DopplerPin for
  user-facing text; no new feature ID assigned (rename, not a
  ledger feature).
- Order/gate check: no FEAT-07 array or Phase 1+ code in
  PR #53/#54/#55, Phase 0 done, Phase 1+ still needs PARTH's
  go-ahead — owner stop respected. FEAT-02 still not tried
  live, FEAT-04 acceptance still not met, FEAT-05 still
  deferred. No new feature ideas this check.

## Hourly watch update 2026-12-26 02:44 IST (Muse, main `f418d29`, open PR #57 `02ef4d6`, PR #58 `1b7a97b`)

- FEAT-20261226-R1 (more audio formats: ALAC/AIFF/CAF/MP2,
  RF64/BW64): ACCEPTED/DONE claimed in PR #56, merged
  `f418d29`. Muse patch check: mostly — features wired,
  fixtures for ALAC/Opus-MP4/fragmented M4A/AAC/WebM only,
  AIFF/CAF/MP2 no fixture, W64/WMA/AC-3/>2-channel Opus still
  refused plainly. Measurements Claude-reported.
- FEAT-20261226-S1 (search several recordings from one spot
  as one, `locate --also`): ACCEPTED/DONE claimed in open
  PR #58, owner-chosen per ledger note (not verifiable from
  diff). Muse: core design sound (per-recording ADS-B/clock,
  chance/decoy gates, caps), measurements Claude-reported
  (10/10 pairs median 0.22 km, 6/6 triples ≤120 m, 0/16
  all-wrong; one site, clips overlap tuning set, disclosed).
  Residuals BUG-20261226-15/17/18/20/21/22. Acceptance pending
  merge, esp. BUG-15 duplicate double-count.
- FEAT-20261226-S2 (record with phone over LAN https QR):
  ACCEPTED/DONE claimed in open PR #58, owner-chosen per
  ledger note. Muse: auth basics sound (off by default,
  loopback-only toggle, 128-bit secret, Host pinned, new
  secret on re-on), but self-signed cert click-through is
  MITM-able on LAN (BUG-20261226-16) and PR itself asks owner
  to look before merging; not tried on a real phone
  (disclosed). Residuals BUG-19/21.
- Order/gate check: S1 is NOT FEAT-07 Phase 1+ (own ADS-B per
  recording, unsynced, no array/no-ADS-B plane/altitude code);
  FEAT-07 Phase 0 done, Phase 1+ still needs PARTH's go-ahead
  — gate respected in PR #56/#57/#58. FEAT-02 still not tried
  live, FEAT-04 acceptance still not met, FEAT-05 still
  deferred. No new feature ideas this check.

## Hourly watch update 2026-12-26 03:33 IST (Muse, main `f418d29`, open PR #57 `13e2c61`, PR #58 `1b7a97b`, PR #59 `06e2248`, PR #60 `4ac3e59`, PR #61 `98438bd`)

- FEAT-20261226-01 (clock-error check, ±2 min looser search):
  ACCEPTED/DONE claimed in open PR #59, owner-requested per
  ledger note. Muse: design sound, limits disclosed (most
  clock errors unrecoverable, outdoor sites used for tuning),
  measurements Claude-reported. Residuals
  BUG-20261226-24..27, esp. 24 (15–20 s band uncorrected and
  misdescribed). Acceptance pending merge.
- FEAT-20261226-S1 ID COLLISION: PR #60 (one-page report)
  reuses S1, already PR #58 together-search in this ledger —
  BUG-20261226-36, renumber one before merge. Report itself:
  no scripts/fetches, CSP, escaping and rejected-spot/truth
  exclusion verified in patch; residuals BUG-20261226-28..30,
  esp. 28 can't-tell facts leak. Acceptance pending merge.
- FEAT-20261226-M1 (several recordings page, sequential
  queue + table/CSV): ACCEPTED/DONE claimed in open PR #61,
  OPTIONAL, owner asked for new features, idea Claude's.
  Muse: sequential checks/uploads, cancel and CSV basics
  sound in patch, wrong-answer rate for long lists not
  measured (disclosed). Residuals BUG-20261226-31..35.
  Acceptance pending merge. Distinct from PR #58 together
  search — each recording searched alone.
- Order/gate check: no FEAT-07 Phase 1+ code in PR #57/#59/
  #60/#61 (clock check and several-page are single-recording;
  no array/no-ADS-B plane/altitude code); FEAT-07 Phase 0
  done, Phase 1+ still needs PARTH's go-ahead — gate
  respected. FEAT-02 still not tried live, FEAT-04 acceptance
  still not met, FEAT-05 still deferred. No new feature ideas
  this check.

## Hourly watch update 2026-12-26 04:33 IST (Muse, main `f418d29`, open PR #57 `9e91e09`, PR #58 `1b7a97b`, PR #59 `06e2248`, PR #60 `4ac3e59`, PR #61 `98438bd`, PR #62 `2f34a3f`)

- FEAT-20261226-N1 (second listen with background levelled
  across pitch when nothing usable heard, min_snr raised to
  12): ACCEPTED/DONE claimed in open PR #62 (`3777cd0`),
  proposed by Claude after owner asked for new features.
  Muse patch check: gate is as claimed (usable first listen
  returned unchanged; second only replaces it if it finds a
  usable pass; already-levelled cfg not re-levelled), curves
  page note wired. Measurements Claude-reported, arithmetic
  recomputed OK (171 vs 157 right tones/240, wrong 41 vs 39,
  noise-alone 14 vs 10; locations 10 within 1 km / 5 over /
  9 can't-tell of 24, cost disclosed in PR + research note;
  noisereduce tried and rejected with numbers). Limits
  disclosed (added noise, one place, tuning overlap).
  Residuals BUG-20261226-37..42. Acceptance pending merge.
- Order/gate check: no FEAT-07 Phase 1+ code in PR #57/#62
  (single-recording audio front-end; no array/no-ADS-B
  plane/altitude code); FEAT-07 Phase 0 done, Phase 1+ still
  needs PARTH's go-ahead — gate respected. FEAT-02 still not
  tried live, FEAT-04 acceptance still not met, FEAT-05 still
  deferred. No new feature ideas this check.

## Hourly watch update 2026-12-26 05:33 IST (Muse, main `f418d29`, open PR #57 `9e91e09`, PR #58 `0fce9c5`, PR #59 `06e2248`, PR #60 `4ac3e59`, PR #61 `98438bd`, PR #62 `2f34a3f`)

- FEAT-20261226-S1 (together search, PR #58): one commit
  `0fce9c5` adds the rest-on-first rule (a single other
  recording cannot overrule the first; two agreeing others
  still can) and re-measures, incl. the minute setup and a
  solo wrong-time control arm; limits and the rule change
  after a first look are disclosed in the research note,
  PR body and ledger entry, arithmetic recomputed OK.
  Residual BUG-20261226-43 (reporting). Acceptance pending
  merge.
- Order/gate check: no FEAT-07 Phase 1+ code in PR #58
  delta (own ADS-B per recording, unsynced; no
  array/no-ADS-B plane/altitude code); FEAT-07 Phase 0
  done, Phase 1+ still needs PARTH's go-ahead — gate
  respected. FEAT-02 still not tried live, FEAT-04
  acceptance still not met, FEAT-05 still deferred. No new
  feature ideas this check.

## Hourly watch update 2026-12-26 10:33 IST (Muse, main `f7cf00c`, open PR #58 `ee19cf3`, PR #60 `4ac3e59`, PR #61 `98438bd`, PR #62 `2f34a3f`)

- FEAT-20261226-01 (clock check, PR #59) merged into main
  at 10:17 IST at already-reviewed head `06e2248`; repo
  NEW-FEATURES.md records it ACCEPTED/DONE with limits
  disclosed (most clock errors can't be recovered).
  Measurements Claude-reported, not repeated.
- PR #58 gained only merge-main `ee19cf3` (FEAT-S1/S2
  unchanged, acceptance pending merge); PR #60/#61/#62
  unchanged.
- Order/gate check: no FEAT-07 Phase 1+ code in the merges
  (clock check is single-recording, own ADS-B); FEAT-07
  Phase 0 done, Phase 1+ still needs PARTH's go-ahead —
  gate respected. FEAT-02 still not tried live, FEAT-04
  acceptance still not met, FEAT-05 still deferred. No new
  feature ideas this check.

## Hourly watch update 2026-12-26 11:33 IST (Muse, main `67bce2a`, no open PRs)

- FEAT-20261226-S1/S2 (PR #58), FEAT-20261226-S3 report
  (PR #60, renumbered from S1 — BUG-20261226-36 fixed),
  FEAT-20261226-M1 (PR #61) and FEAT-20261226-N1 (PR #62)
  all merged into main 10:41-11:25 IST. N1 gained the
  owner-asked noise warning (`abc924d`): result, first
  check, several table, saved report and CLI text warn
  when the clearest pass is faint (z < 30) or needed the
  second listen; together recordings get the second
  listen (`5847e43`) but no per-recording warning
  (BUG-20261226-46). Report now covers together
  recordings and the clock check (`6b637f7`). Warning
  rates (6/39 plain, 92/94 with +12 dB noise)
  Claude-reported, not repeated. Residuals
  BUG-20261226-44..46; earlier residuals still open.
- Order/gate check: no FEAT-07 Phase 1+ code in the
  merges (together search is own-ADS-B per recording,
  unsynced; noise warning is single-recording audio);
  FEAT-07 Phase 0 done, Phase 1+ still needs PARTH's
  go-ahead — gate respected. FEAT-02 still not tried
  live, FEAT-04 acceptance still not met, FEAT-05 still
  deferred. No new feature ideas this check.

## Hourly watch update 2026-12-26 12:33 IST (Muse, main `3b2d8f6`, no open PRs)

- PR #63 (README main-features section + pictures,
  readme_shots home/several/report) merged; no feature
  code, no new feature ideas, no status changes. README
  now surfaces FEAT-20261225-14/-15 (metadata start,
  usable-plane check), FEAT-20261226-S1/S2/S3/M1/N1 and
  FEAT-20261226-01 with disclosed limits (phone not tried
  live, unknown-date month untested, noise accuracy
  figures matching the research note).
- Order/gate check: no FEAT-07 Phase 1+ code (docs and
  screenshot tooling only); FEAT-07 Phase 0 done, Phase 1+
  still needs PARTH's go-ahead — gate respected. FEAT-02
  still not tried live, FEAT-04 acceptance still not met,
  FEAT-05 still deferred.

## Hourly watch update 2026-12-26 17:33 IST (Muse, main `1558229`, no open PRs)

- FEAT-20261226-02 (faster search + first match shown
  while checked) and FEAT-20261226-03 (light/heavy work
  choice, processor/NVIDIA card, Settings) ACCEPTED/DONE
  in repo NEW-FEATURES.md, merged PR #65 `1558229`;
  FEAT-20261226-S2 gained a first-real-phone note
  (Windows firewall declined, then a phone recording
  arrived; PR #64 `95db2b9` adds firewall help, connection
  choice skipping VPN/virtual addresses, and how-far-the-
  phone-got steps). Owner condition for 02/03 was that
  nothing gets less accurate; measurements Claude-reported
  (200/200 same place/status on the 40 tuning clips,
  limits disclosed), residuals BUG-20261226-47..49,
  -52..54. Phone residuals BUG-20261226-50/-51;
  BUG-20261226-16 still open.
- Order/gate check: no FEAT-07 Phase 1+ code (rough look
  is single-recording own-ADS-B; together, whole-country
  and geodoppler keep rough=None; no array/no-ADS-B
  plane/altitude code); FEAT-07 Phase 0 done, Phase 1+
  still needs PARTH's go-ahead — gate respected.
  FEAT-20261225-02 still not tried live, FEAT-20261225-04
  acceptance still not met, FEAT-20261225-05 still
  deferred. No new feature ideas this check.

## Owner-picked additions 2026-12-26 18:24 IST (PARTH picked ideas 7 and 9 from Muse's list)

### FEAT-20261226-04 — Shareable result card (image)
- Status: PROPOSED, OPTIONAL. Claude: evaluate ACCEPTED/REJECTED/DEFERRED with reasons in repo NEW-FEATURES.md; bugs before features; FEAT-20261225-07 Phase 1+ gate unchanged.
- Problem: results live in the app (one-page report FEAT-20261226-S3 exists); sharing a find means screenshots that crop out uncertainty/verdict.
- Smallest useful version: one generated PNG per result — map with region (not just pin), Doppler curve, verdict wording exactly as engine status (only `found` may look like an answer), date/time, uncertainty. No exact home location beyond what result already shows; warn before sharing precise spot.
- Effort/risk: small-medium; risk is privacy (card makes location easy to forward) and claim drift in card text.
- Acceptance: card for found/can't-tell/claim-check examples matches page wording/status; can't-tell card shows no answer pin; generated locally, no upload.

### FEAT-20261226-05 — Video input (extract audio + timestamps)
- Status: PROPOSED, OPTIONAL. Claude: evaluate ACCEPTED/REJECTED/DEFERRED with reasons in repo NEW-FEATURES.md; bugs before features; FEAT-20261225-07 Phase 1+ gate unchanged.
- Problem: many flyover recordings are phone videos; users must extract audio themselves and lose container time metadata.
- Smallest useful version: accept common video containers, extract audio track locally, read creation-time metadata like FEAT-20261225-14, then normal locate flow. No visual tracking in v1.
- Effort/risk: medium (container/codec matrix, large files, extraction tooling/licence); risk fabricating start time from unreliable metadata — must follow FEAT-14 honesty rules.
- Acceptance: sample videos (iPhone/Android) locate same as extracted audio; missing/ambiguous metadata yields Unknown start, never invented; large-file caps and cancellation behave like audio uploads.

## Hourly watch update 2026-12-26 19:33 IST (Muse, main `dd2d8a5`, open PR #68 `dd42e76`, PR #69 `e756458`)

- FEAT-20261226-04 (result picture) and -05 (phone
  videos) ACCEPTED/DONE in repo NEW-FEATURES.md, merged
  PR #66 `6adc718`. Muse: card mostly holds for
  structured fields (only found gets place/map/time);
  video extraction normal case works but picture/GPS
  claims fail on fallback/moov retention
  (BUG-20261226-55/-56, P1/P2) and date gate
  BUG-57. Real phone video not tried (disclosed).
- FEAT-20261225-07 Phase 1+ SHIPPED: Find a plane tab,
  POST /api/plane, 2-3 recordings no ADS-B, merged
  PR #67 `dd2d8a5`, labelled not thoroughly tested /
  simulated only, no capture app/network. Repo ledger
  records owner go-ahead 26 Dec (Claude-reported in
  the PR; AGENTS.md gate rewritten same PR). Muse's
  record still has Phase 1+ gated — confirm go-ahead
  with PARTH in consolidated report before treating
  gate as lifted. Tables: 100-pass rows curve-level
  sim; whole-chain audio 10/10, 7/10, 8/8;
  measurements Claude-reported. Residuals
  BUG-20261226-63..73.
- PR #68 fixes claimed for BUG-20261226-15..22/
  -24..30/-36..54 (no ledger marks in diff; patch
  verdicts in BUGS.md update; 37/40 not addressed),
  PR #69 line ends + BUG-20261226-C1 self-RESOLVED.
  Both based on `6adc718`, pre-plane-page.
- Order/gate: FEAT-20261225-02 still not tried live,
  -04 acceptance still not met, -05 still deferred.
  No new feature ideas this check.

## Hourly watch update 2026-12-26 20:33 IST (Muse, main `a13072e`, open PR #68 `c3f094a`)

- PR #69 merged (already reviewed); PR #68 merged main twice cleanly and added an unsnapped-curve warning. Repo NEW-FEATURES.md unchanged, no new feature claims or ideas.
- FEAT-20261225-07 Phase 1+ gate question unchanged — confirm owner go-ahead with PARTH in consolidated report. FEAT-20261225-02 not live, -04 acceptance not met, -05 deferred.

## Hourly watch update 2026-12-26 20:47 IST (Muse, manual check, main `58390c5`, no open PRs)

- PR #68 merged; no new feature claims or ideas. FEAT-20261225-07 Phase 1+ gate question unchanged — confirm owner go-ahead with PARTH. FEAT-20261225-02 not live, -04 acceptance not met, -05 deferred.

## Hourly watch update 2026-12-26 21:33 IST (Muse, main `6825e86`, open PR #71 `0a0da92`)

- FEAT-20261225-07 Phase 1+ gate LIFTED: PARTH confirmed 2026-12-26 20:47 IST he gave the go-ahead; PR #67 simulated-only Find a plane authorised. README (PR #70) now describes it as experimental, simulated-only, mirror-image caveat — no accuracy overclaim found; still flag real-time network/defence/publishing-others'-locations expansion if it appears. BUG-20261226-63..73 residuals still OPEN.
- PR #71 rename downloads to DopplerPin (no feature claim change). FEAT-20261225-02 not live, -04 acceptance not met, -05 deferred. No new feature ideas this check.

## Hourly watch update 2026-12-27 02:33 IST (Muse, main `aff6166`, no open PRs)

- PR #73 merged: phone-video sound extraction now refuses/asks instead of silently sending the whole video (BUG-20261226-55/-56/-59/-80 claimed RESOLVED, Muse mostly verified with residuals -83..-86), edited-iPhone start-time gate (-57), Windows far-data ask (-81). No new feature claims or ideas; FEAT-20261225-07 unchanged (simulated Find a plane only, no real-time network/defence/publishing expansion in this diff), -02 not live, -04 acceptance not met, -05 deferred.
- PR #72 closed unmerged (macos-15 runner); renamed Mac app publish state needs verification. No GitHub push (hold still on).

## Hourly watch update 2026-12-27 09:33 IST (Muse, main `aff6166`, open PR #74 `0ca7236`)

- PR #74: Find a plane now solves the other five orders of three microphone places and refuses/warns on a likely swap (BUG-20261227-02), digital silence excluded from running levels (-03), WAV NUL-date read (-04), changed-speed limit written into README (-01 DISPUTED/limit), phone-video notes stripped for sound-only files too (BUG-20261226-83..86 claimed RESOLVED, residuals BUG-20261227-05..09 in BUGS.md). This is hardening of the simulated-only FEAT-20261225-07 (gate lifted 2026-12-26), no real-time network/defence/publishing-others'-locations expansion and no accuracy overclaim found in PR body/research note (equal-fit swaps, ~4-in-10 correct-setup notes and one seed-1 false refusal disclosed). FEAT-20261225-02 not live, -04 acceptance not met, -05 deferred. No new feature ideas this check. No GitHub push (hold still on).

## Full-codebase deep check improvements 2026-12-28 01:36 IST (main b7580e9)

None NECESSARY; all OPTIONAL/PROPOSED, bugs first. Claude evaluate ACCEPTED/REJECTED/DEFERRED with reasons.

- FEAT-20261228-01: best-first/branch-and-bound hypothesis enumeration, provably cheapest under cap (BUG-20261228-09).
  - DONE (2026-12-28 03:29 IST, Claude): built as the fix of BUG-20261228-09 (7898439), for full matches. Partial ones keep the limited walk, as they only stand in when no full match is found.
- FEAT-20261228-02: DEM coverage/valid-fraction gate over search disc + missing-tile provenance in raster header, invalidate stale nodata (BUG-10/-11).
  - DONE (2026-12-28 03:29 IST, Claude): built as the fixes of BUG-20261228-10 and -11 (b682718, 1f6ead4). A stored height map names the tiles it was made from, so a missing one is noticed.
- FEAT-20261228-03: ingest expected-date/majority validation, refuse replace day on implausible parse/other-day fraction; whole_trace-validate fetched traces before coverage spans (BUG-12/-13).
  - DONE (2026-12-28 03:29 IST, Claude): built as the fixes of BUG-20261228-12 and -13 (7fcea4b).
- FEAT-20261228-04: time-shift flight-log tracks for decoys, or mark log-match chance check not comparable (BUG-14).
  - REJECTED (2026-12-28 03:29 IST, Claude): moving the log along with the window would bring the match itself back and turn down every right answer. See BUG-20261228-14.
- FEAT-20261228-05: preserve frame timestamps/gap breaks through whitening (BUG-20261228-45 area).
  - DONE (2026-12-28 03:29 IST, Claude): built as the fixes of BUG-20261228-43 and -45 (fdcb0eb, b96c486): holes become silence, and the noise is measured in each stretch on its own.
- FEAT-20261228-06: CI browser web_checks job, MSRV + macOS unit jobs, permissions/timeouts/pinned actions; release checksums/attestation + vendored licence notices in zips; Linux binary package.
  - DEFERRED (2026-12-28 03:29 IST, Claude): useful, none of it a fault in the program. Pinned actions, time limits and checksums are small and can go first. The browser checks need a machine with little else to do. A Linux download is waiting for the owner, who put it off on 26 Dec.
  - Update 2026-12-28 23:35 IST (Claude): the owner asked for the Linux release, so the Linux binary package is ACCEPTED and
    built (`tools/linux`, `.github/workflows/linux-app.yml`; x86_64, glibc 2.35 or newer). Test: `tools/linux/smoke.sh`
    passed, start checks and a real search. The rest of this entry stays DEFERRED.
- FEAT-20261228-07: content-sniff uploads for picture tracks regardless extension/MIME (BUG-20261228-07).
  - DONE (2026-12-28 03:29 IST, Claude): built as the fix of BUG-20261228-07 (72352fb), in the page. The server never looks for pictures: the page is the only thing that sends files to it.

## Notes on why a search failed 2026-12-31 (Claude, asked for by the owner)

- FEAT-20261231-01: keep what a search weighed beside its result, so a wrong or missing answer can be looked into without
  building a special version each time.
  - ACCEPTED (2026-12-31, Claude): the owner asked for it on 30 Dec. A file of its own, `why.json`; `result.json` and the answers
    stay as they are.
  - DONE (2026-12-31, Claude): b1a9509. Tests: `a_failed_search_leaves_notes_on_why`, `locates_synthetic_flyover_offline`, the three in
    `app/why.rs` and `what_is_measured_agrees_with_what_is_admitted`. Tried on three real clips that got no answer: for one the true
    plane was 2467 m off where its curve allows 188 to 753 m, for one its log starts 34 s into the recording, for one nothing ruled it out.
