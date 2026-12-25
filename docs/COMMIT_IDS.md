# Old and new commit ids

On 2026-12-25 the owner was added as co-author to the 204 earlier commits that Claude had made without that line. No file
changed, but every commit since the fork (`c271b82`) got a new id. BUGS.md, NEW-FEATURES.md, the research notes, pull
requests and commit messages from before then quote the old ids. Find the new one here, newest first. Commits of the
original project keep their ids.

A clone from before then needs a fresh start: clone again, or `git fetch origin` and `git reset --hard origin/main` when
it holds no work of its own. Don't merge an old branch into `main`: that would bring the old commits back.

| Old | New | Commit |
|---|---|---|
| `b6a7af4` | `8830385` | Merge pull request #36 from parthsharma365628/claude/project-thread-tnasay |
| `126022d` | `9e74234` | Merge main |
| `bd439c5` | `7da09c6` | BUGS: 96 resolved |
| `0f4a2fd` | `88d58e9` | Page: the circle on the map is the one the engine searches (bug 96) |
| `b2c8888` | `56be461` | WEB.md: a claimed box |
| `fc120ac` | `10095fd` | Merge pull request #35 from parthsharma365628/claude/project-thread-fnc7w9 |
| `88459b6` | `cbebb63` | Claimed place: numbers with smoothed paths, corrected; bug 95 resolved |
| `39dc9b0` | `99a58fb` | Claimed place: refuse an endless or enormous radius (bug 95) |
| `4cfb210` | `fc66e4a` | Merge remote-tracking branch 'origin/main' into claude/project-thread-fnc7w9 Co-authored-by: parthsharma365628 <77784457+parthsharma365628@users.noreply.github.com> |
| `28d0a4f` | `b23ba15` | BUGS.md: whole-country search with turning tones measured |
| `b0259e7` | `e5762b1` | Merge pull request #34 from parthsharma365628/claude/project-thread-12bhq5 |
| `b3493bf` | `a8b7b31` | Stored flights are checked with the parser that stores them (bug 97) |
| `2d8a0ce` | `aba51ee` | Merge pull request #33 from parthsharma365628/claude/project-thread-tnasay |
| `b5a6986` | `20bcec4` | Merge main: bugs 88 to 90 and 94 |
| `7911c1e` | `b1f3170` | BUGS: 93 resolved |
| `70b0c36` | `70d838e` | Page: hide an ended look (bug 93), draw the searched circle for every way of writing a place |
| `105f539` | `aa2afe0` | Merge pull request #32 from parthsharma365628/claude/project-thread-fnc7w9 |
| `e2ad870` | `8cee31a` | BUGS.md: correct three times |
| `e971def` | `6bcde15` | BUGS.md: 91 and 92 resolved; poorly fitting tones measured |
| `1d90741` | `f28ce1a` | Claimed place: may lie anywhere, a box counts as a box, and its name is looked up once (bugs 91, 92) |
| `6ac0325` | `9fd1d55` | Merge pull request #31 from parthsharma365628/claude/project-thread-12bhq5 |
| `caac5a4` | `2d56f6c` | Stored flights must hold positions; at most 30 MB unpacked (bug 94) |
| `13dd2c1` | `9071f6f` | Merge main; keep both sides of BUGS.md |
| `49e99b2` | `be8c3ac` | Merge pull request #30 from parthsharma365628/claude/project-thread-tnasay |
| `3880653` | `602e36a` | BUGS: 87 resolved |
| `b52da55` | `c06b228` | Windows page check: say what failed |
| `2102ee3` | `8f89e6c` | Is a plane coming?: no contradiction beside a plane being recorded (bug 87) |
| `2e1c686` | `56ea55c` | Merge remote-tracking branch 'origin/main' into claude/project-thread-tnasay |
| `99fc1fb` | `eeb0ede` | NEW-FEATURES: the claim check is on the page |
| `e876b5b` | `5e7cb30` | Locate: check where someone says a recording was made (FEAT-20261225-04) |
| `49c3db6` | `80ee821` | Merge branch 'claude/project-thread-fnc7w9' of https://github.com/parthsharma365628/dopplerprint-studio into claude/project-thread-tnasay |
| `d0438cc` | `0942d0e` | Mark bugs 88 to 90 resolved; second engine measured on smoothed paths |
| `a46524e` | `5d1d280` | Second engine: sound is scored only at start times inside the interval (bug 90) |
| `7d77d9c` | `1c11418` | Flight logs: a few separate bad fixes are left out instead of refusing the log (bug 89) |
| `581b24a` | `b6c89ee` | Stored flights must hold a trace of that aircraft (bug 88) |
| `3183532` | `5093105` | Claim bugs 88 to 90 |
| `aa2b34c` | `430fde0` | Merge pull request #29 from parthsharma365628/claude/project-thread-fnc7w9 |
| `8fc017c` | `9f8707d` | Merge main; paths are smoothed after a flight is joined over midnight |
| `eeae78a` | `675f485` | Research note: smoothed paths on the phone clips; FEAT-04 numbers; two planes in a row checked |
| `21f88cb` | `b358254` | Smooth the jitter out of logged paths: a Kalman/RTS pass over position and velocity |
| `f17e2ac` | `6c682e7` | Merge main: flight logs and the second engine; a claim needs the standard engine's area |
| `c790da7` | `9851c1b` | Research note: engine drift on straight passes gains nothing |
| `2fbc3cc` | `051dadd` | Merge remote-tracking branch 'origin/main' into claim |
| `129d8df` | `66487ca` | Merge branch 'bugs2' into claim |
| `06a5c95` | `6399c29` | Merge remote-tracking branch 'origin/main' into work |
| `5a9789e` | `0b1d57a` | Docs: checking a claim (FEAT-04) |
| `275cdab` | `fc84fe5` | Say whether a recording fits a claimed place: consistent, doesn't fit or can't tell (FEAT-04) |
| `1019305` | `cf56e0b` | Merge pull request #27 from parthsharma365628/claude/project-thread-tnasay |
| `eaf429e` | `4ff5abb` | Is a plane coming?: keep looking while another page is open |
| `66fbcd7` | `7514b7c` | Merge main: second engine, live forecast and flight log leftovers |
| `45dfef4` | `9fdba47` | How it works: whole labels on phones |
| `c90f327` | `395ec68` | Locate: offer recording only for a new search |
| `e3db48c` | `8a10fdb` | Windows app: wait for the page in Edge, and keep a picture of it |
| `80a40cd` | `850c76e` | BUGS.md: 86 resolved |
| `386caa9` | `495cb61` | Windows app: load the page before offering a build |
| `39564b5` | `583c88f` | Ground heights: keep asking for tiles that failed (BUG-20261225-86) |
| `ff1158b` | `845943a` | Merge pull request #28 from parthsharma365628/claude/project-thread-12bhq5 |
| `5b55195` | `51a8f7c` | A second aircraft with the same address doesn't keep a flight cut at midnight (FD5) |
| `a10defd` | `5e21f09` | Merge pull request #26 from parthsharma365628/claude/project-thread-12bhq5 |
| `ba23bc5` | `55f0bfc` | Mark bugs 83 to 85 resolved |
| `daab33d` | `41cebcb` | Live forecast: ask again after a lost height or first answer, and switch source both ways (bugs 84, 85) |
| `5fe2b86` | `0fb119c` | Flight logs: runs of bad fixes are left out, good ones between them stay (bug 83) |
| `96a42c4` | `e18dd8b` | Merge remote-tracking branch 'origin/main' into claude/project-thread-12bhq5 |
| `403bbf0` | `20e2c2c` | Merge pull request #25 from parthsharma365628/claude/project-thread-12bhq5 |
| `8b19eb2` | `5700608` | Mark bugs 75 to 81 resolved |
| `29b213e` | `1d4ff64` | Stored traces are checked to the end, and a read without a lock is repeated if one appears (bug 80) |
| `3224f8c` | `a4ac2f0` | Live forecast: follow a changed place and keep a passing plane listed (bug 78) |
| `52067c4` | `2014e03` | Live forecast: height above the sea, hovering helicopters, unknown ages, the 180th meridian (bug 77) |
| `2fcee74` | `83ca1db` | Second engine: a brighter misfit doesn't hide a fit, empty pairs don't use up tries, and the start stays in range (bugs 75, 76) |
| `bf2d2b4` | `4e70b30` | Claim bugs 75 to 81 |
| `971af26` | `465a2d4` | Merge remote-tracking branch 'origin/main' into claude/project-thread-12bhq5 |
| `feaa48c` | `b0486a1` | Merge pull request #24 from parthsharma365628/claude/project-thread-12bhq5 |
| `bc92bc5` | `d4eb2fc` | Merge pull request #23 from parthsharma365628/claude/project-thread-tnasay |
| `9e36389` | `f08cef2` | Merge main: planes over high ground, flight log positions |
| `21a9601` | `4c9f565` | BUGS.md: 74 and 82 resolved |
| `92868a6` | `3f06024` | Ground heights: a river past a fault stays (BUG-20261225-82) |
| `4c6dee1` | `05b3bd4` | Plane from microphones: arrival times must check the pair in use (BUG-20261225-74) |
| `f778d58` | `753dd08` | Join flights cut at midnight UTC; say when a day isn't published yet (BUG-20261225-FD3, FD4) |
| `015abb4` | `6ba39bb` | Is a plane coming?: offer adsb.fi when adsb.lol doesn't answer; both engines on 11 clips never used before |
| `5783d15` | `6ee34b2` | Merge pull request #22 from parthsharma365628/claude/project-thread-12bhq5 |
| `0987f8a` | `40dd5f5` | Merge remote-tracking branch 'origin/main' into claude/project-thread-12bhq5 |
| `8e98fc2` | `b785543` | Flight logs: leave out impossible heights and stray positions (BUG-20261225-FD2) |
| `0b9865a` | `7877acb` | Is a plane coming?: height counts from the ground, not the sea (BUG-20261225-FD1) |
| `8824642` | `d025d6e` | Merge pull request #21 from parthsharma365628/claude/project-thread-tnasay |
| `6a7d906` | `09fcee8` | Merge main: flight log and second engine bugs |
| `7fd4be3` | `1482ee4` | BUGS.md: 60, second fix |
| `a1e6c0c` | `6c09e56` | Ground heights: only failed tiles still in view count (BUG-20261225-60) |
| `837a1df` | `6941191` | BUGS.md: 59 to 63 resolved |
| `8fe19da` | `82caf90` | Page: BUG-20261225-59 to 61 |
| `87e99ac` | `c96ea08` | Older recordings: read before like any other query (BUG-20261225-63) |
| `81112e4` | `bb45ed6` | File sizes never say 1000 kB (BUG-20261225-62) |
| `923ee16` | `6d0028e` | Merge pull request #20 from parthsharma365628/claude/project-thread-12bhq5 |
| `2d13c3b` | `c344eb3` | Stored traces are gzip: recognise them again instead of downloading them each time (bug 70) |
| `4977600` | `a112671` | Merge pull request #19 from parthsharma365628/claude/project-thread-12bhq5 |
| `866a75a` | `fea5545` | Merge main |
| `727d665` | `9172369` | Merge pull request #18 from parthsharma365628/claude/project-thread-12bhq5 |
| `272fd25` | `255d8a7` | Merge pull request #16 from parthsharma365628/claude/project-thread-tnasay |
| `f84c259` | `4cd9f83` | Merge main: planes about to pass |
| `29eb7a2` | `dcec6c9` | Advice before sharing a recording (FEAT-20261225-08) |
| `42de5af` | `4f90127` | Merge main: other searches compared across all of them, and across engines |
| `d557a53` | `cb985c0` | Merge remote-tracking branch 'origin/main' into claude/project-thread-tnasay |
| `ba59d62` | `11a4e50` | BUGS.md: 42 to 47 and 50 to 54 resolved; microphone note measured again |
| `b834940` | `bee2fe6` | Merge remote-tracking branch 'origin/main' into claude/project-thread-tnasay |
| `a45ff55` | `579a066` | Plane from microphones: BUG-20261225-50 to 54 |
| `54d2982` | `1dd0dca` | Page: BUG-20261225-42 to 47 |
| `9817416` | `edb38b0` | KML logs: pair times and places within each track; FEAT-20261225-08 deferred |
| `528ed0e` | `536a576` | Merge remote-tracking branch 'origin/main' into claude/project-thread-12bhq5 |
| `48cdb3d` | `fa19619` | Merge pull request #17 from parthsharma365628/claude/project-thread-12bhq5 |
| `2a4413a` | `baed6e0` | Bugs 64 to 73 in the ledger; the second engine measured again |
| `8a210ea` | `67c08d8` | Second engine: go on after a misfit, explain a pass only by a flight that fits it, keep to the start time given (bugs 64, 65, 69, 72) |
| `2d6e383` | `9b18ece` | Flight logs that add nothing say so; quicker look at stored traces; read-only caches can be read (bugs 70, 71, 73) |
| `c03ad1e` | `81b5d0e` | Flight logs: the 180th meridian, mixed aircraft, units and datums of heights (bugs 66 to 68) |
| `43ea8dd` | `95e3759` | Claim bugs 64 to 73 |
| `b9a48d9` | `13bc574` | Example: name the measured tuple |
| `18a700e` | `bca4951` | NEW-FEATURES.md: 02 done, not yet tried live |
| `d700df8` | `b4aeec7` | Site: say when a propeller plane is about to pass, so a recording can start in time (FEAT-20261225-02) |
| `57b3b58` | `b1de3f1` | Merge pull request #14 from parthsharma365628/claude/project-thread-12bhq5 |
| `6de76b9` | `ae284f5` | Site: flight log list fits the panel; docs |
| `d883a0f` | `ce320cf` | Merge main |
| `82b1c50` | `e3b48ac` | Merge pull request #15 from parthsharma365628/claude/project-thread-fnc7w9 |
| `d7b1887` | `f79f75e` | Merge remote-tracking branch 'origin/main' into bugs2 |
| `eee1b7b` | `3752ff4` | BUGS.md: 48, 49, 55 to 58 copied from the reviewer and resolved |
| `64b519c` | `9665b4e` | Progress: no steps back, honest long-search warning, time left kept fresh (BUG-20261225-55, 56, 57) |
| `43e8b6f` | `11e6ddd` | Closest approach is one that was heard (BUG-20261225-58) |
| `c403e51` | `81dbc9f` | Clearer messages for short, silent and small files (BUG-20261225-49) |
| `569fd52` | `8a6baff` | Refuse coordinates whose sign contradicts N or E (BUG-20261225-48) |
| `9a8ef38` | `daa193c` | Site: search your own flight log too; searching with fixed curves keeps the engine and flight data chosen |
| `752a756` | `0537ba0` | Merge main; flight data bugs 35 to 41 in the ledger; how often both engines agree |
| `4fce3fb` | `1b8806e` | Merge pull request #13 from parthsharma365628/claude/project-thread-tnasay |
| `518d5e8` | `dbaf1df` | NEW-FEATURES.md: 09 and 10 done |
| `dedc2f1` | `70e23e4` | Guided first look at the examples (FEAT-20261225-09) |
| `ac99c9e` | `9adbd2e` | My recordings: load and search the ones past the newest 200 (FEAT-20261225-10) |
| `84978c6` | `d0db6e1` | Record in the page, with the start from the clock (FEAT-20261225-03) |
| `885504d` | `7394959` | Ground height: believe 0 m only once the map is drawn (BUG-20261225-11) |
| `c158141` | `d6f5958` | Merge pull request #12 from parthsharma365628/claude/project-thread-fnc7w9 |
| `e5d7fac` | `70a0c45` | BUGS.md: 04 and 05 resolved |
| `2d27a79` | `b37f6bf` | Fit the 90% region on what locate reports: 2.3 km² for a typical flyby instead of 11.8 (BUG-20261225-04) |
| `fef909e` | `7da0f57` | Flight downloads: check each part received, wait when asked to, and count bytes honestly (BUG-20261225-41) |
| `4f39964` | `111c898` | Height offsets: no emptiness test that overlooks thin bins (BUG-20261225-40) |
| `8e4cdeb` | `d175308` | Flights near the area: check the limit and ask before reading the archive (BUG-20261225-39) |
| `302adcd` | `876331a` | Flights near the area: notice deleted, damaged and outdated files in the cache (BUG-20261225-38) |
| `cb06a56` | `4407102` | Flight archives: check that every part is there, and fall back when one is damaged (BUG-20261225-37) |
| `579e5b1` | `7b0ca0e` | Flights near the area: remember which aircraft the archive has no track of, and say so (BUG-20261225-36) |
| `4cad5c2` | `89361bf` | Flights near the area: keep to the cache limit and refuse impossible sizes (BUG-20261225-35) |
| `b4c626a` | `6b77470` | Research note on the second engine; FEAT-20261225-01 done |
| `eedb3cb` | `a2d7447` | Merge main |
| `778c587` | `d4208b7` | Merge pull request #11 from parthsharma365628/claude/project-thread-tnasay |
| `98025f3` | `1c4b61b` | NEW-FEATURES.md: FEAT-20261225-07 Phase 0 done, with the numbers |
| `8fac369` | `b2d13ad` | Find the plane from 2-3 microphones, simulated (FEAT-20261225-07 Phase 0) |
| `483a146` | `9ebefff` | Merge pull request #7 from parthsharma365628/claude/project-thread-tnasay |
| `d35ab40` | `c4f9e13` | Merge remote-tracking branch 'origin/main' into claude/project-thread-tnasay |
| `9efdff8` | `eb0eef1` | BUGS.md: two searches fetching flights at once (BUG-20261225-25) |
| `1254dff` | `f27d341` | Flights near the area: one search at a time changes the shared cache (BUG-20261225-25) |
| `84a8910` | `9f65a61` | Second engine: keep both sides of the path when splitting points; repair a merged test |
| `a21d6ff` | `8a0cf35` | Merge main: progress and stopping, for both engines |
| `06bd1d3` | `56f625d` | Merge pull request #10 from parthsharma365628/claude/project-thread-fnc7w9 |
| `f8c1769` | `457693b` | Merge main (flight data near the search area) into the engine branch |
| `3d52837` | `5113ec0` | Allow the search helper its arguments |
| `82782d9` | `70a5fb6` | BUGS.md: engine bugs resolved, with proof |
| `ccb6f03` | `8ed0979` | Tests: closest approaches keep to their window, and a turning flight's is the true one (BUG-08, 10) |
| `560b7e0` | `01c2817` | Site: time left and a Stop button for a running search (FEAT-06) |
| `e5b3837` | `39b0e8f` | Search: say how far it is and how long is left, warn when it will be long, and let it be stopped (FEAT-06) |
| `d105194` | `a62c2f3` | Test: what the 90% region says about the side and its calibration (BUG-04) |
| `58b309a` | `4f1d13f` | Test: the turning flight is found within 40 m and inside a small region (BUG-24) |
| `9230abd` | `4507982` | 90% region: turning calibration only for a turn that was matched, with its case count (BUG-04) |
| `7a2b10c` | `68888d9` | Turning flights: true closest approach and engine note, no heading while hovering (BUG-08) |
| `d11f818` | `f5ef71f` | Closest approach: keep to the time window asked for (BUG-10) |
| `eab9c6d` | `cae5ba3` | Search: match a tone over half its length, and solve only audible start times (BUG-05, 06) |
| `4631416` | `bfa36b5` | Search: a followed tone sets the clock, one flight may explain two events, silence counts every pass (BUG-01, 02, 03) |
| `4815d60` | `2a3d3fa` | Engine: a value that is not a number never counts as a match (BUG-09) |
| `723b70a` | `4e0c909` | Search: try every start time when a straight pass is scored with a turning one (BUG-07) |
| `66577a7` | `421a717` | Search flights from your own log: GPX, KML, CSV or a readsb trace (--flight-log) |
| `15f1f97` | `7fc7b13` | Second engine: score the best points of each pair in quarters, several times faster |
| `a91f89f` | `d437f84` | FEAT-20261225-01: compare an answer with the other engine or another program |
| `556bd23` | `512510a` | Merge branch 'claude/project-thread-tnasay' of https://github.com/parthsharma365628/dopplerprint-studio into claude/project-thread-12bhq5 |
| `ae4e498` | `f5c03a2` | Merge remote-tracking branch 'origin/main' into claude/project-thread-tnasay |
| `f2b7626` | `106224b` | Merge remote-tracking branch 'origin/main' into claude/project-thread-tnasay |
| `8a6c67d` | `270425f` | Merge remote-tracking branch 'origin/main' into claude/project-thread-tnasay |
| `cb680fb` | `32a2a96` | NEW-FEATURES.md: verdicts on the interface ideas |
| `8b79d40` | `6825aa6` | BUGS.md: site bugs 20261225-11 to 22 resolved, with proof |
| `77c4eb5` | `10843bc` | Site: units, films, shortcuts, credits and kept settings (BUG-20261225-16 to 22) |
| `6655edd` | `e54f0fc` | Site: 3D heights, cameras and fallback (BUG-20261225-11, 13, 14, 15, part of 21) |
| `1e76e82` | `0d6af2a` | Site: warn about cutting into a pass, with measurements |
| `81a8e34` | `376e6ec` | Site: mending terrain keeps real ground (BUG-20261225-12, relief part of 18) |
| `1b2b31d` | `a0645ab` | BUGS.md: claim the site bugs, 20261225-11 to 22 |
| `c5df886` | `93ca681` | Merge remote-tracking branch 'origin/main' into claude/project-thread-tnasay |
| `9df3491` | `2c4cd99` | Site: name both spots when two fit about equally |
| `4a3de47` | `fe09cbe` | Site: set part edges with buttons, and small player and shortcut fixes |
| `1e0f23d` | `3d87d31` | Site: search part of a recording, hear only the engine, list other searches |
| `a27ffb7` | `e1bc7ee` | Give the engine choice an id of its own |
| `9077d7f` | `3518235` | Add a second engine following geodoppler, and a choice of engine |
| `329d6fa` | `6538ef5` | Merge pull request #9 from parthsharma365628/claude/project-thread-12bhq5 |
| `ce26cd8` | `19b4e09` | Test borrowed height offsets; measurements; take FEAT-20261225-01 |
| `c520aa9` | `82ec397` | Merge main into the flight source branch |
| `90a97fc` | `2dbd7da` | Merge pull request #8 from parthsharma365628/claude/project-thread-fnc7w9 |
| `6d76116` | `875cd73` | Merge remote-tracking branch 'origin/main' into gh-local |
| `afd50c2` | `abdb370` | Research note: wrong-start-time control for ground heights |
| `ec784b6` | `ecbc4ce` | Notes: claim the engine bugs, judge the feature proposals, finish the turning-flight table |
| `9c90d81` | `2fc328c` | Merge remote-tracking branch 'origin/main' into gh-local |
| `27324c4` | `2e2eeda` | Research notes: ground heights and the stepped-note comparison |
| `a041479` | `ebded59` | BUGS.md: input fixes, certificates and ground height |
| `c4936d6` | `8ced6f4` | Trust the computer's certificates for downloads |
| `037d809` | `865e6c2` | Refuse impossible and future dates, read more date and coordinate forms, explain silent and short files |
| `1c61c8e` | `3ae26a4` | Ground heights: a download limit, no download when downloads are off, sizes in MB |
| `ef36f49` | `7f810eb` | Use real ground height |
| `7f5dcba` | `0584c29` | Point agents to live BUGS/NEW-FEATURES mirrors |
| `2da898d` | `91c5d17` | FEAT-20261225-07: necessary flagship, synthetic engine first feature after current batch |
| `79ce2ad` | `d553662` | Fetch the chance check's times too, and accept a cached box read back from disk |
| `0089971` | `3198057` | Merge remote-tracking branch 'origin/main' into claude/project-thread-12bhq5 |
| `7ec99cc` | `0bc96c3` | Add 2026-12-25 bug ledger update, feature proposals, and ledger pointers |
| `222c1e6` | `7af2ad3` | Choose the flight data on the site; measurements and docs |
| `e7f7f93` | `ae14186` | Merge remote-tracking branch 'origin/main' into claude/project-thread-12bhq5 |
| `b11d399` | `c2467de` | Merge pull request #6 from parthsharma365628/claude/project-thread-tnasay |
| `98e003b` | `57b3b06` | Site: mend zero-filled patches in broken terrain tiles too |
| `2d8e51a` | `a142ece` | Merge main into the 3D view branch |
| `b399e38` | `42264da` | Site: mend broken heights in public terrain tiles, which tore the 3D ground |
| `ecc81c9` | `5734294` | Site: recordings map with search, save a picture or film, and a full-width map |
| `eab102f` | `6ae01e4` | Site: aim the 3D view again once the ground has its height |
| `583624a` | `190c531` | Site: 3D flyover over real terrain, flight instruments, height chart and settings |
| `bac0ef8` | `013cc24` | Document area fetching, show the flight source in reports |
| `b6764d8` | `b957482` | Merge main into the flight source branch |
| `c42ed69` | `f3cad27` | Merge pull request #5 from parthsharma365628/claude/project-thread-fnc7w9 |
| `dacc28c` | `ad80cf1` | Turning flights: measurements and research note |
| `f1ae6f0` | `2cda4c0` | Record the turning-flight fix in BUGS.md and AGENTS.md |
| `4399fdb` | `6b21cc3` | Satisfy clippy 1.101 |
| `b57f3fa` | `31d6f8e` | bench_chance: turning flights, engine wander, wind and real phone clips |
| `270ba11` | `6f98ea3` | Follow turning flights instead of fitting straight passes to them |
| `3ac46cd` | `dbbbf32` | Fetch only the flights near the search area from the adsb.lol archive |
| `4136256` | `c03ea0e` | Merge pull request #3 from parthsharma365628/claude/project-thread-kaqjaf |
| `3f41a51` | `4816265` | Merge curve-editor (with better abstention) into the launcher branch |
| `686c6f4` | `1eddddd` | Site: the curve editor stays reachable when a search failed or needs flight data |
| `63c04c0` | `5c13052` | Windows app: publish the tested build as a pre-release |
| `a027cde` | `9edcbba` | Windows app: give each start in the smoke test its own input file |
| `87b4305` | `7de1552` | Windows app: ready-to-run folder with a double-click launcher |
| `b6e799b` | `00863d1` | Merge pull request #2 from parthsharma365628/curve-editor |
| `d0d3062` | `a23c08c` | Merge main (better abstention) into curve-editor |
| `de7abec` | `f0eb6a1` | Merge pull request #4 from parthsharma365628/better-abstention |
| `c30c83f` | `8e42cb6` | Keep advice out of the reason messages |
| `705d870` | `a2cd2bf` | Compare with nine decoys and measure wrong answers |
| `3307443` | `bac3871` | Withhold answers that chance explains as well |
| `ac6bd51` | `7ffd521` | Merge pull request #1 from parthsharma365628/web-app |
| `a0a37ce` | `92851b8` | Merge web-app into curve-editor |
| `ce4407e` | `bcf9d61` | Give a luck percentage only when no other time tied |
| `d3f4858` | `1704c34` | Add the curve viewer and editor |
| `f62b5f3` | `3d536fa` | Trace passes step by step, and search with tuned or hand-drawn curves |
| `95ac8d4` | `0bafc3d` | BUGS.md: resolve the P3s, dispute BUG-12, answer the needs-verification items |
| `1bd1d6d` | `8277ec7` | Tidy two spots from the needs-verification list |
| `91ecd3e` | `9d5fc1e` | e2e: check that a job's own recording really plays |
| `95dcba8` | `1c76114` | BUG-14: state the AircraftWitness result in full |
| `dc9ded6` | `bac8f34` | BUG-13: don't decode very large recordings in the page |
| `d8a8daf` | `4ea57d7` | Raise BUG-13 and BUG-14 from the needs-verification list |
| `b09155f` | `4f66b22` | BUG-11: tips from what went wrong, not a fixed pair |
| `46aabbe` | `4cbfec9` | BUG-10: check each map service, and offer only those that answer |
| `f85799a` | `6e130e6` | BUG-09: use the flight matched to each pass |
| `8acda5b` | `3fcd312` | BUG-08: redraw when Escape closes a tool |
| `6fb5eb1` | `a3ac4cb` | BUG-07: every page starts with ordinary playback, and Pause pauses |
| `94ade05` | `1567c8b` | BUG-06: a finished result beats a slow preview |
| `c37b171` | `927b90d` | Add failing checks for BUG-06 to BUG-11 |
| `3776174` | `4680590` | BUGS.md: resolve 04 and 05, dispute 03, claim 06 to 12 |
| `07cd10b` | `b3d6d66` | BUG-05: load result files independently and say which failed |
| `4242638` | `f5128ce` | BUG-04: clear the time, zone and tolerance when the form is reused |
| `83dfb1b` | `5c466be` | BUGS.md: resolve 01 and 02, claim 03 to 05 |
| `9fea235` | `5eb0443` | BUG-02: show the turned-down spot, or how far the search got |
| `d3278c4` | `93798c2` | BUG-01: reset the form only once it is back on the page |
| `b634f07` | `77cb52b` | Claim BUG-01 and BUG-02 |
| `69d7e12` | `14962e2` | Add BUGS.md ledger: 12 proven bugs from review of 19d2265 (PR #1), AGENTS.md pointer |
| `19d2265` | `d8d5fcc` | Keep the map credit clear of the heatmap legend |
| `e3137c0` | `e72f214` | Replace the web app: map, heatmap, flyover replay, spectrogram player and tools |
| `ec10a95` | `df5b3b2` | Start Dopplerprint Studio: README, AGENTS.md, Linux-only CI, no PyPI publishing |
