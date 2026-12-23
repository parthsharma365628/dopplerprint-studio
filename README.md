# Dopplerprint Studio

Find where a recording was made from the aircraft heard in it.

A propeller plane's pitch falls as it flies past. How it falls depends on where the microphone was, and public
ADS-B data records where the plane was. This project matches the two and shows the result on a map.

It is built on [Dopplerprint](https://github.com/Hexay/dopplerprint) by Henry Alexander (MIT), starting from
commit `c271b82` with its history kept. Two things are being added:

- **Fewer wrong answers.** The engine should say "I don't know" when a match could be chance.
- **A better web app.** A map, heatmap, spectrogram and animations that explain each result.

**Status: in development.** The engine changes and the new web app are being built, and neither has been measured
on real recordings yet.

## What it needs

- At least one propeller plane or helicopter that can be heard passing. Jets rarely work.
- The time the recording started, to within a few minutes, and roughly where it was made.
- A place in the contiguous US. Other areas aren't supported yet.

Most ordinary recordings can't be located. In an independent test of Dopplerprint,
[AircraftWitness](https://arxiv.org/abs/2611.08791), 4 of 73 selected clips were placed within 1 km.

## Run it

You need Rust 1.90 or newer. On Windows you also need the Visual Studio C++ build tools.

```bash
cargo build --release -p dp-cli
./target/release/dopplerprint serve --open
```

This opens the local web app at `http://127.0.0.1:8737/`. On Windows the program is
`target\release\dopplerprint.exe`. To use the command line instead:

```bash
./target/release/dopplerprint locate clip.wav --start "2026-05-14 10:02 -07:00" --near "Livermore, CA"
```

The first search of each date downloads about 3.5 GB of flight data and keeps about 1.5 GB. Every option is in
[docs/USAGE.md](docs/USAGE.md).

## Reading a result

| Status | Meaning |
|---|---|
| `found` | A location passed every check |
| `inconclusive` | The engine doesn't know. The message says why |
| `needs_input` | The time, place or flight data is missing |

## Documentation

- [AGENTS.md](AGENTS.md): how to work on this code, for people and coding agents
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): how the engine is put together
- [docs/PHYSICS.md](docs/PHYSICS.md): the model behind it
- [docs/UPSTREAM_README.md](docs/UPSTREAM_README.md): the original project's README, with its accuracy figures and
  data credits

## Responsible use

A result can reveal where a person was. Use this on your own recordings, or with the recordist's consent. Don't use
it to find or track people.

## Licence and credits

[MIT](LICENSE). The method comes from
[colsto's video](https://www.youtube.com/watch?v=UytYrhYLOKI). Flight data is from [adsb.lol](https://adsb.lol)
under the [ODbL](https://opendatacommons.org/licenses/odbl/1-0/). Other data credits are in the
[upstream README](docs/UPSTREAM_README.md#credits-and-data).
