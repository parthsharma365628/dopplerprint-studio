<p align="center">
  <img src="docs/img/readme/banner.png" alt="DopplerPin: where was this recorded? The planes you can hear in it give the place away." width="100%">
</p>

<p align="center">
  <a href="https://github.com/parthsharma365628/dopplerprint-studio/releases/download/windows-app/DopplerPin-Windows.zip"><img alt="Download for Windows" src="https://img.shields.io/badge/Download-Windows%20app-14508c?style=for-the-badge"></a>
  <a href="https://github.com/parthsharma365628/dopplerprint-studio/releases/download/mac-app/DopplerPin-Mac.zip"><img alt="Download for Mac" src="https://img.shields.io/badge/Download-Mac%20app-14508c?style=for-the-badge"></a>
  <a href="https://github.com/parthsharma365628/dopplerprint-studio/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/parthsharma365628/dopplerprint-studio/total?color=b0124f&style=for-the-badge"></a>
  <a href="LICENSE"><img alt="MIT licence" src="https://img.shields.io/badge/Licence-MIT-12263f?style=for-the-badge"></a>
</p>

<p align="center">
  <a href="https://github.com/parthsharma365628/dopplerprint-studio/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/parthsharma365628/dopplerprint-studio/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <img alt="Rust 1.90+" src="https://img.shields.io/badge/Rust-1.90%2B-b7410e?logo=rust&logoColor=white">
  <img alt="Web app: plain JavaScript, no build step" src="https://img.shields.io/badge/Web%20app-plain%20JavaScript-f7df1e?logo=javascript&logoColor=black">
  <img alt="Maps: MapLibre" src="https://img.shields.io/badge/Maps-MapLibre-396cb2?logo=maplibre&logoColor=white">
  <img alt="Flight data: adsb.lol" src="https://img.shields.io/badge/Flight%20data-adsb.lol-14508c">
  <img alt="Coverage: 48 US states" src="https://img.shields.io/badge/Coverage-48%20US%20states-55637a">
</p>

<p align="center">
  <b>Download for <a href="https://github.com/parthsharma365628/dopplerprint-studio/releases/download/windows-app/DopplerPin-Windows.zip">Windows</a> or <a href="https://github.com/parthsharma365628/dopplerprint-studio/releases/download/mac-app/DopplerPin-Mac.zip">Mac</a></b>
  &nbsp;·&nbsp; <a href="#main-features">Main features</a>
  &nbsp;·&nbsp; <a href="#try-it">Try it</a>
  &nbsp;·&nbsp; <a href="#how-often-it-is-right">How often it is right</a>
  &nbsp;·&nbsp; <a href="docs/USAGE.md">Command line guide</a>
  &nbsp;·&nbsp; <a href="#docs">Docs</a>
</p>

DopplerPin finds where a recording was made from the aircraft heard in it. A propeller plane's pitch falls as it
flies past, and how it falls depends on where the microphone was. Public flight logs say where the plane was. The app
matches the two, shows the spot on a map, and says "can't tell" when the match could be luck.

<p align="center">
  <img src="docs/img/readme/result-3d.jpg" alt="A result in 3D: the plane's path curving around the located spot, sound spreading from the plane, and the recording's spectrogram below" width="100%">
</p>
<p align="center"><sub>A bundled example: a real logged flight over Marion, Ohio, with simulated engine sound. The answer is 20 m from the true spot.</sub></p>

## Main features

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/img/readme/locate.jpg" alt="The Locate form with a file chosen, a note that the recording looks usable, its sound drawn below, and a circle on the map around the rough place"><br>
      <b>Checks your recording first.</b> Before anything is downloaded, it says whether a usable plane can be heard. It also fills in the start time if the file has one. Voice memos and phone videos work. Only a video's sound is used, and if that can't be taken out, it asks before using the whole video.</td>
    <td width="50%" valign="top"><img src="docs/img/readme/from-the-microphone.jpg" alt="The plane seen from the microphone's place on the ground, with where to look and its height, speed and distance"><br>
      <b>Replays the flyover.</b> Watch the plane in step with the sound, on a map or in 3D over real terrain, from above, from behind or from the microphone.</td>
  </tr>
  <tr>
    <td valign="top"><img src="docs/img/readme/mirror-spot.jpg" alt="Two mirror-image areas on either side of a straight flight path"><br>
      <b>Shows every place it could be.</b> One straight pass sounds the same from both sides of the plane's path, so there is a mirror spot. The heatmap and the outlined 90% region show both.</td>
    <td valign="top"><img src="docs/img/readme/cant-tell.jpg" alt="The result Can't tell where this was recorded, with what to try next"><br>
      <b>Says when it doesn't know.</b> Each match is searched again with flights from nine other times. If any of those fits as well, no location is given. This is the same sound with the clock half an hour out.</td>
  </tr>
  <tr>
    <td valign="top"><img src="docs/img/readme/several.jpg" alt="A table of three recordings: two located, and one with a wrong clock that says Can't tell"><br>
      <b>Searches many recordings.</b> Drop in several files or a whole folder. They are searched one after another, and the table can be saved for a spreadsheet.</td>
    <td valign="top"><img src="docs/img/readme/report.jpg" alt="The top of a saved report: the coordinates, confidence, start time and a map"><br>
      <b>Saves a report.</b> One page with the map, the planes and how sure the answer is. Anyone can open or print it without the app. It never contains the recording.</td>
  </tr>
  <tr>
    <td valign="top"><img src="docs/img/readme/curves.jpg" alt="The six steps from raw sound to the pitch curve"><br>
      <b>Lets you fix its work.</b> See how each pitch curve was found, step by step. A curve ends where the plane fades. Leave out, move or redraw one, then search again.</td>
    <td valign="top"><img src="docs/img/readme/home.jpg" alt="The home page: locate a recording, see samples or read how to use it, beside a sample flying past in 3D"><br>
      <b>Comes with samples and a guide.</b> Three finished results open with no recording and no download. The guide goes from recording to reading the answer.</td>
  </tr>
</table>

<sub>All pictures show the bundled samples: a real logged flight with simulated engine sound.</sub>

**When the recording is difficult**

- **Combine recordings:** search up to eight recordings from one spot as one. A second plane can rule out the mirror spot
  ([what was measured](docs/research/recordings_together_2026-12-26.md)).
- **Hear planes through noise:** when no usable plane is heard, it listens again with the background levelled out. It warns you when noise nearly hides
  the plane, because that can change the answer ([what was measured](docs/research/noise_2026-12-26.md)).
- **Search an unknown date:** look through up to a month ([how](#if-you-dont-know-the-date)).
- **Compare close matches:** when several flights fit about equally well, each gets a tab with its own values and map, marked "Possible, not
  confirmed". At most one of them is right, and it can be none.
- **Use your own flight log:** add a GPX, KML or CSV file for a plane the public data misses.

**To check an answer**

- **Check a claim:** ask whether a recording fits the place someone says it was made.
- **Get a second opinion:** search again with a separate method, or compare with another program's answer.
- **Try a spot:** drag a pin and compare the pitch heard there with your recording.

**To record and share**

- **Record here:** record with the computer's microphone, and see if a plane is about to pass.
- **Record with your phone:** scan a code to record on a phone in the same network, while the computer does the search.
- **Save:** one picture of a result to share, a film of the flyover, or files for other mapping programs.

**Find a plane (experimental)**

The **Find a plane** tab works the other way round: from two or three recordings of one flyover, made at known places, it works out where the plane flew,
without any flight data. **It is not thoroughly tested**: it has only been tried on simulated planes, never on real recordings. Two recordings always
leave a mirror-image path ([what was measured](docs/research/plane_from_microphones_2026-12-25.md)).

Every feature is described in [docs/WEB.md](docs/WEB.md).

## Try it

1. Download **[DopplerPin-Windows.zip](https://github.com/parthsharma365628/dopplerprint-studio/releases/download/windows-app/DopplerPin-Windows.zip)**,
   **[DopplerPin-Mac.zip](https://github.com/parthsharma365628/dopplerprint-studio/releases/download/mac-app/DopplerPin-Mac.zip)** or
   **[DopplerPin-Linux.tar.gz](https://github.com/parthsharma365628/dopplerprint-studio/releases/download/linux-app/DopplerPin-Linux.tar.gz)** and unpack it.
   Nothing else needs installing.
2. **Windows:** double-click **Start DopplerPin.bat**. Type **Y** to allow flight log downloads, or **N** to only look around.
   **Mac:** open **DopplerPin** ([the first time needs a few more clicks](#on-a-mac)) and choose **Allow Downloads** or
   **No Downloads**.
   **Linux** (64-bit Intel or AMD, Ubuntu 22.04 or newer or alike): run `./start-dopplerpin.sh` in a terminal in the folder, and
   answer as on Windows. Your browser opens.
3. Pick **See samples**. The three samples need no recording and no downloads.
4. To use your own recording, choose **Locate a recording**, drop in the file, and give the start time and a rough place.
   Then press **Locate**. Drop several at once, or a whole folder, to search them one after another and get a table of results.

To stop, close the black window on Windows, quit DopplerPin from the Dock on a Mac, or press Ctrl+C on Linux. Your recordings stay on your computer.
[What leaves it](docs/WEB.md#what-leaves-the-computer) is listed in the docs.

DopplerPin used to be called Dopplerprint Studio. The repository, the `dopplerprint` command and the Mac data folder keep the old name. If
you had the older Windows download, unzip the new one beside the old **Dopplerprint** folder: your `data` folder is moved over the first
time you start it. If it isn't, move `data` into the new folder yourself.

### On a Mac

The app runs on Apple silicon and Intel, on macOS 13 or newer, and is tested on 15 and 26. It isn't registered with Apple, so macOS stops it the first time:

1. Move **DopplerPin** to your Applications folder and open it. macOS says Apple could not verify it. Click **Done**,
   not **Move to Trash**.
2. Open **System Settings**, then **Privacy & Security**, and scroll down to **Security**. Next to the message about
   DopplerPin, click **Open Anyway**. The button is there for about an hour after you tried to open the app.
3. Click **Open Anyway** again and enter your password.

After that it opens normally, until you replace it with a newer download. These are [Apple's own steps](https://support.apple.com/guide/mac-help/mh40616/mac);
only follow them for a file you got from this page. Recordings, results and flight logs are kept in
`~/Library/Application Support/Dopplerprint`. In Finder, choose **Go > Go to Folder** to get there.

### What your recording needs

- **A propeller plane or helicopter passing by**, from before it is near until it has gone. Jets rarely work.
- **When it started**, to within a few minutes. Seconds are better. The wrong time zone is the most common mistake.
  If you aren't sure of the date, see [below](#if-you-dont-know-the-date).
- **Roughly where**, such as a town. The search covers 10 km around it unless you change that.
- **A place in the 48 connected US states.** Other areas aren't supported yet.

A search near a known place downloads 0.1 to 0.6 GB of flight logs for a start time known to an hour or so. A search of the whole
country downloads about 3.5 GB.

### If you don't know the date

Under **How sure is the date?**, choose anything from two days to a month from the date you give. **Any time of day** under
**Give or take** covers the hours too. Before the search starts, the app shows how much it will download, the disk space and a rough time.

- **Downloads:** about 0.4 to 0.7 GB for each day near a place, so up to 5 GB for a week and 22 GB for a month. A search of the whole country takes about 3.5 GB a day.
- **Any time of day** never gives a confirmed location, only a list of possible matches.
- **Tested so far:** one clip, over at most 3 days. A full week or month hasn't been tested, and neither has running it on a graphics card. The
  [research note](docs/research/many_days_2026-12-25.md) has the figures.

## How it works

```mermaid
flowchart LR
  A["Your recording"] --> B["Trace the pitch<br>of each aircraft"]
  C["Time and rough place"] --> D["Get the flights nearby<br>from adsb.lol"]
  B --> E["Compare with the pitch each flight<br>would make at every spot"]
  D --> E
  W["Terrain, wind and temperature"] --> E
  E --> F["Repeat with flights<br>from nine other times"]
  F -->|"none fits as well"| G["Location and 90% region"]
  F -->|"one fits as well"| H["Can't tell"]
```

The physics is in [docs/PHYSICS.md](docs/PHYSICS.md) and the design in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## How often it is right

Measured on the 40 phone clips of [Zenodo record 24075029](https://zenodo.org/records/24075029), on 27 December 2026, without wind data. The start time
was known to 10 seconds and the place to 2 km, which is better than most people will have.

| | Within 1 km | Over 1 km off | Can't tell |
|---|---|---|---|
| Right start time, 40 clips | **29** | 2 | 9 |
| The same with the time known to 2 minutes and the place to 5 km | **1** | 1 | 38 |

- With a start time that was wrong on purpose, 2 of the 40 clips still got an answer, in both rows. Every one of those is a mistake.
- **Give the start to within seconds if you can.** With 2 minutes of doubt, places kilometres apart fit one straight pass equally well, and the app says that it can't tell the spot.
  It still shows the area, which held the true spot in 19 of 20 such results (phone and NASA recordings together), with an unconfirmed guess in it.
  Before this rule 5 of the 40 came out right and 11 wrong ([spots far apart](docs/research/far_spots_2026-12-27.md)).
- Some of these clips were also used to tune the engine, so expect worse on new recordings.

**On new recordings:** ten outdoor clips from NASA's Eclipse Soundscapes project, each from a different place and none used for tuning. All
were cut around a moment when a propeller plane is known to have passed close by. These were run before the app said "can't tell" for spots far apart, so
the 2-minute row will have fewer answers now.

| | Within 1 km | Over 1 km off | Can't tell |
|---|---|---|---|
| Time to 10 seconds, place to 2 km | **5** | 3 | 2 |
| Time to 2 minutes, place to 5 km | **5** | 1 | 4 |

- Fifteen other sites, all from 9 April 2024, with the app as it is now: 4 within 1 km, 4 over 1 km off and 7 can't tell with the time to 10 seconds; 1, 1 and 13 with it to 2
  minutes. With a wrong start time none of the 15 got an answer ([figures](docs/research/far_spots_2026-12-27.md)).
- The three wrong answers in the table are at sites where the recorder's clock seems to have been 25 to 78 seconds off. Unless you are sure of the clock, give a
  2-minute window. The search now notices a wrong clock when only another start fits, which puts two of the three right
  ([clock errors](docs/research/clock_error_2026-12-26.md)); mostly it can't.
- Ten clips are few, and the 2-minute runs were made after the first results were known. No wind data was used.
- The ten clips were not tried with a wrong start time, so they don't show how often the app answers when it shouldn't.

**Most ordinary recordings can't be located.** When the [AircraftWitness](https://arxiv.org/abs/2611.08791) study ran the original
Dopplerprint on 73 clips, it answered 16, and 4 of those answers were within 1 km. This version hasn't been run on those clips.

The methods and limits are in the research notes on the [phone clips](docs/research/logged_paths_2026-12-25.md) and the
[outdoor clips](docs/research/outdoor_recordings_2026-12-25.md).

## Build it yourself

You need Rust 1.90 or newer. On Windows you also need the Visual Studio C++ build tools.

```bash
git clone https://github.com/parthsharma365628/dopplerprint-studio
cd dopplerprint-studio
cargo build --release -p dp-cli
./target/release/dopplerprint serve --open      # the web app, at http://127.0.0.1:8737/
```

On Windows the program is `target\release\dopplerprint.exe`. The same search works from the command line:

```bash
./target/release/dopplerprint locate clip.wav --start "2026-05-14 10:02 -07:00" --near "Livermore, CA"
./target/release/dopplerprint flights --near "Livermore, CA" --start "2026-12-20 11:30 -08:00"     # what flew over
```

`locate` writes a map you can open in a browser, plus GeoJSON, GeoPackage and JSON. Its `status` is one of:

| Status | Meaning |
|---|---|
| `found` | A location passed every check |
| `inconclusive` | The engine doesn't know. The message says why |
| `needs_input` | The time, place or flight data is missing |

Every option is in [docs/USAGE.md](docs/USAGE.md). To run the tests:

```bash
cargo test --release --workspace        # engine, command line and web server
node tools/web_checks.js                # the site in a real browser (needs Playwright)
```

## Repository

| Path | What |
|---|---|
| `crates/dp-core` | The engine: sound, flight data, search, checks and output files |
| `crates/dp-cli` | The `dopplerprint` command |
| `crates/dp-serve` | The local web server and the site (`src/web`, plain JavaScript) |
| `crates/dp-py`, `python/` | Python package and data preparation |
| `tools/`, `experiments/` | Tests, measurements and their settings |
| `docs/` | Guides and research notes |

## Docs

| Doc | What's in it |
|---|---|
| [USAGE.md](docs/USAGE.md) | The command line: every option, what it needs and what you get |
| [WEB.md](docs/WEB.md) | The web app, its HTTP endpoints and how to change it |
| [DATA.md](docs/DATA.md) | Where flights, terrain and weather come from |
| [ARCHITECTURE.md](docs/ARCHITECTURE.md) | How the engine is put together |
| [PHYSICS.md](docs/PHYSICS.md) | The model behind it |
| [docs/research](docs/research) | Every measurement, with its limits |
| [CONTRIBUTING.md](CONTRIBUTING.md), [AGENTS.md](AGENTS.md) | How to work on this code, for people and coding agents |
| [BUGS.md](BUGS.md), [NEW-FEATURES.md](NEW-FEATURES.md) | Known bugs and proposed features |
| [UPSTREAM_README.md](docs/UPSTREAM_README.md) | The original project's README, with its accuracy figures and data credits |

## Known limits

- One straight pass can't tell the two sides of the plane's path apart. A second aircraft or a turn settles it.
- A match by pure chance still gets through about 1 time in 10. Trying many times or places until something fits makes that worse.
- Noise makes answers less accurate. With wind, traffic, park sounds or voices added to the phone clips, 10 of 15 answers were within 1 km where the second
  listen made a difference, against 29 of 34 on the clips as they are ([research note](docs/research/noise_2026-12-26.md)).
- A sudden throttle change can put the answer over 1 km off.
- A recording whose speed was changed, by an editor or a converter, can give a wrong place that shows as found. One pass can't show it: a plane
  heard 10 % slower sounds like one at another speed and distance.
- A curve you redraw with **Snap to the nearest line** unticked can give a wrong place that shows as found.
- The start time is read from videos made by iPhones and Android phones only, and no video from a real phone has been tried. An
  Android video saved again by an editing app can carry the time of that instead, which DopplerPin can't notice.
- Turning flights were measured almost only on simulated sound.
- Aircraft that don't broadcast their position are missing from the flight logs.

## Responsible use

A result can reveal where a person was. Use this on your own recordings, or with the recordist's consent. Don't use
it to find or track people. **Before you share** on a result says whether a recording gives its place away.

## Credits

- **[Dopplerprint](https://github.com/Hexay/dopplerprint)** by Henry Alexander (MIT) is the engine this is built on, starting from
  commit `c271b82` with its history kept.
- **[colsto's video](https://www.youtube.com/watch?v=UytYrhYLOKI)** is where the method comes from.
- **[geodoppler](https://github.com/dreamiurg/geodoppler)** by Dmytro Gaivoronsky (MIT) is the method the second engine follows.
- **[adsb.lol](https://adsb.lol)** provides the flight data, under the [ODbL](https://opendatacommons.org/licenses/odbl/1-0/).
- **Maps** use [MapLibre](https://maplibre.org), [OpenFreeMap](https://openfreemap.org) and [OpenStreetMap](https://www.openstreetmap.org/copyright), with terrain from Mapzen and USGS.
- **[Eclipse Soundscapes](https://eclipsesoundscapes.org)** (ARISA Lab, supported by NASA award No. 80NSSC21M0008) and its volunteers made the outdoor test
  recordings, under CC BY 4.0.
- Other data credits are in the [upstream README](docs/UPSTREAM_README.md#credits-and-data).

DopplerPin is made by [@parthsharma365628](https://github.com/parthsharma365628). Claude Code wrote much of its code and docs.

[MIT licence](LICENSE).
