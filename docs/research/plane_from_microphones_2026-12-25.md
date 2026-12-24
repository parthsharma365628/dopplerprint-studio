# Finding the plane from two or three microphones, 25 December 2026

FEAT-20261225-07, Phase 0. The question: can two or three recordings of one flyover, from known places with matching
clocks, give the aircraft's track and height **without any flight data**? This was tried on made-up passes only. No real
recording was used, and nothing in the app uses it.

## Answer

- **Three microphones: yes, on simulated passes.** Under ordinary conditions all 250 passes were placed, half of them within
  8 m and nine in ten within 22 m, with speed within 1 m/s and heading within 1°. A height was given for 77 % of them, half
  within 4 m and nine in ten within 17 m.
- **Two microphones: only up to a mirror image.** The same pass on the other side of the line through both fits equally
  well. Speed and height are the same on both sides, the place and heading are not. The solver returns both.
- **Two microphones also can't check their own clocks.** With clocks 2–20 s apart, 40 % of passes still got an answer and
  more than nine in ten of those left out the truth. So the solver refuses two recordings unless they come with at least 10
  arrival times spread over 27 s that both heard, or the caller vouches for the clocks (`Trust::clocks_checked`).

## How it works

`crates/dp-core/src/array`:

1. `start.rs` reads speed and note from each curve (`events::fit_cv_with`), tries 3,600 straight flights and improves the best 40.
2. `model.rs` predicts the note at each microphone in closed form, from when the sound left the aircraft, not from when it
   arrived. Unknown besides the flight, each with an expected size (`Trust`): sound speed, wind, climb, each clock, each
   microphone's place, and a slow drift of the engine's note that all microphones share.
3. `solve.rs` fits all of it together from every start, follows each flight to other heights while the recordings still
   allow it, and returns one flight, several, or can't tell. It refuses when the misfit is too big, when clocks, places,
   wind or climb must be strained to fit, or when the 90 % region reaches over 500 m.

`simulate.rs` makes the passes and shares no physics with the model: it steps back in time to find when sound left.

Arrival-time differences are optional. They need the same engine sound to be matched between microphones 0.5–2 km apart to
about 20 ms, and whether real recordings allow that is unknown. So everything was measured with and without them. Without
them the results are nearly as good.

## What was simulated

Speed 40–90 m/s, height 200–2,000 m, passing up to 2 km to either side, any heading, engine note 60–110 Hz. Microphones
0.5–2 km apart, up to 5 km of hearing range. "Ordinary" means: each harmonic traced to 0.08 Hz and 60 % of six harmonics
traced at any moment, clocks 10 ms, places 3 m, sound speed 2 m/s, wind 3 m/s, engine drift 0.1 %, arrival times 20 ms
(all standard deviations; wind per direction). Other rows change only what they name. The solver was never told which row it was in.

Thresholds were tuned on seed 1. The numbers below are from seed 11: 250 passes per row, 16,000 in all. They replace
a first set from seed 7, measured before the fixes of BUG-20261225-50 to 54. Apart from the arrival-time rule above, no
threshold was changed after seeing either set.

- **Place, height, speed and heading** are errors, median and 90th percentile, of answered passes. With several alternatives
  the nearest one counts, so for two microphones this is the error *once something else settles the side*.
- **Wrong**: every returned flight is over 500 m off and its own 90 % region leaves out the truth.
- In the row where each microphone follows the nearer of two aircraft, an answer near either one is right for "Wrong". The
  other columns compare with the first aircraft only.
- **Height given**: the 90 % interval is within ±30 %. Otherwise the height counts as unknown.
- The last column should be at least 90 %. It is mostly near 100 %, so the regions are wider than they need to be.

| Mics | Condition | One answer | Several | Too wide | Misfit | Wrong | Place m (50/90 %) | Height m (50/90 %) | Height given | Speed m/s (50/90 %) | Heading ° (50/90 %) | Truth in 90 % place / height |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 3 | ordinary | 100 % | 0 % | 0 % | 0 % | 0 % | 8.2 / 22 | 4.0 / 17 | 77 % | 0.2 / 0.5 | 0.2 / 0.5 | 100 % / 100 % |
| 3 | clean | 100 % | 0 % | 0 % | 0 % | 0 % | 1.5 / 6.7 | 0.9 / 3.0 | 86 % | 0.0 / 0.1 | 0.0 / 0.1 | 100 % / 100 % |
| 3 | noisy curves | 100 % | 0 % | 0 % | 0 % | 0 % | 11 / 43 | 7.9 / 27 | 80 % | 0.2 / 0.5 | 0.2 / 0.5 | 99 % / 100 % |
| 3 | few harmonics | 100 % | 0 % | 0 % | 0 % | 0 % | 8.2 / 25 | 4.5 / 15 | 79 % | 0.2 / 0.4 | 0.2 / 0.5 | 100 % / 100 % |
| 3 | clocks 0 ms | 100 % | 0 % | 0 % | 0 % | 0 % | 7.6 / 24 | 4.1 / 17 | 81 % | 0.2 / 0.5 | 0.2 / 0.5 | 100 % / 100 % |
| 3 | clocks 50 ms | 100 % | 0 % | 0 % | 0 % | 0 % | 7.8 / 25 | 4.2 / 15 | 81 % | 0.2 / 0.5 | 0.2 / 0.5 | 100 % / 100 % |
| 3 | clocks 100 ms | 100 % | 0 % | 0 % | 0 % | 0 % | 10 / 27 | 5.8 / 17 | 81 % | 0.2 / 0.6 | 0.3 / 0.7 | 100 % / 100 % |
| 3 | microphones 15 m off | 100 % | 0 % | 0 % | 0 % | 0 % | 26 / 62 | 11 / 41 | 78 % | 0.4 / 0.9 | 0.6 / 1.8 | 78 % / 88 % |
| 3 | wind 8 m/s, sound 5 m/s off | 100 % | 0 % | 0 % | 0 % | 0 % | 12 / 36 | 7.7 / 22 | 78 % | 0.3 / 0.9 | 0.2 / 0.6 | 99 % / 98 % |
| 3 | engine drifts 0.3 % | 76 % | 0 % | 0 % | 24 % | 0 % | 8.0 / 27 | 5.5 / 20 | 76 % | 0.2 / 0.7 | 0.2 / 0.5 | 99 % / 100 % |
| 3 | control: turn 1°/s | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 3 | control: turn 3°/s | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 3 | control: climb 5 m/s | 100 % | 0 % | 0 % | 0 % | 0 % | 14 / 31 | 8.1 / 25 | 81 % | 0.2 / 0.6 | 0.3 / 0.9 | 100 % / 100 % |
| 3 | control: clocks 2–20 s off | 0 % | 0 % | 0 % | 100 % | 0 % | 445 / 445 | 25 / 25 | 100 % | 0.4 / 0.4 | 19 / 19 | 0 % / 0 % |
| 3 | control: microphones in line | 1 % | 79 % | 20 % | 0 % | 0 % | 9.4 / 42 | 4.3 / 18 | 66 % | 0.2 / 0.6 | 0.3 / 0.9 | 99 % / 100 % |
| 3 | control: one microphone hears another aircraft | 1 % | 0 % | 0 % | 99 % | 1 % | 1682 / 1682 | 1380 / 1380 | 100 % | 2.1 / 2.1 | 17 / 17 | 0 % / 0 % |
| 3 | control: two aircraft, each microphone follows the nearer | 15 % | 0 % | 0 % | 85 % | 0 % | 9.3 / 1025 | 6.7 / 1105 | 84 % | 0.3 / 26 | 0.3 / 95 | 65 % / 65 % |
| 3 | ordinary, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 7.6 / 20 | 4.6 / 17 | 76 % | 0.2 / 0.5 | 0.1 / 0.4 | 100 % / 100 % |
| 3 | clean, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 1.5 / 6.5 | 0.8 / 3.2 | 82 % | 0.0 / 0.1 | 0.0 / 0.1 | 100 % / 100 % |
| 3 | noisy curves, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 10 / 34 | 5.7 / 19 | 80 % | 0.2 / 0.5 | 0.2 / 0.5 | 100 % / 100 % |
| 3 | few harmonics, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 9.4 / 27 | 5.0 / 19 | 85 % | 0.2 / 0.4 | 0.1 / 0.4 | 100 % / 100 % |
| 3 | clocks 0 ms, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 8.1 / 23 | 5.1 / 19 | 82 % | 0.2 / 0.5 | 0.1 / 0.4 | 100 % / 100 % |
| 3 | clocks 50 ms, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 7.7 / 24 | 4.3 / 14 | 83 % | 0.2 / 0.5 | 0.2 / 0.4 | 100 % / 100 % |
| 3 | clocks 100 ms, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 9.3 / 23 | 4.5 / 18 | 79 % | 0.2 / 0.5 | 0.1 / 0.3 | 100 % / 100 % |
| 3 | microphones 15 m off, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 26 / 63 | 11 / 46 | 79 % | 0.4 / 0.9 | 0.5 / 1.6 | 78 % / 88 % |
| 3 | wind 8 m/s, sound 5 m/s off, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 11 / 30 | 6.7 / 24 | 83 % | 0.3 / 0.9 | 0.1 / 0.4 | 100 % / 97 % |
| 3 | engine drifts 0.3 %, with arrival times | 84 % | 0 % | 0 % | 16 % | 0 % | 8.3 / 21 | 4.5 / 15 | 79 % | 0.2 / 0.6 | 0.1 / 0.4 | 100 % / 100 % |
| 3 | control: turn 1°/s, with arrival times | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 3 | control: turn 3°/s, with arrival times | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 3 | control: climb 5 m/s, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 14 / 33 | 7.7 / 27 | 81 % | 0.2 / 0.6 | 0.3 / 0.8 | 100 % / 100 % |
| 3 | control: clocks 2–20 s off, with arrival times | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 3 | control: microphones in line, with arrival times | 0 % | 82 % | 18 % | 0 % | 0 % | 9.3 / 36 | 3.1 / 17 | 63 % | 0.2 / 0.6 | 0.2 / 0.7 | 100 % / 100 % |
| 3 | control: one microphone hears another aircraft, with arrival times | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 2 | ordinary | 0 % | 73 % | 27 % | 0 % | 0 % | 12 / 46 | 7.4 / 24 | 64 % | 0.3 / 0.7 | 0.2 / 0.9 | 100 % / 100 % |
| 2 | clean | 0 % | 82 % | 17 % | 0 % | 0 % | 2.5 / 17 | 1.3 / 4.6 | 71 % | 0.0 / 0.1 | 0.0 / 0.2 | 100 % / 100 % |
| 2 | noisy curves | 0 % | 77 % | 22 % | 0 % | 0 % | 18 / 67 | 10 / 29 | 60 % | 0.3 / 0.8 | 0.3 / 1.3 | 99 % / 99 % |
| 2 | few harmonics | 0 % | 73 % | 27 % | 0 % | 0 % | 13 / 52 | 6.0 / 20 | 62 % | 0.2 / 0.7 | 0.3 / 0.8 | 100 % / 100 % |
| 2 | clocks 0 ms | 0 % | 76 % | 24 % | 0 % | 0 % | 15 / 53 | 6.3 / 24 | 61 % | 0.2 / 0.6 | 0.3 / 0.9 | 100 % / 100 % |
| 2 | clocks 50 ms | 0 % | 82 % | 18 % | 0 % | 0 % | 15 / 51 | 6.6 / 27 | 62 % | 0.3 / 0.7 | 0.3 / 0.9 | 100 % / 100 % |
| 2 | clocks 100 ms | 0 % | 72 % | 27 % | 0 % | 0 % | 17 / 57 | 5.6 / 22 | 66 % | 0.2 / 0.6 | 0.3 / 1.4 | 100 % / 100 % |
| 2 | microphones 15 m off | 1 % | 79 % | 20 % | 0 % | 1 % | 35 / 106 | 11 / 66 | 65 % | 0.3 / 0.6 | 0.9 / 3.0 | 92 % / 96 % |
| 2 | wind 8 m/s, sound 5 m/s off | 0 % | 79 % | 21 % | 0 % | 1 % | 21 / 74 | 9.8 / 37 | 65 % | 0.6 / 1.5 | 0.5 / 1.5 | 97 % / 96 % |
| 2 | engine drifts 0.3 % | 0 % | 53 % | 20 % | 28 % | 0 % | 13 / 47 | 5.6 / 26 | 64 % | 0.4 / 0.9 | 0.3 / 0.9 | 98 % / 100 % |
| 2 | control: turn 1°/s | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 2 | control: turn 3°/s | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 2 | control: climb 5 m/s | 0 % | 78 % | 22 % | 0 % | 0 % | 58 / 185 | 26 / 96 | 67 % | 0.3 / 0.7 | 0.4 / 2.0 | 99 % / 91 % |
| 2 | control: clocks 2–20 s off | 0 % | 40 % | 2 % | 58 % | 15 % | 357 / 1057 | 96 / 656 | 82 % | 0.3 / 1.0 | 31 / 160 | 6 % / 34 % |
| 2 | control: one microphone hears another aircraft | 0 % | 2 % | 0 % | 98 % | 1 % | 598 / 732 | 404 / 1120 | 75 % | 1.0 / 1.6 | 143 / 151 | 0 % / 0 % |
| 2 | control: two aircraft, each microphone follows the nearer | 0 % | 17 % | 4 % | 79 % | 0 % | 167 / 1276 | 17 / 527 | 55 % | 0.6 / 27 | 1.9 / 75 | 50 % / 62 % |
| 2 | ordinary, with arrival times | 0 % | 77 % | 23 % | 0 % | 0 % | 12 / 41 | 6.3 / 23 | 65 % | 0.3 / 0.7 | 0.3 / 0.8 | 100 % / 99 % |
| 2 | clean, with arrival times | 0 % | 80 % | 20 % | 0 % | 0 % | 3.2 / 23 | 1.2 / 4.7 | 69 % | 0.0 / 0.1 | 0.0 / 0.2 | 100 % / 100 % |
| 2 | noisy curves, with arrival times | 0 % | 79 % | 20 % | 0 % | 0 % | 16 / 57 | 8.8 / 36 | 70 % | 0.3 / 0.7 | 0.3 / 1.0 | 98 % / 98 % |
| 2 | few harmonics, with arrival times | 1 % | 77 % | 22 % | 0 % | 0 % | 14 / 47 | 7.9 / 27 | 62 % | 0.3 / 0.7 | 0.3 / 1.0 | 100 % / 100 % |
| 2 | clocks 0 ms, with arrival times | 0 % | 80 % | 20 % | 0 % | 0 % | 14 / 43 | 5.9 / 22 | 64 % | 0.2 / 0.6 | 0.2 / 0.8 | 100 % / 100 % |
| 2 | clocks 50 ms, with arrival times | 0 % | 78 % | 21 % | 0 % | 0 % | 14 / 54 | 6.7 / 25 | 64 % | 0.3 / 0.7 | 0.3 / 0.9 | 100 % / 100 % |
| 2 | clocks 100 ms, with arrival times | 0 % | 81 % | 19 % | 0 % | 0 % | 13 / 54 | 5.4 / 20 | 64 % | 0.3 / 0.7 | 0.3 / 1.0 | 100 % / 100 % |
| 2 | microphones 15 m off, with arrival times | 0 % | 82 % | 18 % | 0 % | 0 % | 33 / 94 | 13 / 65 | 60 % | 0.3 / 0.7 | 1.0 / 3.2 | 90 % / 96 % |
| 2 | wind 8 m/s, sound 5 m/s off, with arrival times | 0 % | 80 % | 20 % | 0 % | 0 % | 23 / 81 | 12 / 46 | 62 % | 0.6 / 1.7 | 0.4 / 1.5 | 99 % / 96 % |
| 2 | engine drifts 0.3 %, with arrival times | 1 % | 64 % | 16 % | 20 % | 0 % | 17 / 53 | 6.7 / 30 | 68 % | 0.3 / 0.9 | 0.3 / 0.8 | 100 % / 99 % |
| 2 | control: turn 1°/s, with arrival times | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 2 | control: turn 3°/s, with arrival times | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 2 | control: climb 5 m/s, with arrival times | 0 % | 74 % | 25 % | 0 % | 0 % | 58 / 170 | 33 / 89 | 65 % | 0.3 / 0.7 | 0.3 / 1.5 | 98 % / 87 % |
| 2 | control: clocks 2–20 s off, with arrival times | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 2 | control: one microphone hears another aircraft, with arrival times | 0 % | 2 % | 0 % | 98 % | 1 % | 1184 / 1677 | 166 / 1388 | 75 % | 0.3 / 2.5 | 77 / 90 | 0 % / 0 % |

## Trick cases

- **Turns** of 1°/s and 3°/s, all refused.
- **Climb** of 5 m/s: placed correctly, with the climb as one of the unknowns.
- **Clocks 2–20 s apart**: with arrival times, all refused. With three microphones and no arrival times, 1 of 250 was
  answered, and it left out the truth (4 of 250 in the first set, also all wrong). With two it fails, as said above.
- **Microphones in a line**: both sides are returned, or the region is too wide. 1 % got a single answer.
- **One microphone hears another aircraft** than the rest: three microphones answered 1 % wrongly without arrival times and
  refused all with them. Two answered 2 %, none holding the truth, even with arrival times. Two curves sometimes just happen
  to fit one flight.
- **Two aircraft, each microphone following whichever is nearer**: mostly refused. Three microphones answered 15 % and two
  17 %. Under 0.5 % were wrong about both aircraft. Nothing in the
  answer says that a second aircraft was there. Both tones mixed in one sound and traced by the real tracker is untested.
- **Places 15 m off**: with three microphones the region holds the truth in 78 % of passes instead of 90 %, because the solver
  expects 10 m.

So the demand "never a confident wrong track" was met by three microphones **with** arrival times in these controls, nearly
met by three without, and not met by two.

## When the height can't be told

From 1,000 further ordinary passes for each number of microphones, without arrival times (seed 12):

| Mics | Pass | Passes | Answered | Height given, of those | Height error % (50/90 %), given | Height error % (50/90 %), all answered |
|---|---|---|---|---|---|---|
| 3 | passes within 1 height | 402 | 100 % | 100 % | 0.4 / 1.1 | 0.4 / 1.1 |
| 3 | 1–2 heights aside | 247 | 100 % | 100 % | 0.6 / 2.2 | 0.6 / 2.2 |
| 3 | 2–4 heights aside | 225 | 100 % | 72 % | 1.7 / 4.8 | 2.3 / 6.6 |
| 3 | over 4 heights aside | 126 | 100 % | 6 % | 6.5 / 8.7 | 10.0 / 33 |
| 3 | track within 15° of the first two microphones' line | 172 | 100 % | 80 % | 0.7 / 2.8 | 0.9 / 6.4 |
| 3 | 15–45° | 332 | 100 % | 79 % | 0.6 / 2.2 | 0.7 / 8.3 |
| 3 | 45–90° | 496 | 100 % | 84 % | 0.6 / 2.8 | 0.8 / 5.7 |
| 2 | passes within 1 height | 407 | 78 % | 97 % | 0.7 / 2.1 | 0.7 / 2.2 |
| 2 | 1–2 heights aside | 252 | 73 % | 84 % | 0.7 / 3.9 | 0.9 / 4.8 |
| 2 | 2–4 heights aside | 210 | 84 % | 26 % | 1.5 / 7.1 | 6.1 / 27 |
| 2 | over 4 heights aside | 131 | 77 % | 1 % | 4.9 / 4.9 | 15 / 63 |
| 2 | track within 15° of the first two microphones' line | 167 | 10 % | 44 % | 1.0 / 8.9 | 6.5 / 72 |
| 2 | 15–45° | 317 | 78 % | 49 % | 0.8 / 2.8 | 2.3 / 37 |
| 2 | 45–90° | 516 | 100 % | 73 % | 0.7 / 2.8 | 1.1 / 11 |

- **Far to the side.** Sound tells the distance to the aircraft, and far aside the distance hardly depends on the height.
  Beyond about four heights aside the height is unknown, with two microphones or three.
- **Along the line of two microphones.** Both then hear the same thing a little apart in time, so only the distance to the
  track shows and not the angle: 90 % of passes within 15° of that line are "can't tell".

## Through the app's own note tracker

The curves above are drawn, not heard. So `sim` also rendered the sound at three microphones (engine note with five
harmonics, ground echo, background noise), and the app's tracker traced it. Of 40 passes (seed 13), 37 were placed: half
within 2 m, all within 19 m, heights within 12 m. Three were refused: two whose flight was right and one that was 859 m off.
With seed 3, before the fixes, 39 of 40 were placed, all within 21 m. This is the easy case:
still air, exact places and clocks, a loud aircraft and a steady engine.

## Not known

- Anything about real recordings: phone clocks, wind gusts, engines that change power, towns between the microphones.
- Propeller aircraft only. Jets have no steady note to trace.
- Whether arrival times can be measured between phones a kilometre apart.
- Matching the harmonics between recordings was only tried on the rendered sound; the drawn curves assume it is right.

## Earlier work

No open-source solver for several microphones was found in two searches, so this one is new code; the first fits reuse this
repository's own curve fit. Related papers, found but not read in full:
[speed and height from Doppler-shifted sound](https://arxiv.org/pdf/2611.12033),
[aircraft states from the Doppler effect](https://upcommons.upc.edu/entities/publication/9ae18a41-e532-4d46-95ea-581283c44d9e),
[PubMed 27106332](https://www.pubmed.gov/27106332/), [Oxford, IPSN 2014](https://www.cs.ox.ac.uk/files/7238/ipsn2014.pdf).

## Run it again

```bash
cargo run --release -p dp-core --example plane_from_mics -- 250 11         # the big table, about 15 minutes on 4 cores
cargo run --release -p dp-core --example plane_from_mics -- 1000 12 height # when the height can be told
cargo run --release -p dp-core --example plane_from_mics_audio -- 40 13    # through the note tracker
cargo test --release -p dp-core --test plane_from_mics
```
