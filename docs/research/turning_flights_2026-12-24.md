# Turning flights, 24 December 2026

## The problem

The bundled example `two-passes.mp3` gave a heatmap that ended in a straight, sharp edge. The true spot was in the blank
part, 269 m from the answer and outside the 90% region. There were three causes.

- **Only the nearest approach counted.** For each flight the search took its single nearest approach to a map cell. A
  flight that loops has several. Which one is nearest changes partway across the map, and beyond that line the search
  compared the sound with the wrong leg and dropped the cells.
- **One tone was cut into several "passes".** The finder fits straight flybys. A circling aircraft makes one unbroken
  tone that rises and falls, which came out as three straight passes with wrong times and distances.
- **The turn itself was never used,** although a logged path that turns predicts a pitch curve that few other places share.

## What changed

1. `events/turning.rs` joins pieces that belong to one unbroken tone, and marks it as a turning flight.
2. `search/path.rs` compares the whole tone with the pitch each logged flight would have made along its real path, for
   every start time the user allows, and keeps the pairings that fit. All of a flight's approaches are considered.
3. `search/wander.rs` lets the engine note drift between 8 s blocks, at a cost. Pilots move the throttle, and a long
   tone would otherwise be rejected for it. The allowed size (0.0050 in log2, about 0.35% per block) was set from the
   drift measured in 29 real phone clips.
4. Flights that turned 60° or more while heard have their own row in `search/calibration.toml`. Its region is wide on
   purpose: it rests on synthetic sound only.

Searches over the whole US still use straight passes.

## What other tools do

Published tools and papers were read for ideas; no code was copied. `prop-geolocate`, `audio-flyover-geolocation` and
`doppler-geo` (all MIT) compare sound with the real path instead of a straight line, which is the idea used here. The
changes here are joining the tone first, pricing engine drift, and testing every approach. Tools without an open-source
licence, or with one that rules out this use, were left alone.

## Measurements

"Right" is within 1 km of the true spot. The old engine is `main` at `4136256`. Every search had a start time good to
10 s and a 4 km radius, so these figures say nothing about looser searches.

### Synthetic sound on real logged flights

Engine note drifting 0.3%, wind up to 5 m/s that the search was not told about.

| Set | Engine | Right | Wrong | Don't know | Median error | Median time |
|---|---|---|---|---|---|---|
| Circling, 16 May 2026, 16 cases, **not used for tuning** | new | 13 | 0 | 3 | 19 m | 17 s |
| | old | 7 | 2 | 7 | | 47 s |
| Rising pitch, 17 May 2026, 16 cases, used while developing | new | 13 | 0 | 3 | 52 m | 15 s |
| | old | 11 | 1 | 4 | 67 m | 51 s |
| Same, engine note steps by 1.5% partway, used while developing | new | 11 | 2 | 3 | 124 m | 15 s |
| | old | 8 | 3 | 5 | 159 m | 62 s |

On the circling set, a start time that was wrong on purpose got 0 answers out of 16 from both engines. The 90% region
held the true spot in all 13 of the new engine's answers there. The two wrong answers with a stepped note are 1.2 and
1.4 km off, so a sudden throttle change is still a weak point.

The bundled example went from 269 m off to about 20 m off, with the true spot inside a 0.2 km² region.

### Real phone recordings

Phone clips from [Zenodo record 24075029](https://zenodo.org/records/24075029). These are ordinary, mostly straight
passes, so they check that nothing got worse. Every answer named the right aircraft.

| Set | Engine | Right | Over 1 km off | Don't know | Median error | Median time |
|---|---|---|---|---|---|---|
| 17 May 2026, 18 clips, used to set the drift size | new | 9 | 6 | 3 | 0.75 km | 48 s |
| | old | 8 | 6 | 4 | 0.78 km | 77 s |
| 16 May 2026, 11 clips; only their engine drift was used in tuning | new | 8 | 0 | 3 | 0.33 km | 47 s |
| | old | 8 | 0 | 3 | 0.33 km | 97 s |

With a start time that was wrong on purpose, the new engine answered none of the 11 clips of 16 May.

On the 17 May clips it answered 2 of 18, about what the chance check allows (1 in 10). The old engine was not run with
wrong start times on these clips.

### Letting the note drift on straight passes too

Only turning tones get the drift allowance. Giving it to every tone was tried on 25 December on the 29 clips of 16 and 17 May, with real ground heights and
wind: 20 right, 5 over 1 km off and 4 "don't know", the same as without it. The median error went from 0.66 to 0.74 km on
17 May and from 0.23 to 0.21 km on 16 May. It is not worth the extra freedom, so straight passes keep a steady note.

## Limits

- No real recording of a turning flight with a known position was available. The gain on turning flights is measured on
  synthetic sound only.
  Update, 25 December: one was found, and smoothing the logged path was needed to place it
  ([note](logged_paths_2026-12-25.md)).
- The same flight log makes and matches the synthetic sound, so errors in the log itself do not show.
- On real clips about a third of the answers are over 1 km off (2.3 km at worst), as before this change.

## Repeating it

`tools/bench_chance.py --help` lists the options: `--turning`, `--rises`, `--jitter`, `--step` and `--wind` for synthetic
sound, `--clips` for real clips. Recordings and flight logs are not in the repository.
