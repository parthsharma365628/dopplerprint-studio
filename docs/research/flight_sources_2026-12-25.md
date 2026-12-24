# Fetching only the flights nearby, 25 December 2026

## The problem

The first search of any date downloaded the whole adsb.lol day, about 3.5 GB, though a search near a known place uses a
few dozen aircraft.

## What was looked at

| Source | Verdict |
|---|---|
| adsb.lol `globe_history` read by byte range | **Used.** The same data and licence (ODbL) as before, any day since the archive began, no account |
| ClickHouse's database behind [adsb.exposed](https://github.com/ClickHouse/adsb.exposed) | Not used. It answers area queries well, but it is a staging server that is deliberately broken for testing, there is no stated permission for other programs, and it mixes in airplanes.live data, which may not be used commercially outside that site |
| OpenSky | Needs an approved account; research use only |
| ADS-B Exchange samples | Free for the 1st of each month only, no licence stated |
| airplanes.live, adsb.fi | Live positions only, or a paid history |

## How it works

[docs/DATA.md](../DATA.md) has the steps. The archive has no index, but it holds snapshots of where every aircraft was
each 10 s, and each trace directory is one contiguous run. That is enough to find a few files with small reads.

## Measurements

adsb.lol day of 20 December 2026, against the same day downloaded whole (3.54 GB).

| Place, radius, hours | Flights by area | Flights by day | Downloaded | Time on a fast link |
|---|---|---|---|---|
| Radnor OH, 25 km, 1 h | 14 | 14 | 125 MB | 10 s |
| Livermore CA, 25 km, 2 h | 191 | 191 | 450 MB | 64 s |
| New York, 25 km, 1 h | 360 | 361 | 464 MB | 77 s |
| Dallas, 40 km, 1.5 h | 530 | 530 | 551 MB | 90 s |
| West Kansas, 50 km, 3 h | 13 | 13 | 226 MB | 20 s |
| Denver, 25 km, 0.8 h | 164 | 164 | 273 MB | 52 s |
| Miami, 25 km, 1 h | 152 | 152 | 312 MB | 59 s |
| Yellowstone, 50 km, 4 h | 16 | 16 | 266 MB | 17 s |

The archive's layout and earlier areas were cached from row to row, so a first search costs up to 40 MB more. The flight
missing in New York was at 10 m, on the ground.

**Whole searches.** Synthetic sound on real flights (`tools/bench_chance.py --n 5 --seed 3`), each searched from the day
and from its area, with right and wrong start times. All 20 searches gave the same status, reasons,
position to 1 m, score, number of flights and number of chance checks. Each downloaded 135 to 608 MB. The first try had
two answers withheld as unchecked: the saved box came back from disk a rounding error smaller than the one asked for, so
the chance check found no other times. That is fixed and tested.

**Heights.** Aircraft that report only pressure altitude are corrected with the offset of others nearby. An area holds
fewer of those, so two flights differed by 69 m in height. Thin bins now borrow from the cells around them, for whole
days as well. Tested on 17,925 aircraft that do report both, below 10,000 ft:

| Correction | Cases | Median error | 90% under |
|---|---|---|---|
| None | 163,314 | 39 m | 103 m |
| Two or more others in the same hour, 1° cell and height band | 141,488 | 8 m | 25 m |
| Where that fails: none | 21,826 | 46 m | 122 m |
| Where that fails: 3×3 cells, same height band | 20,214 | 11 m | 29 m |
| Where that fails: same cell, any height | 21,301 | 107 m | 223 m |

## Limits

- One date was compared in full. The archive's layout differs between days (snapshots first or last); both orders were
  read, but only 20 December was compared.
- Many small reads: a slow or distant connection takes longer than the size suggests. Not measured.
- A search of the whole country still needs the whole day.
