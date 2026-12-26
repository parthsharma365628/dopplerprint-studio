# Several recordings from one spot, searched as one, 26 December 2026

FEAT-20261226-S1. One pass of a plane leaves a long, thin area where the recording could have been made, and often a second
one on the other side of the flight path. Does a second recording from the same spot, of another plane on another day, settle it?

## Answer

On the one site where it could be tested, a second recording made answers closer and never lost one that the first gave alone:

- **Start times known to 10 s, place to 4 km**: half the answers lay within 0.35 km for one recording, 0.22 km for two and 0.05 km for three. All 6
  groups of three were within 120 m.
- **Start times known to 60 s, place to 5 km**, on pairs drawn after the last change: half within 0.91 km for one, 0.16 km for two.
- **Every start time wrong**: no answer from 16 groups at 10 s, but 4 wrong answers from 13 pairs at 60 s. The ordinary search of the first recording
  gave 3 of those 4 by itself. The fourth came from combining: two wrong recordings that backed each other by luck, at low confidence.

So combining sharpens a right start time. It doesn't protect against wrong ones, and a minute's doubt leaves more room for luck than ten seconds.

## How it works

`search/together.rs` runs the ordinary coarse-to-fine search on the sum of the recordings' scores. Each recording keeps its own flights,
start time and curves, and only the spot is shared. A recording that a spot doesn't explain counts as "unknown aircraft" there,
so it can't veto a spot.

`app/together.rs` then asks of each recording whether it belongs:

1. With the others held fixed, it is searched against flights from other times, over the 3,000 spots the others like best. If it fits no
   better than that, or would do as well with an unknown aircraft, it is left out. The worst one goes first, then the rest is searched again.
2. What is left gets the usual chance check, with every recording moved to other times together.
3. If the first recording is left out while two or more others agree, there is no answer for it (`not_with_others`), however good they look.
   When no two agree, the first one is searched as if it were alone, so adding a recording doesn't lose an answer.

The mirror spot counts as ruled out only when no mirror is left in the 90% area.

## The test

37 of the 40 phone clips of [zenodo.org/records/24075029](https://zenodo.org/records/24075029) were made at one spot in Livermore,
California, on five days in May 2026. `tools/bench_together.py` drew groups of them at random and gave each a wrong centre (up to half
the radius away) and a start time off by up to half the tolerance:

- **right**: all start times as recorded;
- **one**: the last recording claims a time 100 to 200 minutes off;
- **wrong**: all of them do, so any answer is a mistake;
- **alone**: the first recording by itself.

Setup "tight" is a start time known to 10 s and a place known to 4 km; "minute" is 60 s and 5 km.

- **solo**: the first recording by itself with its wrong time, to see what the ordinary search makes of it.

Distances are from the true spot, over the answers given. "90% area" counts answers whose area held the true spot.

| Setup | Recordings | Arm | Groups | Answers | Within 300 m | Median | Farthest | 90% area |
|---|---|---|---|---|---|---|---|---|
| tight | 1 | alone | 10 | 9 | 4 | 0.35 km | 1.00 km | 9 |
| tight | 2 | right | 10 | 10 | 7 | 0.22 km | 0.85 km | 10 |
| tight | 2 | one | 10 | 9 | 3 | 0.38 km | 1.00 km | 9 |
| tight | 2 | wrong | 10 | 0 | | | | |
| tight | 3 | right | 6 | 6 | 6 | 0.05 km | 0.12 km | 6 |
| tight | 3 | one | 6 | 6 | 5 | 0.14 km | 1.40 km | 6 |
| tight | 3 | wrong | 6 | 0 | | | | |
| minute, first pairs | 1 | alone | 5 | 5 | 2 | 0.31 km | 2.86 km | 5 |
| minute, first pairs | 2 | right | 5 | 5 | 3 | 0.13 km | 2.86 km | 5 |
| minute, first pairs | 2 | one | 5 | 5 | 2 | 0.31 km | 2.86 km | 5 |
| minute, first pairs | 2 | wrong | 5 | **1 wrong** | 0 | 4.95 km | 4.95 km | 0 |
| minute, first pairs | 1 | solo | 5 | **1 wrong** | 0 | 4.95 km | 4.95 km | 0 |
| minute, new pairs | 1 | alone | 8 | 7 | 3 | 0.91 km | 2.75 km | 7 |
| minute, new pairs | 2 | right | 8 | 8 | 6 | 0.16 km | 2.75 km | 8 |
| minute, new pairs | 2 | one | 8 | 7 | 3 | 0.91 km | 2.75 km | 7 |
| minute, new pairs | 2 | wrong | 8 | **3 wrong** | 0 | 4.95 km | 6.77 km | 0 |
| minute, new pairs | 1 | solo | 8 | **2 wrong** | 0 | 5.86 km | 6.77 km | 0 |

**What was changed after looking.** At first, one other recording could overrule the first, and 2 of the 5 "minute, first pairs" lost an answer the
first recording had alone. The rule in step 3 (no two agree, so search the first alone) was written because of those two. The rows above are with
the rule. The new pairs were drawn afterwards; they come from the same 37 clips.

## Limits

- **All clips come from one spot**, and the groups share clips. This is one site measured often, not many sites.
- The standard engine was tuned on part of these clips before ([which](turning_flights_2026-12-24.md)). The joint search has no numbers
  of its own that were tuned on them.
- A recording with a wrong time can count by luck. As the last of a pair or group it did so once in 29 (the answer was 0.49 km off), and that answer
  said the mirror spot was ruled out because of it. `recordings` lists what counted, so a surprising one can be taken out.
- A true recording can be left out too, when its own evidence is weak. The answer is then that of the rest.
- It takes a few times as long as one search: a median of 205 s for two and 243 s for three, against 74 s for one, on 4 busy cores, and 5 to 6 minutes for two at 60 s.
- The recordings have to come from exactly the same spot. Two places 200 m apart were not tested.
- `echolocate` has the same idea in its `fuse-site` step ([note](similar_projects_2026-11-05.md)). No code was taken: it works on that program's scores.
