# Several recordings from one spot, searched as one, 26 December 2026

FEAT-20261226-S1. One pass of a plane leaves a long, thin area where the recording could have been made, and often a second
one on the other side of the flight path. Does a second recording from the same spot, of another plane on another day, settle it?

## Answer

Yes, on the one site where it could be tested. With exact start times (10 s) and a place known to 4 km:

- **Two recordings**: 10 of 10 pairs were found, half of them within 0.22 km. The first recording alone was found 9 times of 10, half within 0.35 km.
- **Three recordings**: 6 of 6 were found, all within 120 m.
- **No wrong start time gave an answer**: 0 of 16 when every recording claimed the wrong time.
- **One wrong start time among them**: 14 answers of 16, all with the true spot in the 90% area, the farthest 1.4 km off. The recording with the wrong
  time was left out 14 times of 16. Once it counted beside a right one, and once it pushed the first recording out, which gave no answer.

## How it works

`search/together.rs` runs the ordinary coarse-to-fine search on the sum of the recordings' scores. Each recording keeps its own flights,
start time and curves, and only the spot is shared. A recording that a spot doesn't explain counts as "unknown aircraft" there,
so it can't veto a spot.

`app/together.rs` then asks of each recording whether it belongs:

1. With the others held fixed, it is searched against flights from other times, over the 3,000 spots the others like best. If it fits no
   better than that, or would do as well with an unknown aircraft, it is left out. The worst one goes first, then the rest is searched again.
2. What is left gets the usual chance check, with every recording moved to other times together.
3. If the first recording is itself left out, there is no answer for it (`not_with_others`), however good the others look.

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

Setup "tight". Distances are from the true spot, over the answers given.

| Recordings | Arm | Groups | Answers | Within 300 m | Median | Farthest | True spot in the 90% area | Can't tell |
|---|---|---|---|---|---|---|---|---|
| 1 | alone | 10 | 9 | 4 | 0.35 km | 1.00 km | 9 of 9 | 1 |
| 2 | right | 10 | 10 | 7 | 0.22 km | 0.85 km | 10 of 10 | 0 |
| 2 | one | 10 | 8 | 3 | 0.44 km | 1.00 km | 8 of 8 | 2 |
| 2 | wrong | 10 | 0 | | | | | 10 |
| 3 | right | 6 | 6 | 6 | 0.05 km | 0.12 km | 6 of 6 | 0 |
| 3 | one | 6 | 6 | 5 | 0.14 km | 1.40 km | 6 of 6 | 0 |
| 3 | wrong | 6 | 0 | | | | | 6 |

The mirror spot was ruled out in 6 of 10 pairs and 5 of 6 groups of three with right times, and never for a recording alone. The true spot was in the
90% area every time, so the right side was kept.

The "minute" setup has not been measured yet.

## Limits

- **All clips come from one spot**, and the groups share clips. This is one site measured often, not many sites.
- The standard engine was tuned on part of these clips before ([which](turning_flights_2026-12-24.md)). The joint search has no numbers
  of its own that were tuned on them.
- A wrong recording can count by luck. In a pair with a wrong time it counted twice in 10, and one of those said the mirror spot was ruled out
  because of it (the answer was 0.49 km off and on the right side). `recordings` lists what counted, so a surprising one can be taken out.
- A true recording can be left out too, when its own evidence is weak. The answer is then that of the rest.
- It takes a few times as long as one search: a median of 205 s for two and 243 s for three, against 74 s for one, on 4 busy cores.
- The recordings have to come from exactly the same spot. Two places 200 m apart were not tested.
- `echolocate` has the same idea in its `fuse-site` step ([note](similar_projects_2026-11-05.md)). No code was taken: it works on that program's scores.
