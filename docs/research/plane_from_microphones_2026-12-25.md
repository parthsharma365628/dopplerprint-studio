# Finding the plane from two or three microphones, 25 December 2026

FEAT-20261225-07, Phase 0. The question: can two or three recordings of one flyover, from known places with matching
clocks, give the aircraft's track and height **without any flight data**? This was tried on made-up passes only. No real
recording was used, and nothing in the app uses it.

## Answer

- **Three microphones: yes, on simulated passes.** Under ordinary conditions all 250 passes were placed, half of them within
  10 m and nine in ten within 25 m, with speed within 1 m/s and heading within 1°. A height was given for 80 % of them, half
  within 5 m and nine in ten within 19 m.
- **Two microphones: only up to a mirror image.** The same pass on the other side of the line through both fits equally
  well. Speed and height are the same on both sides, the place and heading are not. The solver returns both.
- **Two microphones also can't check their own clocks.** With clocks 2–20 s apart, 38 % of passes still got an answer and
  about nine in ten of those left out the truth. So the solver refuses two recordings unless they come with arrival times,
  or the caller vouches for the clocks (`Trust::clocks_checked`).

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

Thresholds were tuned on seed 1. The numbers below are from seed 7, looked at once: 250 passes per row, 15,500 in all.

- **Place, height, speed and heading** are errors, median and 90th percentile, of answered passes. With several alternatives
  the nearest one counts, so for two microphones this is the error *once something else settles the side*.
- **Wrong**: every returned flight is over 500 m off and its own 90 % region leaves out the truth.
- **Height given**: the 90 % interval is within ±30 %. Otherwise the height counts as unknown.
- The last column should be at least 90 %. It is mostly near 100 %, so the regions are wider than they need to be.

| Mics | Condition | One answer | Several | Too wide | Misfit | Wrong | Place m (50/90 %) | Height m (50/90 %) | Height given | Speed m/s (50/90 %) | Heading ° (50/90 %) | Truth in 90 % place / height |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 3 | ordinary | 100 % | 0 % | 0 % | 0 % | 0 % | 9.7 / 25 | 5.4 / 19 | 80 % | 0.2 / 0.6 | 0.2 / 0.5 | 100 % / 100 % |
| 3 | clean | 100 % | 0 % | 0 % | 0 % | 0 % | 1.5 / 7.2 | 1.0 / 3.3 | 77 % | 0.0 / 0.1 | 0.0 / 0.1 | 100 % / 100 % |
| 3 | noisy curves | 100 % | 0 % | 0 % | 0 % | 0 % | 12 / 34 | 5.8 / 26 | 82 % | 0.2 / 0.4 | 0.2 / 0.5 | 100 % / 100 % |
| 3 | few harmonics | 100 % | 0 % | 0 % | 0 % | 0 % | 9.2 / 29 | 5.5 / 22 | 82 % | 0.2 / 0.4 | 0.2 / 0.4 | 100 % / 100 % |
| 3 | clocks 0 ms | 100 % | 0 % | 0 % | 0 % | 0 % | 8.6 / 23 | 4.8 / 16 | 77 % | 0.2 / 0.5 | 0.2 / 0.5 | 100 % / 100 % |
| 3 | clocks 50 ms | 100 % | 0 % | 0 % | 0 % | 0 % | 10 / 28 | 5.1 / 15 | 77 % | 0.2 / 0.6 | 0.2 / 0.5 | 100 % / 100 % |
| 3 | clocks 100 ms | 100 % | 0 % | 0 % | 0 % | 0 % | 9.2 / 26 | 5.4 / 19 | 79 % | 0.2 / 0.6 | 0.3 / 0.7 | 100 % / 100 % |
| 3 | microphones 15 m off | 100 % | 0 % | 0 % | 0 % | 0 % | 23 / 63 | 13 / 45 | 84 % | 0.4 / 0.9 | 0.6 / 1.6 | 82 % / 91 % |
| 3 | wind 8 m/s, sound 5 m/s off | 100 % | 0 % | 0 % | 0 % | 0 % | 15 / 42 | 7.4 / 26 | 85 % | 0.4 / 1.0 | 0.2 / 0.6 | 99 % / 98 % |
| 3 | engine drifts 0.3 % | 83 % | 0 % | 0 % | 17 % | 0 % | 8.8 / 27 | 5.3 / 19 | 81 % | 0.3 / 0.7 | 0.2 / 0.5 | 100 % / 99 % |
| 3 | control: turn 1°/s | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 3 | control: turn 3°/s | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 3 | control: climb 5 m/s | 100 % | 0 % | 0 % | 0 % | 0 % | 13 / 31 | 6.6 / 25 | 82 % | 0.2 / 0.6 | 0.3 / 0.8 | 100 % / 99 % |
| 3 | control: clocks 2–20 s off | 2 % | 0 % | 0 % | 98 % | 0 % | 490 / 763 | 56 / 66 | 80 % | 3.0 / 4.4 | 71 / 178 | 0 % / 40 % |
| 3 | control: microphones in line | 0 % | 74 % | 26 % | 0 % | 0 % | 11 / 39 | 3.1 / 16 | 70 % | 0.2 / 0.7 | 0.3 / 0.6 | 100 % / 100 % |
| 3 | control: two aircraft | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 3 | ordinary, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 7.3 / 24 | 3.6 / 12 | 84 % | 0.2 / 0.4 | 0.1 / 0.3 | 100 % / 100 % |
| 3 | clean, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 1.3 / 6.6 | 0.7 / 3.2 | 83 % | 0.0 / 0.1 | 0.0 / 0.0 | 100 % / 100 % |
| 3 | noisy curves, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 11 / 34 | 7.2 / 27 | 83 % | 0.2 / 0.5 | 0.2 / 0.5 | 100 % / 99 % |
| 3 | few harmonics, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 9.2 / 26 | 4.9 / 15 | 79 % | 0.2 / 0.4 | 0.1 / 0.3 | 100 % / 100 % |
| 3 | clocks 0 ms, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 7.4 / 22 | 4.0 / 14 | 82 % | 0.2 / 0.4 | 0.2 / 0.4 | 100 % / 100 % |
| 3 | clocks 50 ms, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 7.8 / 21 | 4.0 / 17 | 79 % | 0.2 / 0.5 | 0.1 / 0.4 | 100 % / 100 % |
| 3 | clocks 100 ms, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 9.0 / 23 | 5.4 / 16 | 81 % | 0.2 / 0.5 | 0.1 / 0.4 | 100 % / 100 % |
| 3 | microphones 15 m off, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 28 / 66 | 14 / 49 | 78 % | 0.4 / 1.0 | 0.6 / 1.5 | 76 % / 88 % |
| 3 | wind 8 m/s, sound 5 m/s off, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 12 / 37 | 6.9 / 25 | 77 % | 0.4 / 1.1 | 0.2 / 0.5 | 99 % / 98 % |
| 3 | engine drifts 0.3 %, with arrival times | 82 % | 0 % | 0 % | 18 % | 0 % | 8.8 / 23 | 5.2 / 20 | 76 % | 0.2 / 0.6 | 0.2 / 0.4 | 100 % / 100 % |
| 3 | control: turn 1°/s, with arrival times | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 3 | control: turn 3°/s, with arrival times | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 3 | control: climb 5 m/s, with arrival times | 100 % | 0 % | 0 % | 0 % | 0 % | 12 / 28 | 6.7 / 19 | 76 % | 0.2 / 0.6 | 0.3 / 0.8 | 100 % / 99 % |
| 3 | control: clocks 2–20 s off, with arrival times | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 3 | control: microphones in line, with arrival times | 0 % | 74 % | 26 % | 0 % | 0 % | 11 / 46 | 4.9 / 22 | 63 % | 0.2 / 0.5 | 0.2 / 0.8 | 100 % / 100 % |
| 3 | control: two aircraft, with arrival times | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 2 | ordinary | 0 % | 79 % | 21 % | 0 % | 0 % | 15 / 49 | 5.4 / 23 | 66 % | 0.3 / 0.7 | 0.3 / 1.2 | 99 % / 99 % |
| 2 | clean | 0 % | 77 % | 22 % | 0 % | 0 % | 2.2 / 19 | 1.0 / 5.0 | 69 % | 0.0 / 0.1 | 0.0 / 0.2 | 100 % / 100 % |
| 2 | noisy curves | 0 % | 82 % | 18 % | 0 % | 0 % | 14 / 63 | 9.2 / 41 | 63 % | 0.2 / 0.6 | 0.3 / 0.9 | 100 % / 99 % |
| 2 | few harmonics | 0 % | 74 % | 26 % | 0 % | 0 % | 17 / 53 | 8.1 / 29 | 66 % | 0.3 / 0.6 | 0.3 / 0.9 | 100 % / 100 % |
| 2 | clocks 0 ms | 0 % | 78 % | 21 % | 0 % | 0 % | 13 / 47 | 6.5 / 20 | 64 % | 0.2 / 0.8 | 0.2 / 0.9 | 100 % / 99 % |
| 2 | clocks 50 ms | 0 % | 79 % | 21 % | 0 % | 0 % | 14 / 59 | 7.4 / 26 | 66 % | 0.3 / 0.8 | 0.3 / 1.2 | 99 % / 98 % |
| 2 | clocks 100 ms | 0 % | 79 % | 21 % | 0 % | 0 % | 15 / 51 | 6.8 / 25 | 66 % | 0.3 / 0.6 | 0.4 / 1.2 | 100 % / 100 % |
| 2 | microphones 15 m off | 0 % | 76 % | 24 % | 0 % | 0 % | 29 / 98 | 11 / 57 | 63 % | 0.3 / 0.7 | 0.8 / 2.8 | 94 % / 96 % |
| 2 | wind 8 m/s, sound 5 m/s off | 0 % | 80 % | 20 % | 0 % | 0 % | 25 / 88 | 13 / 46 | 63 % | 0.7 / 1.7 | 0.5 / 1.9 | 98 % / 94 % |
| 2 | engine drifts 0.3 % | 0 % | 58 % | 18 % | 24 % | 0 % | 15 / 62 | 7.1 / 32 | 69 % | 0.3 / 0.9 | 0.3 / 1.3 | 99 % / 98 % |
| 2 | control: turn 1°/s | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 2 | control: turn 3°/s | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 2 | control: climb 5 m/s | 0 % | 76 % | 24 % | 0 % | 0 % | 55 / 136 | 24 / 77 | 67 % | 0.3 / 0.7 | 0.4 / 1.9 | 99 % / 92 % |
| 2 | control: clocks 2–20 s off | 0 % | 38 % | 0 % | 62 % | 13 % | 249 / 981 | 106 / 626 | 82 % | 0.3 / 1.2 | 31 / 162 | 8 % / 29 % |
| 2 | control: two aircraft | 0 % | 2 % | 1 % | 97 % | 2 % | 603 / 1601 | 133 / 681 | 100 % | 0.8 / 1.4 | 32 / 177 | 0 % / 0 % |
| 2 | ordinary, with arrival times | 0 % | 81 % | 18 % | 0 % | 0 % | 13 / 43 | 6.5 / 22 | 70 % | 0.2 / 0.6 | 0.2 / 0.8 | 100 % / 100 % |
| 2 | clean, with arrival times | 0 % | 78 % | 21 % | 0 % | 0 % | 2.2 / 15 | 1.2 / 3.9 | 67 % | 0.0 / 0.1 | 0.0 / 0.2 | 100 % / 100 % |
| 2 | noisy curves, with arrival times | 0 % | 77 % | 23 % | 0 % | 0 % | 17 / 64 | 6.4 / 38 | 63 % | 0.3 / 0.8 | 0.3 / 1.0 | 99 % / 99 % |
| 2 | few harmonics, with arrival times | 0 % | 77 % | 23 % | 0 % | 0 % | 13 / 46 | 9.1 / 30 | 67 % | 0.3 / 0.7 | 0.2 / 0.8 | 100 % / 100 % |
| 2 | clocks 0 ms, with arrival times | 0 % | 76 % | 24 % | 0 % | 0 % | 15 / 51 | 5.4 / 20 | 63 % | 0.2 / 0.7 | 0.3 / 1.1 | 100 % / 100 % |
| 2 | clocks 50 ms, with arrival times | 0 % | 78 % | 22 % | 0 % | 0 % | 15 / 56 | 7.2 / 21 | 66 % | 0.3 / 0.7 | 0.3 / 0.9 | 99 % / 100 % |
| 2 | clocks 100 ms, with arrival times | 0 % | 78 % | 21 % | 0 % | 0 % | 14 / 44 | 6.0 / 23 | 65 % | 0.3 / 0.7 | 0.3 / 0.9 | 100 % / 99 % |
| 2 | microphones 15 m off, with arrival times | 1 % | 72 % | 27 % | 0 % | 0 % | 33 / 119 | 12 / 88 | 63 % | 0.3 / 0.8 | 1.0 / 4.3 | 87 % / 95 % |
| 2 | wind 8 m/s, sound 5 m/s off, with arrival times | 0 % | 78 % | 22 % | 0 % | 0 % | 28 / 87 | 12 / 43 | 66 % | 0.7 / 1.6 | 0.4 / 1.4 | 97 % / 96 % |
| 2 | engine drifts 0.3 %, with arrival times | 0 % | 58 % | 17 % | 25 % | 0 % | 13 / 54 | 6.9 / 21 | 68 % | 0.3 / 0.9 | 0.3 / 0.8 | 100 % / 100 % |
| 2 | control: turn 1°/s, with arrival times | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 2 | control: turn 3°/s, with arrival times | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 2 | control: climb 5 m/s, with arrival times | 0 % | 76 % | 24 % | 0 % | 0 % | 65 / 169 | 27 / 106 | 62 % | 0.3 / 0.7 | 0.3 / 1.4 | 99 % / 88 % |
| 2 | control: clocks 2–20 s off, with arrival times | 0 % | 0 % | 0 % | 100 % | 0 % | – / – | – / – | – | – / – | – / – | – / – |
| 2 | control: two aircraft, with arrival times | 0 % | 2 % | 0 % | 98 % | 2 % | 2348 / 2382 | 720 / 754 | 75 % | 0.9 / 2.7 | 174 / 176 | 0 % / 0 % |

## Trick cases

- **Turns** of 1°/s and 3°/s, all refused.
- **Climb** of 5 m/s: placed correctly, with the climb as one of the unknowns.
- **Clocks 2–20 s apart**: with arrival times, all refused. With three microphones and no arrival times, about 2 % were
  answered, and **none of those answers held the truth**. With two it fails, as said above.
- **Microphones in a line**: never one answer; both sides are returned, or the region is too wide.
- **Two aircraft**, each heard by a different microphone: three microphones refused all. Two answered 2 % wrongly, even
  with arrival times. Two curves sometimes just happen to fit one flight.
- **Places 15 m off**: the region holds the truth in 76–82 % of passes instead of 90 %, because the solver expects 10 m.

So the demand "never a confident wrong track" is met by three microphones **with** arrival times, nearly met by three
without, and not met by two.

## When the height can't be told

From 1,000 further ordinary passes for each number of microphones, without arrival times (seed 8):

| Mics | Pass | Passes | Answered | Height given, of those | Height error % (50/90 %), given | Height error % (50/90 %), all answered |
|---|---|---|---|---|---|---|
| 3 | passes within 1 height | 407 | 100 % | 100 % | 0.4 / 1.2 | 0.4 / 1.2 |
| 3 | 1–2 heights aside | 233 | 100 % | 100 % | 0.6 / 2.4 | 0.6 / 2.4 |
| 3 | 2–4 heights aside | 214 | 100 % | 71 % | 1.5 / 5.8 | 2.1 / 7.9 |
| 3 | over 4 heights aside | 146 | 100 % | 6 % | 1.7 / 5.0 | 9.3 / 45 |
| 3 | track within 15° of the first two microphones' line | 141 | 100 % | 83 % | 0.4 / 1.7 | 0.5 / 8.5 |
| 3 | 15–45° | 389 | 100 % | 80 % | 0.6 / 3.0 | 0.8 / 9.6 |
| 3 | 45–90° | 470 | 100 % | 79 % | 0.5 / 3.1 | 0.7 / 7.2 |
| 2 | passes within 1 height | 398 | 80 % | 99 % | 0.6 / 2.3 | 0.6 / 2.3 |
| 2 | 1–2 heights aside | 261 | 76 % | 73 % | 0.8 / 3.1 | 1.2 / 5.8 |
| 2 | 2–4 heights aside | 203 | 75 % | 36 % | 2.0 / 5.2 | 3.8 / 16 |
| 2 | over 4 heights aside | 138 | 81 % | 3 % | 1.0 / 3.2 | 17 / 69 |
| 2 | track within 15° of the first two microphones' line | 164 | 7 % | 27 % | 0.1 / 0.3 | 1.0 / 31 |
| 2 | 15–45° | 321 | 80 % | 49 % | 0.7 / 2.9 | 2.3 / 34 |
| 2 | 45–90° | 515 | 100 % | 76 % | 0.8 / 3.4 | 1.1 / 9.1 |

- **Far to the side.** Sound tells the distance to the aircraft, and far aside the distance hardly depends on the height.
  Beyond about four heights aside the height is unknown, with two microphones or three.
- **Along the line of two microphones.** Both then hear the same thing a little apart in time, so only the distance to the
  track shows and not the angle: 93 % of passes within 15° of that line are "can't tell".

## Through the app's own note tracker

The curves above are drawn, not heard. So `sim` also rendered the sound at three microphones (engine note with five
harmonics, ground echo, background noise), and the app's tracker traced it. Of 40 passes (seed 3), 39 were placed: half
within 3 m, all within 21 m, heights within 26 m. One was refused although its flight was right. This is the easy case:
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
cargo run --release -p dp-core --example plane_from_mics -- 250 7          # the big table, about 15 minutes on 4 cores
cargo run --release -p dp-core --example plane_from_mics -- 1000 8 height  # when the height can be told
cargo run --release -p dp-core --example plane_from_mics_audio -- 40 3     # through the note tracker
cargo test --release -p dp-core --test plane_from_mics
```
