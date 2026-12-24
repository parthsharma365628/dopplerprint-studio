# Real ground heights, 25 December 2026

Sound from an aircraft arrives sooner where the ground is higher. Until now `locate` assumed ground at sea level unless a
ground-height file had been prepared by hand, so at Livermore, 153 m up, every distance was wrong by a little and
the best spot by hundreds of metres.

`locate` now fetches the 30 m elevation model for the search area by itself (`app/inputs.rs::terrain`, which uses the
existing `dem::ensure_dem`): USGS 3DEP first, Copernicus where that has no tile. A tile is about 60 MB and is kept.
At most 1 GB is fetched for one search. With `--offline`, or in `serve` with downloads turned off, only kept tiles are
used, and without any the search falls back to sea level and says so.

## Measurements

Phone clips from [Zenodo record 24075029](https://zenodo.org/records/24075029), true start time good to 10 s, 4 km radius,
no weather data. Same engine, with and without ground heights. No setting was tuned on the result.

One straight pass sounds the same from either side of the flight path, so the search often can't tell a spot from its
mirror image. "Best spot or its mirror" is the distance from the truth to the nearer of the two.

@TABLE@

Every answer named the right aircraft in both runs.

## Limits

- All clips are from one region with fairly flat ground. Hilly places should gain more, but that is not measured.
- Which side of the path is still a guess for one straight pass. Several clips now have their mirror spot closer to the
  truth than the best spot.
