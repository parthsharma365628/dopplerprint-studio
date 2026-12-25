# A second engine: geodoppler's method, 25 December 2026

`locate --engine geodoppler`, or "Search method" in the site, looks for the spot in a different way. It gives a second
opinion, not a better one: it answers fewer recordings than the standard engine. Two engines that share no scoring and
still name the same aircraft and spot are better evidence than one.

## Method

It follows [geodoppler](https://github.com/dreamiurg/geodoppler) (MIT, copyright 2026 Dmytro Gaivoronsky; notice in
`crates/dp-core/src/search/geodoppler/LICENSE`), rewritten in Rust. Each nearby flight's exact pitch curve is laid over the
spectrogram, and the average brightness under it is the score. The two strongest passes choose the spots and flights to
try, and the other passes are then explained from there. The notes in `search/geodoppler/mod.rs` give the steps.

Different from the original:

- Passes come from this program's own detection, and the sound speed, wind and terrain from its own model.
- Closest times come from the exact track instead of steps of 1 s. Helicopters are kept; jets are left out, as in the original.
- A flight's match is shown as a share of what a straight pass fitted to the sound itself scores. Below 0.85 it is
  turned down as a misfit.
- **The chance check decides.** The same search runs against flights from other times, as for the standard engine, and an
  answer they can equal is withheld. The original has no such check.
- It gives no 90 % area. That area is calibrated for the standard engine's scores only.
- It needs `--near`, and does not follow turning flights.

## Measurements

"Wrong time" is the control: the recording is given a start time that is off, so every answer is a mistake.

**Phone clips** from [Zenodo record 24075029](https://zenodo.org/records/24075029), start time good to 10 s, 4 km radius, no
weather data (`tools/bench_chance.py --clips … --setups tight --engine geodoppler`):

| Clips | Answered | Within 1 km | Don't know | Wrong time: answered |
|---|---|---|---|---|
| 16 May 2026, 11 clips (used to set the 0.85) | 7 | 7 | 4 | 0 of 11 |
| 17 May 2026, 18 clips (not used for it) | 11 | 8 | 7 | 2 of 18 |
| Both | 18 | 15 | 11 | 2 of 29 |
| Both, before bugs 64, 65, 69 and 72 were fixed | 20 | 15 | 9 | 1 of 29 |
| Standard engine, both days, run the same way | 25 | 19 | 4 | 2 of 29 |

All 18 answers name the right aircraft; three are more than 1 km off (1.1, 1.4 and 2.3 km). No answer had more than "medium"
confidence. The fixes took away two wrong spots and let one more wrong-time answer through: a pass that no flight fits no
longer adds to the score, also not to that of the chance check's searches. On the simulated recordings nothing changed.

**The other 11 clips** of that record, from 9, 12, 13 and 14 May 2026, were first run after everything above was settled, so nothing
was tuned on them. Both engines ran on the same version, 25 December 2026:

| Engine | Answered | Within 1 km | Don't know | Wrong time: answered |
|---|---|---|---|---|
| This one | 7 of 11 | 5 | 4 | 0 of 11 |
| Standard | 6 of 11 | 5 | 5 | 1 of 11 |

One answer of this engine names the wrong aircraft, 1.8 km off, with "medium" confidence (N451EE_R45). That aircraft was
turning by some 80° as it was recorded, which this engine doesn't follow; the standard engine withheld its answer. Both
place N784MB_R04 2.0 to 2.2 km off with the right aircraft. Both answered 5 times, 3 of them within 1 km of each other, and
those 3 were right.

**Simulated recordings** over real traffic of 20 December 2026 (seed 7, 14 places, not used for tuning):

| Start time known to | Answered | Within 1 km | Don't know | Wrong time: answered |
|---|---|---|---|---|
| Seconds (`tight`) | 6 of 14 | 6 | 8 | 2 of 14 |
| Minutes (`rough`) | 6 of 14 | 6 | 8 | 1 of 14 |
| Seconds, standard engine | 9 of 14 | 8 | 5 | 1 of 14 |

So the wrong-time rate was 3 of 28 here and 2 of 29 on real clips. These counts are too small to tell apart.

**Since logged paths are smoothed** ([research note](logged_paths_2026-12-25.md)), this engine was run again on all of these.
The tables above are from before that. The differences are too small to call better or worse:

| Recordings | | Answered | Within 1 km | Wrong time: answered |
|---|---|---|---|---|
| 40 real clips | before | 25 | 20 | 2 of 40 |
| | since | 26 | 20 | 2 of 40 |
| 28 simulated | before | 12 | 12 | 3 of 28 |
| | since | 12 | 11 | 4 of 28 |

**When both engines are asked** (the clips and the `tight` simulations above, 43 recordings):

| | True start time | Wrong start time |
|---|---|---|
| Both answer, within 1 km of each other | 19, of which the standard engine is within 1 km of the truth in 16 | 1 |
| Both answer, further apart | 3 | 0 |
| Only one answers | 14 | 5 |

Agreement makes an answer more likely to be right, but does not prove it: once they agreed on a wrong start time. On a single
straight pass both can also pick the same wrong side of the path. That one engine stays silent says little.

A search took 2 s in the middle and 30 s at most, four processor cores shared by three searches.

## Limits

- Few clips, one region, light aircraft at 300 to 1,500 m.
- Tuned by hand on the 16 May clips and on simulated recordings of seed 3: the 0.85, and before it a stricter limit that
  turned away right answers without stopping more wrong ones.
- A single straight pass sounds the same from both sides of the path, for this engine as for any other.
