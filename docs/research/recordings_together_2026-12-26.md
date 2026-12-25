# Several recordings from one spot, searched as one, 26 December 2026

FEAT-20261226-S1. One pass of a plane leaves a long, thin area where the recording could have been made, and often a second
one on the other side of the flight path. Does a second recording from the same spot, of another plane on another day, settle it?

## Answer

@@ANSWER@@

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

@@TABLE@@

## Limits

- **All clips come from one spot**, and the groups share clips. This is one site measured often, not many sites.
- The standard engine was tuned on part of these clips before ([which](turning_flights_2026-12-24.md)). The joint search has no numbers
  of its own that were tuned on them.
- @@BACK@@
- A true recording can be left out too, when its own evidence is weak. The answer is then that of the rest.
- It takes a few times as long as one search: a median of @@TIME@@ on 4 busy cores.
- The recordings have to come from exactly the same spot. Two places 200 m apart were not tested.
- `echolocate` has the same idea in its `fuse-site` step ([note](similar_projects_2026-11-05.md)). No code was taken: it works on that program's scores.
