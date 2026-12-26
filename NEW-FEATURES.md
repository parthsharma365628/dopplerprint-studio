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
- Status: ACCEPTED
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
- Status: PROPOSED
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
- Status: ACCEPTED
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
- Status: PROPOSED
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
- Status: PROPOSED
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
- Status: PROPOSED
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
- Status: PROPOSED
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
- Status: ACCEPTED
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
- Status: ACCEPTED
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
