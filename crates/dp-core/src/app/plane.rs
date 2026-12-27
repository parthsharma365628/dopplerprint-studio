//! Finds the aircraft itself from two or three recordings made at known places, with no flight data ("Find a plane" on the
//! site, FEAT-20261225-07). The solver is `array`. Only simulated sound has been tried, never real recordings: see
//! docs/research/plane_from_microphones_2026-12-25.md.

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};

use super::tracing::{Heard, Tuning};
use crate::array::{CHI2_90_2, Curve, Flight, Outcome, Recording, Trust, Why, mixup::mixup, solve::locate};
use crate::audio::Audio;
use crate::events::{Event, select, usable};
use crate::geo::radii_of_curvature;

/// How the recordings are lined up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Clocks {
    /// By a clap that all hold, made with the recorders side by side.
    Clap,
    /// By the time each one started, good to about half a second.
    Times,
}

impl Clocks {
    pub fn trust(self) -> Trust {
        match self {
            Clocks::Clap => Trust { clocks_checked: true, ..Trust::default() },
            Clocks::Times => Trust { clock_s: 0.5, ..Trust::default() },
        }
    }
}

/// One recording and where it was made.
pub struct Mic {
    pub name: String,
    pub audio: Audio,
    pub lat: f64,
    pub lon: f64,
    /// Seconds into this recording at which the clap is heard, or the time of day (s) at which it started.
    pub at_s: f64,
}

/// Distances between recorders (m) that were simulated: 0.5 to 2 km, and a little for places read off a map.
const APART_M: (f64, f64) = (450.0, 2100.0);
/// How far from the time given the clap is looked for.
const CLAP_NEAR_S: f64 = 1.5;
/// Slowest aircraft (m/s) and slowest sound, for how much later one recorder can hear the pass than another.
const SLOW_MPS: (f64, f64) = (25.0, 320.0);
/// Most passes of each recording that are considered.
const PASSES: usize = 6;
/// Ways to pair the passes up that are tried, the clearest first.
const SETS: usize = 12;
/// Quieter than this (of full scale) a sound can't be the clap of someone standing beside the recorder.
const CLAP_LOUD: f32 = 0.003;
const DAY_S: f64 = 86_400.0;

/// What can be said to be wrong before any recording is read. An error is something the person can put right, in plain words.
/// `mics` holds name, latitude, longitude and `Mic::at_s`.
pub fn check(mics: &[(&str, f64, f64, f64)], clocks: Clocks) -> Result<()> {
    ensure!((2..=3).contains(&mics.len()), "Add two or three recordings.");
    ensure!(
        mics.len() == 3 || clocks == Clocks::Clap,
        "Two recordings can't be lined up by their start times: a small clock error would look like another flight. Use a clap that both hold, or add a third recording."
    );
    ensure!(mics.iter().all(|m| m.1.abs() <= 85.0 && m.2.abs() <= 180.0 && m.3.is_finite()), "One of the places or times isn't valid.");
    let (_, places) = places(&mics.iter().map(|m| (m.1, m.2)).collect::<Vec<_>>());
    for i in 0..mics.len() {
        for j in 0..i {
            let d = gap(places[i], places[j]);
            ensure!(
                (APART_M.0..=APART_M.1).contains(&d),
                "“{}” and “{}” were made {} apart. This has only been tried with 0.5 to 2 km between recordings.",
                mics[j].0, mics[i].0, if d < 1000.0 { format!("{d:.0} m") } else { format!("{:.1} km", d / 1000.0) }
            );
        }
    }
    Ok(())
}

/// The origin, and each place in metres from it with the microphone 1.5 m up.
fn places(at: &[(f64, f64)]) -> ((f64, f64), Vec<[f64; 3]>) {
    let origin = (at.iter().map(|m| m.0).sum::<f64>() / at.len() as f64, at[0].1);
    (origin, at.iter().map(|m| { let [e, n] = metres(origin, m.0, m.1); [e, n, 1.5] }).collect())
}

/// Finds the aircraft. An error is something the person can put right, in plain words.
pub fn find(mics: &[Mic], clocks: Clocks) -> Result<Value> {
    check(&mics.iter().map(|m| (m.name.as_str(), m.lat, m.lon, m.at_s)).collect::<Vec<_>>(), clocks)?;
    let (origin, places) = places(&mics.iter().map(|m| (m.lat, m.lon)).collect::<Vec<_>>());
    let unknown = |message: &str| json!({
        "status": "unknown", "message": message, "check": null, "clocks": clocks, "duration_s": mics[0].audio.duration_s(),
        "recordings": mics.iter().map(|m| json!({ "name": m.name, "lat": m.lat, "lon": m.lon })).collect::<Vec<_>>(),
        "curve": null, "flights": [],
    });
    let starts = starts(mics, clocks)?;
    let (heard, counts): (Vec<Vec<Event>>, Vec<usize>) = std::thread::scope(|s| {
        let jobs: Vec<_> = mics.iter().map(|m| s.spawn(move || passes(m))).collect();
        jobs.into_iter().map(|j| j.join().unwrap_or_else(|_| bail!("One of the recordings couldn't be read."))).collect::<Result<Vec<_>>>()
    })?.into_iter().unzip();
    if let Some(i) = heard.iter().position(Vec::is_empty) {
        return Ok(unknown(&format!("No propeller plane or helicopter can be made out in “{}”. Every recording has to hold the whole pass.", mics[i].name)));
    }
    let sets = same_pass(&heard, &starts, &places);
    if sets.is_empty() {
        return Ok(unknown("The passes heard in these recordings are too far apart in time to be one plane. Check how they are lined up, and the places."));
    }
    let tried: Vec<(Vec<usize>, Recording, Outcome)> = sets.into_iter().take(SETS).map(|pass| {
        let first = note(&heard[0][pass[0]]);
        let curves = pass.iter().zip(&heard).zip(&starts).map(|((&i, h), start)| curve(&h[i], *start, ratio(note(&h[i]), first))).collect();
        let rec = Recording { mics: places.clone(), curves, lags: vec![] };
        let out = locate(&rec, &clocks.trust());
        (pass, rec, out)
    }).collect();
    let fits: Vec<bool> = tried.iter().map(|t| !matches!(t.2, Outcome::CantTell(..))).collect();
    let Some(k) = pick(&tried.iter().map(|t| t.0.as_slice()).collect::<Vec<_>>(), &fits) else {
        return Ok(unknown("The passes in these recordings can be paired up in more than one way that fits a plane, so none is given. Cut the recordings down to one plane."));
    };
    let (pass, rec, out) = tried.into_iter().nth(k).expect("picked from it");
    let picked: Vec<&Event> = pass.iter().zip(&heard).map(|(&i, h)| &h[i]).collect();
    let (status, message, flights) = match out {
        Outcome::Located(f) => ("found", "One flight fits all the recordings.".to_string(), vec![f]),
        Outcome::Several(f) if mics.len() == 2 => ("several", "Two microphones can't tell which side of them the plane passed, so more than one flight fits. A third recording, off the line between them, would settle it.".into(), f),
        Outcome::Several(f) => ("several", "More than one flight fits these recordings. That happens when the microphones are nearly in a line.".into(), f),
        Outcome::CantTell(why, _) => return Ok(unknown(reason(why))),
    };
    let names: Vec<&str> = mics.iter().map(|m| m.name.as_str()).collect();
    let cost = flights.iter().map(|f| f.cost).fold(f64::MAX, f64::min);
    let check = match mixup(&rec, &clocks.trust(), cost) {
        _ if mics.len() == 2 => Some("If the places of the two recordings were exchanged, the sound can't show it, and the plane would be drawn in the wrong place and heading. Check that each place belongs to its recording.".to_string()),
        Some(m) if m.better => return Ok(unknown(&format!("The places look mixed up: the sound fits much better if {}. Check which place belongs to which recording, and try again.", moved(&names, m.order)))),
        Some(m) => Some(format!("Check that each place belongs to its recording. A different flight would fit too if {}.", moved(&names, m.order))),
        None => None,
    };
    let span = rec.curves.iter().flat_map(|c| [c.t[0], c.t[c.t.len() - 1]]).fold((f64::MAX, f64::MIN), |s, t| (s.0.min(t), s.1.max(t)));
    Ok(json!({
        "status": status,
        "message": message,
        // What the sound can't rule out and the person can.
        "check": check,
        "clocks": clocks,
        "duration_s": mics[0].audio.duration_s(),
        "recordings": mics.iter().enumerate().map(|(i, m)| json!({
            "name": m.name, "lat": m.lat, "lon": m.lon, "closest_s": picked[i].fit.best.t_cpa_arrive, "clap_s": (clocks == Clocks::Clap).then_some(-starts[i]), "passes": counts[i],
        })).collect::<Vec<_>>(),
        // The first recording's pass, in its own time.
        "curve": { "harmonic": picked[0].ridge_harmonic.max(1), "fit": picked[0].ridge.t.iter().zip(&picked[0].ridge.f_hz).step_by(picked[0].ridge.t.len().div_ceil(160)).map(|(t, f)| [*t, *f]).collect::<Vec<_>>() },
        "flights": flights.iter().map(|f| flight(f, origin, &places, starts[0], span)).collect::<Vec<_>>(),
    }))
}

/// Which places an order of three moves, in words.
fn moved(names: &[&str], order: [usize; 3]) -> String {
    let off: Vec<usize> = (0..3).filter(|&i| order[i] != i).collect();
    match off[..] {
        [a, b] => format!("the places of “{}” and “{}” are exchanged", names[a], names[b]),
        _ => (0..3).map(|i| format!("“{}” was made at the place given for “{}”", names[i], names[order[i]])).collect::<Vec<_>>().join(", and "),
    }
}

fn reason(why: Why) -> &'static str {
    match why {
        Why::BadInput | Why::TooLittleHeard => "Too little of the pass can be heard in at least one recording. Each needs the plane coming and going.",
        Why::NoStraightFlight => "No plane flying straight past at a steady speed would sound like this in all the recordings. It may have turned, the recordings may hold different planes, or a place or the way they are lined up may be wrong.",
        Why::TooWide => "Flights in very different places fit about equally well, so none is given. Microphones further apart and not in a line help.",
        Why::ClocksUnchecked => "Nothing shows that the recordings are lined up well enough.",
    }
}

/// Seconds to add to each recording's own time to get one common clock.
fn starts(mics: &[Mic], clocks: Clocks) -> Result<Vec<f64>> {
    match clocks {
        Clocks::Clap => mics.iter().map(|m| Ok(-clap(&m.audio, m.at_s).with_context(|| format!("“{}”", m.name)).map_err(|e| anyhow::anyhow!("{e:#}"))?)).collect(),
        // Near midnight one can have started a day after another.
        Clocks::Times => Ok(mics.iter().map(|m| { let d = m.at_s - mics[0].at_s; d - (d / DAY_S).round() * DAY_S }).collect()),
    }
}

/// When the loudest short sound near `t` begins.
fn clap(a: &Audio, t: f64) -> Result<f64> {
    const FRAME_S: f64 = 0.002;
    let n = ((FRAME_S * f64::from(a.sample_rate)) as usize).max(4);
    let (long, rate) = (a.duration_s(), f64::from(a.sample_rate));
    // Before anything is multiplied: a huge number would overflow below.
    ensure!((0.0..=long).contains(&t), "the clap can't be at {t:.1} s, because the recording is {long:.1} s long.");
    let from = ((t - CLAP_NEAR_S).max(0.0) * rate) as usize;
    let to = (((t + CLAP_NEAR_S) * rate) as usize).min(a.samples.len());
    ensure!(from + 20 * n < to, "the clap can't be at {t:.1} s, because the recording is {long:.1} s long.");
    let level: Vec<f64> = a.samples[from..to]
        .chunks_exact(n)
        // Changes of the slope: a clap has them, an engine's low notes and the wind hardly do.
        .map(|c| c.windows(3).map(|w| f64::from(w[0] - 2.0 * w[1] + w[2]).powi(2)).sum::<f64>())
        .collect();
    let top = (0..level.len()).max_by(|i, j| level[*i].total_cmp(&level[*j])).unwrap_or(0);
    let mut usual = level.clone();
    usual.sort_by(f64::total_cmp);
    ensure!(level[top] > 15.0 * usual[usual.len() / 2].max(1e-12), "no clap stands out within {CLAP_NEAR_S} s of {t:.1} s.");
    let peak = a.samples[from + top * n..].iter().take(n).fold(0.0f32, |m, x| m.max(x.abs()));
    ensure!(peak >= CLAP_LOUD, "the loudest short sound within {CLAP_NEAR_S} s of {t:.1} s is too quiet to be a clap beside the recorder.");
    // A clap rings for a few hundredths of a second; a click or a gap in the recording is over at once.
    let rings = level[top..].iter().take((0.02 / FRAME_S) as usize).filter(|l| **l > 0.01 * level[top]).count();
    ensure!(rings >= 3, "the loudest short sound within {CLAP_NEAR_S} s of {t:.1} s is a click or a gap in the recording, not a clap.");
    // The first moment as loud as a tenth of the peak: an echo or the ringing after it can be the loudest.
    let begin = (top.saturating_sub((0.05 / FRAME_S) as usize)..=top).find(|i| level[*i] > 0.1 * level[top]).unwrap_or(top);
    Ok((from + begin * n) as f64 / rate)
}

/// The strongest usable passes, and how many there are in all.
fn passes(m: &Mic) -> Result<(Vec<Event>, usize)> {
    let tuning = Tuning::default();
    let found = Heard::new(m.audio.clone(), &tuning.config()?, tuning).found;
    Ok(strongest(&found))
}

fn strongest(found: &[Event]) -> (Vec<Event>, usize) {
    let all: Vec<Event> = select(found, usize::MAX).into_iter().map(|i| found[i].clone()).filter(usable).collect();
    let most = select(&all, PASSES).into_iter().map(|i| all[i].clone()).filter(usable).collect();
    (most, all.len())
}

/// Which of the sets of passes to answer with, given which of them fit a flight: the clearest that fits, or the clearest at
/// all when none does. `None` when another that fits shares a pass with it, because then one of the two is a wrong pairing.
fn pick(sets: &[&[usize]], fits: &[bool]) -> Option<usize> {
    let k = fits.iter().position(|f| *f).unwrap_or(0);
    let shares = |s: &[usize]| s.iter().zip(sets[k]).any(|(a, b)| a == b);
    (0..sets.len()).filter(|&i| i != k && fits[i]).all(|i| !shares(sets[i])).then_some(k)
}

/// One pass of each recording that can be the same aircraft by time: every such set, the clearest first.
fn same_pass(heard: &[Vec<Event>], starts: &[f64], places: &[[f64; 3]]) -> Vec<Vec<usize>> {
    let mut sets: Vec<Vec<usize>> = vec![vec![]];
    for (j, h) in heard.iter().enumerate() {
        let near = |set: &Vec<usize>, k: usize| set.iter().enumerate().all(|(i, &p)| {
            let late = (h[k].fit.best.t_cpa_arrive + starts[j]) - (heard[i][p].fit.best.t_cpa_arrive + starts[i]);
            let d = gap(places[i], places[j]);
            late.abs() <= d / SLOW_MPS.0 + d / SLOW_MPS.1 + 2.0
        });
        sets = sets.iter().flat_map(|s| (0..h.len()).filter(|&k| near(s, k)).map(|k| [s.as_slice(), &[k]].concat()).collect::<Vec<_>>()).collect();
    }
    let clear = |s: &Vec<usize>| s.iter().zip(heard).map(|(&k, h)| h[k].snr).fold(f64::MAX, f64::min);
    sets.sort_by(|a, b| clear(b).total_cmp(&clear(a)));
    sets
}

/// The rest note the tracker took for the engine's lowest.
fn note(e: &Event) -> f64 {
    e.fit.best.f0 / f64::from(e.ridge_harmonic.max(1))
}

/// The tracker may take another harmonic for the lowest: brings a rest note `f` to `to` by a ratio of small numbers.
fn ratio(f: f64, to: f64) -> f64 {
    let ratios = (1..=6).flat_map(|p| (1..=6).map(move |q| f64::from(p) / f64::from(q)));
    ratios.min_by(|a, b| (a * f / to).ln().abs().total_cmp(&(b * f / to).ln().abs())).unwrap_or(1.0)
}

/// The middle of each second of a pass, on the common clock.
fn curve(e: &Event, start: f64, scale: f64) -> Curve {
    let k = scale / f64::from(e.ridge_harmonic.max(1));
    let mut points: Vec<(f64, f64)> = e.ridge.t.iter().copied().zip(e.ridge.f_hz.iter().copied()).collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = Curve::default();
    for second in points.chunk_by(|a, b| a.0.floor() == b.0.floor()) {
        let mut v = second.to_vec();
        v.sort_by(|a, b| a.1.total_cmp(&b.1));
        let (t, f) = v[v.len() / 2];
        out.t.push(t + start);
        out.f_hz.push(f * k);
    }
    out
}

fn gap(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Metres per degree of latitude and longitude at the origin.
fn degree(origin: (f64, f64)) -> (f64, f64) {
    let (m, n) = radii_of_curvature(origin.0);
    (m.to_radians(), n.to_radians() * origin.0.to_radians().cos())
}

fn metres(origin: (f64, f64), lat: f64, lon: f64) -> [f64; 2] {
    let (north, east) = degree(origin);
    [crate::geo::wrap_lon(lon - origin.1) * east, (lat - origin.0) * north]
}

/// [lon, lat], as GeoJSON has it.
fn lon_lat(origin: (f64, f64), e: f64, n: f64) -> [f64; 2] {
    let (north, east) = degree(origin);
    [crate::geo::wrap_lon(origin.1 + e / east), origin.0 + n / north]
}

/// A flight for the page. Times are seconds into the first recording; `±` values are 90 % intervals.
fn flight(f: &Flight, origin: (f64, f64), places: &[[f64; 3]], start: f64, span: (f64, f64)) -> Value {
    const SD_90: f64 = 1.645;
    let steps = ((span.1 - span.0) / 2.0).ceil().max(1.0) as usize;
    let times: Vec<f64> = (0..=steps).map(|i| span.0 + (span.1 - span.0) * i as f64 / steps as f64).collect();
    let track: Vec<[f64; 3]> = times.iter().map(|t| { let [e, n, u] = f.at(*t); let [lon, lat] = lon_lat(origin, e, n); [lon, lat, u] }).collect();
    let [a, b, c] = f.spread;
    // Cholesky factor of the covariance, scaled to the 90 % region.
    let (l, k) = (a.max(1e-9).sqrt(), CHI2_90_2.sqrt());
    let (m, r) = (b / l, (c - b * b / (l * l)).max(0.0).sqrt());
    let region: Vec<[f64; 2]> = (0..=48).map(|i| { let (s, q) = (f64::from(i % 48) / 48.0 * std::f64::consts::TAU).sin_cos(); lon_lat(origin, f.east_m + k * l * q, f.north_m + k * (m * q + r * s)) }).collect();
    let nearest: Vec<Value> = places.iter().map(|p| {
        let [e, n, u] = [f.east_m - p[0], f.north_m - p[1], f.height_m - p[2]];
        let t = -(e * f.ve + n * f.vn + u * f.climb_mps) / (f.speed().powi(2) + f.climb_mps.powi(2));
        let at = f.at(f.t + t);
        json!({ "distance_m": gap(at, *p).hypot(at[2] - p[2]), "at_s": f.t + t - start })
    }).collect();
    json!({
        "speed_mps": f.speed(), "speed_pm": SD_90 * f.speed_sd_mps,
        "heading_deg": f.heading_deg(), "heading_pm": SD_90 * f.heading_sd_deg,
        // Far to the side the height hardly changes the sound, and then none is claimed.
        "height_m": f.height_known().then_some(f.height_m), "height_pm": f.height_known().then(|| f.height_reach_m()),
        "drawn_height_m": f.height_m,
        "reach_m": f.reach_m(), "at_s": f.t - start, "nearest": nearest,
        "region": region, "times": times.iter().map(|t| t - start).collect::<Vec<_>>(), "track": track,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noisy(seconds: usize, at: f64) -> Audio {
        let mut rng = crate::sim::noise::Pcg::new(3);
        let mut samples: Vec<f32> = (0..8000 * seconds).map(|_| 0.01 * rng.gauss() as f32).collect();
        for k in 0..400 {
            samples[(at * 8000.0) as usize + k] += 0.6 * rng.gauss() as f32 * (-(k as f32) / 90.0).exp();
        }
        Audio { sample_rate: 8000, samples }
    }

    #[test]
    fn a_clap_is_found_to_a_few_milliseconds() {
        let a = noisy(10, 4.321);
        for near in [3.2, 4.3, 5.6] {
            assert!((clap(&a, near).unwrap() - 4.321).abs() < 0.006, "{near}");
        }
        assert!(clap(&a, 8.0).unwrap_err().to_string().contains("no clap stands out"));
        assert!(clap(&a, 20.0).unwrap_err().to_string().contains("10.0 s long"));
    }

    #[test]
    fn only_a_clap_counts_as_one() {
        // BUG-20261226-64: a tick far too quiet to hear, and a gap of one sample.
        let mut quiet = Audio { sample_rate: 8000, samples: vec![0.0; 80_000] };
        quiet.samples[40_000] = 1e-5;
        assert!(clap(&quiet, 5.0).unwrap_err().to_string().contains("too quiet"));
        quiet.samples[40_000] = 0.8;
        assert!(clap(&quiet, 5.0).unwrap_err().to_string().contains("not a clap"));
        // BUG-20261226-65: this overflowed.
        assert!(clap(&noisy(10, 4.321), 999_999_999_999_999.0).unwrap_err().to_string().contains("10.0 s long"));
        assert!(clap(&quiet, -1.0).is_err());
    }

    #[test]
    fn passes_are_paired_the_way_that_fits() {
        // BUG-20261226-63: the clearest set can be a wrong pairing, and hid the one that fits.
        let sets: [&[usize]; 4] = [&[0, 1], &[0, 0], &[1, 1], &[1, 0]];
        assert_eq!(pick(&sets, &[false, true, false, false]), Some(1));
        // Two planes, each with a pairing of its own: the clearest.
        assert_eq!(pick(&sets, &[false, true, true, false]), Some(1));
        // The same pass in two flights: one of them is wrong.
        assert_eq!(pick(&sets, &[true, true, false, false]), None);
        assert_eq!(pick(&sets, &[false; 4]), Some(0));
    }

    #[test]
    fn mixed_up_places_are_named() {
        assert_eq!(moved(&["a", "b", "c"], [2, 1, 0]), "the places of “a” and “c” are exchanged");
        assert_eq!(moved(&["a", "b", "c"], [1, 2, 0]), "“a” was made at the place given for “b”, and “b” was made at the place given for “c”, and “c” was made at the place given for “a”");
    }

    #[test]
    fn start_times_may_cross_midnight() {
        let mic = |at_s| Mic { name: String::new(), audio: Audio { sample_rate: 8000, samples: vec![] }, lat: 0.0, lon: 0.0, at_s };
        assert_eq!(starts(&[mic(86_390.5), mic(5.0), mic(86_380.0)], Clocks::Times).unwrap(), [0.0, 14.5, -10.5]);
    }

    #[test]
    fn what_was_never_tried_is_refused() {
        let mic = |lat, at_s| Mic { name: "a".into(), audio: noisy(4, 1.0), lat, lon: -83.0, at_s };
        let says = |m: &[Mic], c| find(m, c).unwrap_err().to_string();
        assert!(says(&[mic(40.0, 1.0)], Clocks::Clap).contains("two or three"));
        assert!(says(&[mic(40.0, 1.0), mic(40.01, 1.0)], Clocks::Times).contains("third recording"));
        assert!(says(&[mic(40.0, 1.0), mic(40.001, 1.0)], Clocks::Clap).contains("111 m apart"));
        assert!(says(&[mic(40.0, 1.0), mic(40.1, 1.0)], Clocks::Clap).contains("11.1 km apart"));
        // Nothing but noise: no plane, and no error either.
        let v = find(&[mic(40.0, 1.0), mic(40.01, 1.0)], Clocks::Clap).unwrap();
        assert_eq!((&v["status"], v["duration_s"].as_f64(), v["recordings"].as_array().unwrap().len()), (&json!("unknown"), Some(4.0), 2));
    }
}
