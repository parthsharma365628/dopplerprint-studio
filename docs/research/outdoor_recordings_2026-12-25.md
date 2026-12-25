# Ten outdoor recordings the engine had never heard (25 December 2026)

A test on real recordings from new places, none of them used to tune the engine. App version: `94fa759`.

## Recordings

[Eclipse Soundscapes](https://eclipsesoundscapes.org) volunteers left AudioMoth recorders outdoors at about 425 US sites around the
eclipse of 8 April 2024. Each site's place and recorder clock are published on Zenodo under CC BY 4.0. We used 9 April, the day after.

## How the clips were chosen

All of this was fixed before the app ran on any clip.

1. Keep sites in the contiguous US whose coordinates have at least 4 decimals: 405.
2. From the adsb.lol log, keep sites where a piston, turboprop or helicopter flight passed within 1.5 km between 15:00 and 22:54 UTC,
   below 2,500 m above sea level, at 35 to 150 m/s and without a gap over 15 s in its log: 135. The nearest pass counts.
3. Shuffle with a fixed seed (20261225). Take each site at least 400 km from those already taken, if one file covers the whole clip. That
   left 10; the plan was up to 15.
4. Cut 240 s around the pass, moved by up to 30 s at random.

No site was swapped out afterwards. Clips were not checked for an audible plane first. Choosing moments when a plane is known to have passed
makes this easier than an ordinary recording.

## Results

Right start time only, default settings, ground heights, still air.

| | Within 1 km | Over 1 km off | Can't tell | Median error of the answers |
|---|---|---|---|---|
| A: time to 10 s, place to 2 km, 4 km radius | 5 | 3 | 2 | 0.92 km |
| B: time to 2 min, place to 5 km, 10 km radius | 6 | 0 | 4 | 0.52 km |

A and B are the `tight` and `rough` set-ups of `tools/bench_chance.py`. All 14 answers named the expected aircraft.

| Site (Zenodo record) | State | A | B | Clock error |
|---|---|---|---|---|
| [193](https://zenodo.org/records/21108935) | Texas | 1.58 km | 0.28 km | 25 s |
| [961](https://zenodo.org/records/23308635) | Texas | 0.79 km | 0.93 km | 4 s |
| [144](https://zenodo.org/records/21044349) | Connecticut | 0.90 km | can't tell | 4 s |
| [953](https://zenodo.org/records/20820914) | Indiana | 0.82 km | 0.86 km | 1 s |
| [809](https://zenodo.org/records/23305323) | Ohio | can't tell | can't tell | no plane visible in the sound |
| [117](https://zenodo.org/records/20836368) | Arizona | 0.93 km | can't tell | 29 s |
| [810](https://zenodo.org/records/23305568) | Wisconsin | 0.43 km | 0.67 km | 20 s |
| [272](https://zenodo.org/records/21134918) | Kansas | 2.94 km | 0.13 km | 30 s |
| [322](https://zenodo.org/records/21135144) | Missouri | 4.31 km | 0.37 km | 78 s |
| [278](https://zenodo.org/records/21134931) | Louisiana | can't tell | can't tell | 2 s |

**Clock error** is the shift that makes the sound fit best with the place held within 300 m of the published one. It uses the answer, so it is a
diagnosis and not a test. The three wrong answers in A are at sites 25 to 78 s off, so "within 10 s" was not true there. This is the
likely cause, not a proven one: an error in a published place could look similar.

## Limits

- Ten clips are few. One clip more or less moves every figure by 10 points.
- B was run after A's results were known. Its settings already existed.
- **No runs at a wrong start time**, so this says nothing about how often the app answers when it shouldn't.
- No wind data, unlike the 40 phone clips. That can add error.
- A first run of A on nine clips had no ground heights, because `--offline` was given without cached ones. It gave 4 right, 4 wrong and 1 "can't
  tell", and was replaced by the run above.

## Repeating it

- Check the comment in the WAV header: site 809's file names are in UTC-4 although the record says UTC.
- The flight log of that day is a single `.tar` (`v2024.04.09-planes-readsb-prod-0`), which `locate` can't download by itself. Fetch it and run
  `dopplerprint ingest`.
- Cut each clip and give each search the values below. The start is on 9 April 2024, in UTC. The centre is metres north and metres east of the
  place published in the clip's record, so centre latitude = latitude + north / 111,130, and centre longitude = longitude + east /
  (111,320 x cos(centre latitude)), both rounded to 5 decimals.
- Set-up A: `locate clip.wav --start 2024-04-09T<start A>Z --start-tolerance 10s --near <centre A>,4 --no-weather --yes`.
  Set-up B: start B, `120s`, centre B and radius 10.

| Site | File | Cut from (s into the file), 240 s long | Start A | Centre A (m N, m E) | Start B | Centre B (m N, m E) |
|---|---|---|---|---|---|---|
| 193 | 20240409_060401.WAV | 42034.790 | 17:44:34 | -1341, -424 | 17:44:18 | -3351, -1061 |
| 961 | 20240409_071129.WAV | 29504.456 | 15:23:13 | -1145, -3 | 15:23:13 | -2863, -7 |
| 144 | 20240409_082242.WAV | 41370.312 | 19:52:08 | -291, -532 | 19:51:20 | -728, -1330 |
| 953 | 20240409_100508.WAV | 29995.466 | 18:25:02 | +1697, -608 | 18:24:43 | +4243, -1519 |
| 809 | 20240409_052648.WAV | 42037.803 | 21:07:21 | -641, -1446 | 21:06:31 | -1605, -3615 |
| 117 | 20240409_082037.WAV | 28217.683 | 16:10:55 | -466, +12 | 16:10:56 | -1165, +31 |
| 810 | 20240409_112212.WAV | 36155.117 | 21:24:46 | -942, -276 | 21:24:30 | -2355, -691 |
| 272 | 20240409_045400.WAV | 44027.016 | 17:07:46 | +1105, -340 | 17:07:29 | +2762, -850 |
| 322 | 20240409_185528.WAV | 11260.309 | 22:03:04 | +759, -1601 | 22:02:14 | +1899, -4004 |
| 278 | 20240409_155621.WAV | 1350.377 | 16:18:50 | -1828, -568 | 16:18:34 | -4569, -1422 |

Repeated from this table with the saved clips and a freshly ingested flight log: all 20 runs gave the same answers. Rounding moves two centres by about 1 m.

## Credit

Winter, H., Severino, M., and Volunteer Scientists: *2024-04-08 Solar Eclipse* audio records, Zenodo, linked above, CC BY 4.0. The clips are cut
from those files. Eclipse Soundscapes is an enterprise of ARISA Lab, LLC and is supported by NASA award No. 80NSSC21M0008. The results here are ours and do
not necessarily reflect the views of NASA. Flight data: adsb.lol, ODbL.
