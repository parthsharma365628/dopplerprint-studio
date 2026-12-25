# Taking the jitter out of logged paths, 25 December 2026

Logged positions a couple of seconds apart are each a few metres off. The engine joined them with smooth curves through
every point, so the path weaved. The weave is only metres wide, but a tone follows speed: predicted tones were off by 1 % or more.
A smoother (`crates/dp-core/src/track/smooth.rs`) now runs over every flight when it is loaded, the comparison flights of the chance
check included.

## How it was found

Clip N451EE_R45 (9 May 2026) of [Zenodo record 24075029](https://zenodo.org/records/24075029) is a real recording of a
turning flight: the log shows an MX2 turning about 80° in some 15 s, right after passing. The thread working on flight data pointed
it out. The engine preferred another aircraft 1.7 km away, though the true spot and aircraft were 3 points behind.
Smoothing the logged path took the misfit between the predicted and heard tone from 1.22 % to 0.38 % of the pitch.

## Method

A Kalman filter with a Rauch-Tung-Striebel pass over position and velocity, the method of `KalmanSmoother6D` in
[traffic](https://github.com/xoolive/traffic) (MIT). No code is shared. Its three settings were chosen from the flight log
alone, by how well each point is foretold by the ones before it (`examples/path_noise.rs`, which prints the settings around the chosen one; 36 were tried): 4 m of position error, 1 m/s of
velocity error, turn 3 m²/s³. No sound was used, so the clips below did not tune it.

With the true aircraft, place and start time, over the 38 clips with a traced tone, the median misfit went from 0.77 % to
0.69 %. It got better by more than 0.02 points on 18 clips and worse on 1. All settings tried helped, so the choice is not delicate.

## Answers on the 40 phone clips

Start time known to 10 s, place to 2 km, with ground heights and real wind. The wrong start times are the same as before.

| | Right (within 1 km) | Wrong (over 1 km) | Don't know | Median error | Answered at a wrong start time |
|---|---|---|---|---|---|
| Paths as logged | 25 | 6 | 9 | 0.36 km | 3 of 40 |
| Smoothed paths | 29 | 5 | 6 | 0.25 km | 3 of 40 |

- Every answer at the right time named the right aircraft, before and after.
- N451EE_R45 went from "don't know" to right, 30 m off. It is also found with the start time known to 60 s and the place to 10 km.
- The true spot lies in the 90% region for all 34 answers (30 of 31 before). Median size 2.4 km².
- One clip got clearly worse: N759NC_R46 went from 0.3 to 2.9 km, the mirror spot on the other side of a straight path. The region shows both.

## Limits

- One real turning flight is one case. Turning flights keep their wide region until there are more.
- Your own flight logs are not smoothed: their errors are different and have not been measured.
- `dopplerprint tracks` and the Python `load_tracks` still give the points as logged.

## Repeating it

```bash
dopplerprint discover clip.wav --out clip.json     # for each clip
cargo run --release -p dp-core --example path_noise -- <cache>/adsb/store cases.tsv     # EACH=1 lists every clip
python3 tools/bench_chance.py target/release/dopplerprint <cache> 2026-05-17 runs/clips17 --clips final_results_40_cases.csv --setups tight --weather
```
