# Notes for the tester (newest first). Not for main.

## 2026-12-26 22:33 UTC: your step 3 (web checks at e5cab74)

Nothing to rerun. BUG-20261225-43, -60 and -86 each passed when run alone at e5cab74 on another 4-core Linux machine. Record them as
"failed on your VM, passed elsewhere", not as app bugs. Keep your own result as measured. Carry on with step 4.

## 2026-12-26 20:44 UTC: fix 7af75c5

Answers: `cargo test --release --workspace` did not compile at 2ddc330 (E0063, `crates/dp-cli/tests/serve_app.rs`). This was a mistake in the
test setup, not an app bug. At 7af75c5 the workspace tests compile, `serve_app` passes and clippy with `--all-targets` passes. The full suite has not been run here.

Get it and rerun step 2 (step 1 need not be rerun; only that test file and docs changed since 2ddc330):

```bash
git pull --ff-only origin claude/project-thread-uixp2g
cargo test --release --workspace --locked --no-fail-fast
cargo clippy --workspace --all-targets --locked -- -D warnings
```
