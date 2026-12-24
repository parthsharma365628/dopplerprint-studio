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

### FEAT-20261225-08 — Privacy audit before sharing ("does my clip leak my location?")
- Status: PROPOSED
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
