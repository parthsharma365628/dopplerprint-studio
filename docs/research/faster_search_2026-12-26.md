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

Three phone clips, each searched with the time known to 10 s and to 2 minutes, twice on the processor and twice on the card. A laptop with an RTX 3050
and a Ryzen 7 7435HS on mains power, offline, still air.

- The card and the processor gave the same place and status in 6 of 6 searches, and chance scores within 0.000001.
- Another program was using about 4 processor cores, so these times are not to be relied on; the test is being repeated.
- This was the version that sent everything the card can score to it. The choice between light and heavy work, and the limit between them
  (`HEAVY` in `search/backend.rs`), have not been measured on a card yet.
- Matching a drifting engine note always runs on the processor, whatever is chosen.

## Not measured

- More than one kind of card, and searches over many days on a card.
