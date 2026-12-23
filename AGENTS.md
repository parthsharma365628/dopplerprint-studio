# Guide for coding agents

Dopplerprint Studio locates a recording from the aircraft heard in it. It is a fork of
[Hexay/dopplerprint](https://github.com/Hexay/dopplerprint) at `c271b82`. Read [CONTRIBUTING.md](CONTRIBUTING.md)
for the code rules and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the design.

## Where things are

| Path | What it holds |
|---|---|
| `crates/dp-core` | All computation: audio, ADS-B, search, checks, output files |
| `crates/dp-core/src/app/run.rs` | The `locate` steps, in order |
| `crates/dp-core/src/app/report.rs` | The result format (`result.json`) |
| `crates/dp-core/src/app/decoy.rs` | The check that a match beats chance |
| `crates/dp-cli` | The `dopplerprint` command |
| `crates/dp-serve` | The local web server and web app |
| `crates/dp-py`, `python/` | Python package and data preparation |
| `experiments/`, `tools/` | Evaluation configs and scripts |

## Commands

```bash
cargo build --release -p dp-cli
cargo test --release -p dp-core --lib app::            # quick, after changing the app layer
cargo test --release -p dp-core --test app_locate      # offline end-to-end locate
cargo test --release --workspace                       # everything
cargo clippy --workspace --all-targets --locked -- -D warnings
```

CI runs clippy with `-D warnings` and the full test suite on Linux.

## Rules

- **Don't report a location that isn't trusted.** Not knowing is a correct answer. Never loosen a check to get
  more answers without measuring wrong answers as well.
- **Measure accuracy claims.** Report correct answers, wrong answers and "don't know" separately, and run controls
  with a wrong start time. Say which recordings were used for tuning.
- Don't put unmeasured results in the README.
- Keep computation in `dp-core`. The server and web app only display it.
- Only the contiguous US is supported for now. That was the owner's choice.
- Don't copy code from KhyBolt/aircraft-doppler or Xbang0222/doparc. Neither has an open-source licence.
- Don't commit recordings, ADS-B archives or anything else under `data/` except `data/MANIFEST.md`.
- Keep `LICENSE` and the credit to Henry Alexander.
- Use branches and pull requests for changes to `main`.

## Working at the same time

Engine work owns `crates/dp-core/src/app/{decoy,nationwide,report,run,text}.rs` and `crates/dp-core/src/search`.
Web work owns `crates/dp-serve`, `crates/dp-cli/src/cmd/serve_backend.rs`, `crates/dp-core/src/output`,
`crates/dp-core/src/app/results.rs` and `assets/viewer.html`. Agree on changes to `result.json` first.
