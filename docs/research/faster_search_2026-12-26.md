# A faster search, 26 December 2026

The condition for this work was that the answers stay as good as before. "Old" is `main` at `67bce2a`.
**Measurements are still running.** What is missing is said below.

## What changed

- **A rough look first** (`crates/dp-core/src/app/pipeline.rs`). Every cell is scored roughly, and only the promising ones in full: the best 200, plus every
  cell within 20 points of the best. The searches of the chance check need only their best score, so they keep 50. Not used for recordings
  searched together, the whole country or the second engine.
- **Hopeless pairings are skipped** by a lower bound on what they can cost (`search/path.rs`). This can't change a result.
- **The sound is prepared once** for a recording and shared by its up to ten searches.
- **The first match is shown early**, marked as still being checked. It isn't an answer until the checks are done.
- **An NVIDIA card gets heavy batches only**, unless Settings or `--backend` say otherwise.

## On an NVIDIA graphics card

Three phone clips, each searched with the time known to 10 s ("tight") and to 2 minutes ("rough"), three times with each choice of where light and
heavy work run. A laptop with an RTX 3050 (driver 617.42) and a Ryzen 7 7435HS (16 threads) on mains power, offline, still air. Median seconds for the
whole search, and for the scoring alone:

| Search | Processor only | Light on processor, heavy on card (`auto`) | All on card (`cuda`) | Light on card, heavy on processor (`cuda-light`) |
|---|---|---|---|---|
| N373DF_R06 tight | 3.48 / 2.34 | **1.72 / 0.47** | 1.63 / 0.30 | 3.95 / 2.74 |
| N373DF_R06 rough | 5.90 / 2.48 | **2.46 / 0.47** | 2.44 / 0.32 | 6.72 / 2.91 |
| N662EZ_R48 tight | 5.33 / 3.78 | **1.90 / 0.62** | 1.85 / 0.47 | 6.04 / 4.39 |
| N662EZ_R48 rough | 6.25 / 3.71 | **2.56 / 0.63** | 2.58 / 0.47 | 7.14 / 4.25 |
| N451EE_R51 tight | 1.62 / 0.33 | 1.67 / 0.33 | 1.86 / 0.33 | 1.64 / 0.33 |
| N451EE_R51 rough | 2.81 / 0.27 | 2.87 / 0.28 | 3.08 / 0.27 | 2.85 / 0.28 |

- Status and place were identical in all 80 runs, and chance scores differed by at most 6e-7.
- N451EE_R51 is matched with a drifting engine note, which always runs on the processor, so the card can't help.
- `auto` is about as fast as `cuda` where the card helps, and doesn't start the card where it can't. Light work on the card with heavy work on the
  processor was never faster than no card.
- **Where heavy starts** (`HEAVY` in `search/backend.rs`): each batch was timed on both. At 17 to 34 million steps the card and the processor took about
  2 ms each; at 270 to 540 million 4.6 against 37 ms. The first guess, 300 million, was too high. It is now 20 million. The limit was set on the same
  three clips as the table.
- That first run also showed searches without work for the card taking up to 50 % longer to score because a card was there: they were scored in the
  card's large batches. They now keep the small ones.

## Not measured

- Any other card, and searches over many days on a card.
