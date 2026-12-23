# Nine decoys instead of two, 2026-12-23

Code: `app/decoy.rs`, `judge` in `app/run.rs`. User docs: docs/USAGE.md#decoy. Tool: `tools/bench_chance.py`.
Follows docs/research/decoy_check_2026-11-04.md.

## Problem

The earlier check compared the answer with two decoys. If the recording has nothing to do with the flights at the
given time, the real search is just one more shift, so it beats both decoys 1 time in 3.

## Change

- Nine decoys, and the answer must beat all of them: 1 time in 10 by chance (`MAX_P_CHANCE`).
- The check stops at the first decoy that does as well, so most rejected runs end early.
- A decoy with under half the real search's flights is skipped; up to 19 shifts are tried to find nine.
- With fewer than nine, the run is inconclusive (`unchecked`).
- An inconclusive report has no `location`; the best spot is in `rejected`, the cause in `reasons`.

## Measurement

Real traffic, synthetic sound: 24 low propeller and helicopter passes logged on 2026-05-17 (adsb.lol), sound
rendered with `dopplerprint sim` for a microphone 300-1200 m off the track, searched against the whole day.
*Tight* is ±10 s and 4 km, *rough* ±120 s and 10 km. *Wrong* claims a start 100-200 min off, so every answer is
false. The old rule is computed from the same runs (its two decoys are the first two of the nine). Rough with
the right time was run on the first 12 flights only, because of the time it takes.

| setup | start time | runs | answers, old | answers, new |
|---|---|---|---|---|
| tight | wrong | 24 | 5 | **1** |
| rough | wrong | 24 | 9 | **3** |
| tight | right | 24 | 22 (20 within 1 km) | 22 (20 within 1 km) |
| rough | right | 12 | 11 (11 within 1 km) | 11 (11 within 1 km) |

False answers fall from 14 to 4 of 48, and no good answer was lost.

## Limits

- The sound is synthetic, clean and from one aircraft, so good answers score far above the decoys. Real phone
  recordings have weaker margins, and some good answers will be withheld there. Not measured yet.
- The 48 wrong-time runs reuse the same 24 flights and recordings, on one day.
- Two answers with the right time are 2.0 and 3.5 km off and pass under both rules; this check does not catch them.
- An earlier version compared 19 decoys and allowed one better. It was cut to nine for speed before this
  measurement, after looking at five runs; nothing was tuned on the results above.
- Chance matches still pass about 1 time in 10, per run. Repeated tries with other settings raise that.
- Cost: a run that passes needs ten searches instead of three. One rough search took about 17 s on 4 cores, so
  about 170 s instead of 50 s.

```bash
dopplerprint ingest v2026.05.17-planes-readsb-prod-0.tar.aa --out CACHE/adsb/store --typedb CACHE/typedb
python3 tools/bench_chance.py target/release/dopplerprint CACHE 2026-05-17 OUT --n 24
```
