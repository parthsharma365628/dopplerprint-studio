# A recorder whose clock is wrong (26 December 2026)

Three of ten answers in the [outdoor test](outdoor_recordings_2026-12-25.md) were wrong at sites whose clock seemed 25 to 78 s off, while the search was
told "good to 10 s". Can the search notice?

## What can be known

One plane flying straight past at a steady speed fits any start time: a later start with the spot moved along the path gives the same sound
([clock_along_track](clock_along_track_2026-11-04.md)). A turn, a change of speed, hills or a second pass break the tie. So the search must often say that it doesn't know.

## Method (`app/clock.rs`)

When the person gives a start to better than 2 minutes, with a place, for one day and the standard engine:

1. Search again with 2 minutes to either side.
2. The start is **pinned** when every spot within 5 of the best score has a start within 15 s of the best one's.
3. If the pinned start lies outside what was given, compare with the best score inside it. Below 20 s of tolerance the search scores a shorter stretch
   of sound, so its scores can't be compared; that window is searched again at 20 s.
4. If the looser search wins by 5 or more, its answer replaces the first. The chance check then uses the same 2-minute windows.
5. Otherwise nothing changes, and the result says how far the same flight's spot moves for 30 s of clock error.

The 5 is 3.2 nats in the score's own calibration (1.58 per nat), about 24 to 1. It was chosen after seeing the ten outdoor sites, before the phone clips were scored in full: ten of them had
been looked at.

We looked for existing code to reuse. Nothing found estimates a recorder's clock from an aircraft; mains-hum dating needs a log of the grid's
frequency at the time. The search itself is reused instead.

## Results

Start said to be good to 10 s, 4 km radius, centre up to 2 km off, real ground heights, still air.

**Phone clips** ([Zenodo 24075029](https://zenodo.org/records/24075029), 40, clocks good to a few seconds). "Clock off" adds 15 to 80 s either way; "wrong time" adds 100 to 200 minutes.

| | Within 1 km, before | now | Over 1 km off, before | now | Can't tell, before | now |
|---|---|---|---|---|---|---|
| Right time | 27 | 27 | 7 | 7 | 6 | 6 |
| Clock off | 1 | 3 | 18 | 18 | 21 | 19 |
| Wrong time | 0 | 0 | 3 | 2 | 37 | 38 |

- With the right time no clock was called wrong. With the clock off, 3 of 40 were corrected, and their start times were 0, 3 and 10 s out afterwards.
  Two of them are now placed to 0.5 km or better; the third, a "can't tell" before, is 2.7 km off.
- **The clock can't be recovered from most clips.** 18 of 40 still give a wrong place when the clock is off by more than was said; 16 of those 18 are marked low confidence.
- The distance given for 30 s holds up. For the 17 wrong-clock answers that had one, the true miss divided by what it predicts for the real clock
  error has a median of 1.06, and 15 of 17 lie between 0.95 and 1.35.
- "Before" is this version without the second search. It was run on the 3 clips of 14 May, whose answers were identical wherever nothing was
  corrected, and on every run where something was corrected or nothing had matched; the rest are taken to be the same.

**Outdoor sites**, true start only: before 5 right, 3 wrong, 2 can't tell; now **7 right, 1 wrong, 2 can't tell**.

| Site | Before | Now | Start found | Clock error from the published place |
|---|---|---|---|---|
| 272 | 2.94 km | 0.13 km | 29 s early | 30 s |
| 322 | 4.31 km | 0.37 km | 74 s early | 78 s |
| 193 | 1.58 km | 1.57 km | can't tell | 25 s |

These sites were used to choose the 5, so this is not a fresh test. No other site changed. Wrong start times were not tried on them.

## Limits

- Clocks more than 2 minutes out are not looked for. With hours of error the second search matched other flights in 10 of 40 clips; the
  chance check turned down all 10. That is why nothing is said about the clock unless the result is `found`.
- It costs one or two more searches, on top of up to ten for a normal answer.
- A file's own timestamp, several days, a search of the whole country and the geodoppler engine are left as they were.

## Repeating it

`python3 tools/bench_chance.py <bin> <cache> <date> <out> --clips final_results_40_cases.csv --setups tight --arms right,slip,wrong`, once for
each of the six dates. The wrong-time runs need flights from about 5 hours around each clip in the cache.
