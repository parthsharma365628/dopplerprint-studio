# Saying that a plane is about to pass, 25 December 2026

"Is a plane coming?" beside "Record here" asks adsb.lol which aircraft are flying now, and names the propeller planes and helicopters that
will pass within 2.5 km in the next 5 minutes if they fly straight on (`app/live.rs`). Planes turn, so how often does that
come true?

## Measurement

The logged traffic of 20 December 2026 stands in for the live feed (`crates/dp-core/examples/live_passes.rs`): 5,000
random times between 15:00 and 24:00 UTC, each at a random spot within about 9 km of a low propeller plane somewhere in the
contiguous US. 934 passes were named. Nothing was tuned on the result except that forecasts over 3 minutes ahead are worded as "may".

| Named this long ahead | Passes | Came within 2.5 km | Came within 5 km | Time off, median / 90th percentile |
|---|---|---|---|---|
| Under 1 minute | 352 | 97 % | 100 % | 1 / 6 s |
| 1 to 2 minutes | 297 | 83 % | 95 % | 1 / 12 s |
| 2 to 3 minutes | 165 | 76 % | 92 % | 3 / 28 s |
| 3 to 5 minutes | 120 | 50 % | 70 % | 6 / 47 s |

## Limits

- **The live service itself has not been tried**, because it can't be reached from where this was built. Its format (readsb's) is known
  and tested with made-up answers. Positions there are a few seconds old, which is allowed for but not in the numbers.
- One winter day. Flight schools, where planes circle, will do worse.
- Aircraft that send no position are never named, and a pass within 2.5 km isn't always loud enough.
