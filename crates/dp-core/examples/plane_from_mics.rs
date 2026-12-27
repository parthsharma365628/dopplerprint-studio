//! Measures `array::locate` on simulated passes: `cargo run --release -p dp-core --example plane_from_mics -- [passes] [seed]`.
//! Prints one Markdown row per condition. With a third argument: `height` shows when the height can be told, `page` the ways the
//! app lines recordings up, `swaps` what happens when places are mixed up. See docs/research/plane_from_microphones_2026-12-25.md.

use std::sync::atomic::{AtomicUsize, Ordering};

use dp_core::app::plane::Clocks;
use dp_core::array::mixup::mixup;
use dp_core::array::simulate::{Faults, Path, record};
use dp_core::array::{Curve, Flight, Outcome, Trust, Why, solve::locate};
use dp_core::sim::noise::Pcg;

#[derive(Clone, Copy, PartialEq)]
enum Case {
    Fair,
    Turn(f64),
    Climb(f64),
    Clocks,
    InLine,
    TwoPlanes,
    /// Every microphone could hear both, and its tracker follows the nearer one at each moment.
    TwoMixed,
}

struct Row {
    name: String,
    mics: usize,
    case: Case,
    faults: Faults,
    trust: Trust,
}

#[derive(Default, Clone)]
struct One {
    verdict: &'static str,
    /// Of the answer, or of the nearest alternative.
    place: f64,
    height: f64,
    speed: f64,
    heading: f64,
    inside: bool,
    /// Every returned flight is over 500 m off and leaves the truth out of its region.
    wrong: bool,
    height_inside: bool,
    height_known: bool,
    /// Error of the height as a share of it, with one well-chosen alternative.
    share: f64,
    /// Horizontal distance of the pass over its height.
    aside: f64,
    /// Angle between the track and the line through the first two microphones (0–90°).
    across: f64,
}

fn checked() -> Trust {
    Trust { clocks_checked: true, ..Default::default() }
}

/// What `app::plane` meets: recordings lined up by a clap they all hold, or by start times good to about half a second.
fn page_rows() -> Vec<Row> {
    let mut rows = vec![];
    for (mics, by, clock_s) in [(3, Clocks::Clap, 0.02), (2, Clocks::Clap, 0.02), (3, Clocks::Times, 0.3), (3, Clocks::Times, 0.5), (3, Clocks::Times, 1.0)] {
        let trust = by.trust();
        let faults = Faults { clock_s, ..Default::default() };
        let how = if by == Clocks::Clap { "clap".to_string() } else { format!("start times, {clock_s} s off") };
        let mut add = |name: &str, case: Case, faults: Faults| rows.push(Row { name: format!("{how}: {name}"), mics, case, faults, trust });
        add("ordinary", Case::Fair, faults);
        add("places 15 m off", Case::Fair, Faults { mic_m: 15.0, ..faults });
        add("control: turn 1°/s", Case::Turn(1.0), faults);
        add("control: clocks 2–20 s off", Case::Clocks, faults);
        add("control: one microphone hears another aircraft", Case::TwoPlanes, faults);
        add("control: two aircraft, each microphone follows the nearer", Case::TwoMixed, faults);
    }
    rows
}

fn spin(rng: &mut Pcg, lo: f64, hi: f64) -> f64 {
    lo + (hi - lo) * rng.uniform()
}

fn mics(n: usize, in_line: bool, rng: &mut Pcg) -> Vec<[f64; 3]> {
    loop {
        let side = spin(rng, 500.0, 2000.0);
        let turn = spin(rng, 0.0, std::f64::consts::TAU);
        let along = |a: f64, r: f64| [r * (turn + a).sin(), r * (turn + a).cos(), 0.0];
        let mut m = vec![[0.0; 3], along(0.0, side)];
        if n == 3 {
            m.push(if in_line { along(0.0, side * spin(rng, 0.35, 0.65)) } else { along(spin(rng, 0.7, 2.2), spin(rng, 500.0, 2000.0)) });
        }
        let far = |a: [f64; 3], b: [f64; 3]| (a[0] - b[0]).hypot(a[1] - b[1]);
        if n == 3 && !in_line && !(500.0..=2000.0).contains(&far(m[1], m[2])) {
            continue;
        }
        let c = [0, 1].map(|i| m.iter().map(|p| p[i]).sum::<f64>() / n as f64);
        return m.into_iter().map(|p| [p[0] - c[0], p[1] - c[1], 0.0]).collect();
    }
}

fn path(case: Case, rng: &mut Pcg) -> Path {
    let sign = if rng.uniform() < 0.5 { -1.0 } else { 1.0 };
    Path {
        speed: spin(rng, 40.0, 90.0),
        heading_deg: spin(rng, 0.0, 360.0),
        height_m: 200.0 * 10f64.powf(rng.uniform()),
        offset_m: spin(rng, -2000.0, 2000.0),
        climb_mps: if let Case::Climb(v) = case { v * sign } else { 0.0 },
        turn_dps: if let Case::Turn(v) = case { v * sign } else { 0.0 },
        turn_from: spin(rng, -25.0, 5.0),
    }
}

fn judge(f: &Flight, p: &Path) -> One {
    let at = p.at(f.t);
    let next = p.at(f.t + 0.1);
    let (ve, vn) = ((next[0] - at[0]) * 10.0, (next[1] - at[1]) * 10.0);
    let turn = (f.heading_deg() - ve.atan2(vn).to_degrees() + 540.0).rem_euclid(360.0) - 180.0;
    One {
        place: (f.east_m - at[0]).hypot(f.north_m - at[1]),
        height: (f.height_m - at[2]).abs(),
        speed: (f.speed() - ve.hypot(vn)).abs(),
        heading: turn.abs(),
        inside: f.holds(at[0], at[1]),
        height_inside: (f.height_m - at[2]).abs() <= f.height_reach_m(),
        height_known: f.height_known(),
        share: 100.0 * (f.height_m - at[2]).abs() / at[2],
        ..Default::default()
    }
}

fn one(row: &Row, seed: u64) -> One {
    let mut rng = Pcg::new(seed);
    let places = mics(row.mics, row.case == Case::InLine, &mut rng);
    let mut paths = vec![path(row.case, &mut rng)];
    let f0 = spin(&mut rng, 60.0, 110.0);
    let mut clocks = vec![0.0; row.mics];
    match row.case {
        Case::Clocks => clocks[1..].iter_mut().for_each(|c| *c = spin(&mut rng, 2.0, 20.0) * if rng.uniform() < 0.5 { -1.0 } else { 1.0 }),
        Case::TwoPlanes | Case::TwoMixed => paths.push(path(Case::Fair, &mut rng)),
        _ => {}
    }
    let mut same = rng.clone();
    let mut rec = record(&paths, f0, &places, &clocks, &row.faults, &mut rng);
    if row.case == Case::TwoMixed {
        // The same air, clocks and errors for the second aircraft, whose engine turns 3 % faster.
        rec = record(&paths[..1], f0, &places, &clocks, &row.faults, &mut same.clone());
        let other = record(&paths[1..], 1.03 * f0, &places, &clocks, &row.faults, &mut same);
        for (j, place) in places.iter().enumerate() {
            let far = |p: &Path, t: f64| { let q = p.at(t); (q[0] - place[0]).hypot(q[1] - place[1]).hypot(q[2]) };
            let near = |c: &Curve, one: bool| -> Vec<(f64, f64)> { c.t.iter().copied().zip(c.f_hz.iter().copied()).filter(|(t, _)| (far(&paths[0], *t) <= far(&paths[1], *t)) == one).collect() };
            let mut both = [near(&rec.curves[j], true), near(&other.curves[j], false)].concat();
            both.sort_by(|a, b| a.0.total_cmp(&b.0));
            both.dedup_by_key(|p| p.0);
            rec.curves[j] = Curve { t: both.iter().map(|p| p.0).collect(), f_hz: both.iter().map(|p| p.1).collect() };
        }
        rec.lags.clear();
    }
    let p = &paths[0];
    let (verdict, found) = match locate(&rec, &row.trust) {
        Outcome::Located(f) => ("one", vec![f]),
        Outcome::Several(f) => ("several", f),
        Outcome::CantTell(Why::TooWide, _) => ("wide", vec![]),
        Outcome::CantTell(Why::NoStraightFlight, _) => ("misfit", vec![]),
        Outcome::CantTell(Why::TooLittleHeard | Why::ClocksUnchecked | Why::BadInput, _) => ("little", vec![]),
    };
    // With two aircraft, either is a right answer.
    let truths: &[Path] = if row.case == Case::TwoMixed { &paths } else { &paths[..1] };
    let off = |f: &Flight| truths.iter().all(|p| { let o = judge(f, p); o.place > 500.0 && !o.inside });
    let wrong = !found.is_empty() && found.iter().all(off);
    let near = found.iter().map(|f| judge(f, p)).min_by(|a, b| a.place.total_cmp(&b.place)).unwrap_or_default();
    let line = (places[1][0] - places[0][0]).atan2(places[1][1] - places[0][1]).to_degrees();
    let across = (p.heading_deg - line).to_radians().sin().abs().asin().to_degrees();
    One { verdict, wrong, aside: p.offset_m.abs() / p.height_m, across, ..near }
}

fn point(v: &mut [f64], q: f64) -> String {
    v.sort_by(f64::total_cmp);
    v.get(((v.len() as f64 - 1.0).max(0.0) * q).round() as usize).map_or("–".into(), |x| if *x < 10.0 { format!("{x:.1}") } else { format!("{x:.0}") })
}

fn run(row: &Row, passes: usize, seed: u64) -> Vec<One> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut out = vec![];
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= passes {
                return out;
            }
            out.push(one(row, seed + i as u64));
        }
    };
    std::thread::scope(|s| {
        let jobs: Vec<_> = (0..std::thread::available_parallelism().map_or(4, |n| n.get())).map(|_| s.spawn(work)).collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
    })
}

type Bin = (&'static str, fn(&One) -> bool);

fn heights(passes: usize, seed: u64) {
    let bins: [Bin; 7] = [
        ("passes within 1 height", |o| o.aside < 1.0),
        ("1–2 heights aside", |o| (1.0..2.0).contains(&o.aside)),
        ("2–4 heights aside", |o| (2.0..4.0).contains(&o.aside)),
        ("over 4 heights aside", |o| o.aside >= 4.0),
        ("track within 15° of the first two microphones' line", |o| o.across < 15.0),
        ("15–45°", |o| (15.0..45.0).contains(&o.across)),
        ("45–90°", |o| o.across >= 45.0),
    ];
    println!("| Mics | Pass | Passes | Answered | Height given, of those | Height error % (50/90 %), given | Height error % (50/90 %), all answered |\n|---|---|---|---|---|---|---|");
    for mics in [3, 2] {
        let all = run(&Row { name: String::new(), mics, case: Case::Fair, faults: Faults::default(), trust: checked() }, passes, seed);
        for (name, f) in bins {
            let here: Vec<&One> = all.iter().filter(|o| f(o)).collect();
            let told: Vec<&&One> = here.iter().filter(|o| o.verdict == "one" || o.verdict == "several").collect();
            let mut any: Vec<f64> = told.iter().map(|o| o.share).collect();
            let mut given: Vec<f64> = told.iter().filter(|o| o.height_known).map(|o| o.share).collect();
            println!(
                "| {mics} | {name} | {} | {:.0} % | {:.0} % | {} / {} | {} / {} |",
                here.len(), 100.0 * told.len() as f64 / here.len() as f64, 100.0 * given.len() as f64 / told.len() as f64,
                point(&mut given, 0.5), point(&mut given, 0.9), point(&mut any, 0.5), point(&mut any, 0.9)
            );
        }
    }
}

/// What `array::mixup` says about the places as they were, with two of them exchanged, and with all three moved.
fn swaps(passes: usize, seed: u64) {
    println!("| Condition | Places | Refused by the fit | Refused as mixed up | Answered with a note | Answered without one |\n|---|---|---|---|---|---|");
    let d = Faults::default();
    for (name, by, faults) in [
        ("clap", Clocks::Clap, Faults { clock_s: 0.02, ..d }),
        ("clap, places 15 m off", Clocks::Clap, Faults { clock_s: 0.02, mic_m: 15.0, ..d }),
        ("start times, 0.5 s off", Clocks::Times, Faults { clock_s: 0.5, ..d }),
    ] {
        for (how, orders) in [("right", vec![[0, 1, 2]]), ("two exchanged", vec![[1, 0, 2], [2, 1, 0], [0, 2, 1]]), ("all three moved", vec![[1, 2, 0], [2, 0, 1]])] {
            let next = AtomicUsize::new(0);
            let work = || {
                let mut n = [0usize; 4];
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= passes {
                        return n;
                    }
                    let mut rng = Pcg::new(seed + i as u64);
                    let (places, p, f0) = (mics(3, false, &mut rng), path(Case::Fair, &mut rng), spin(&mut rng, 60.0, 110.0));
                    let order: [usize; 3] = orders[i % orders.len()];
                    let mut rec = record(&[p], f0, &places, &[0.0; 3], &faults, &mut rng);
                    rec.mics = order.map(|k| rec.mics[k]).to_vec();
                    n[match locate(&rec, &by.trust()) {
                        Outcome::CantTell(..) => 0,
                        Outcome::Located(Flight { cost, .. }) => said(&rec, &by.trust(), cost),
                        Outcome::Several(f) => said(&rec, &by.trust(), f.iter().map(|f| f.cost).fold(f64::MAX, f64::min)),
                    }] += 1;
                }
            };
            let n = std::thread::scope(|s| {
                let jobs: Vec<_> = (0..std::thread::available_parallelism().map_or(4, |n| n.get())).map(|_| s.spawn(work)).collect();
                jobs.into_iter().map(|j| j.join().unwrap()).fold([0; 4], |a, b| [0, 1, 2, 3].map(|k| a[k] + b[k]))
            });
            println!("| {name} | {how} | {} |", n.map(|k| format!("{:.0} %", 100.0 * k as f64 / passes as f64)).join(" | "));
        }
    }
}

fn said(rec: &dp_core::array::Recording, trust: &Trust, cost: f64) -> usize {
    mixup(rec, trust, cost).map_or(3, |m| if m.better { 1 } else { 2 })
}

fn main() {
    let arg = |i: usize, d: u64| std::env::args().nth(i).and_then(|a| a.parse().ok()).unwrap_or(d);
    let (passes, seed) = (arg(1, 200) as usize, arg(2, 1));
    if std::env::args().nth(3).as_deref() == Some("height") {
        return heights(passes, seed * 1_000_000);
    }
    if std::env::args().nth(3).as_deref() == Some("swaps") {
        return swaps(passes, seed * 1_000_000);
    }
    let d = Faults::default();
    let mut rows = vec![];
    for mics in [3, 2] {
        for lags in [false, true] {
            let d = Faults { lags, ..d };
            let mut add = |name: &str, case: Case, faults: Faults| rows.push(Row { name: format!("{name}{}", if lags { ", with arrival times" } else { "" }), mics, case, faults, trust: checked() });
            add("ordinary", Case::Fair, d);
            add("clean", Case::Fair, Faults { trace_hz: 0.03, harmonics: 0.9, clock_s: 0.0, mic_m: 0.0, sound_mps: 0.0, wind_mps: 0.0, wander: 0.0, lag_s: 0.005, ..d });
            add("noisy curves", Case::Fair, Faults { trace_hz: 0.25, ..d });
            add("few harmonics", Case::Fair, Faults { harmonics: 0.25, ..d });
            add("clocks 0 ms", Case::Fair, Faults { clock_s: 0.0, ..d });
            add("clocks 50 ms", Case::Fair, Faults { clock_s: 0.05, ..d });
            add("clocks 100 ms", Case::Fair, Faults { clock_s: 0.1, ..d });
            add("microphones 15 m off", Case::Fair, Faults { mic_m: 15.0, ..d });
            add("wind 8 m/s, sound 5 m/s off", Case::Fair, Faults { wind_mps: 8.0, sound_mps: 5.0, ..d });
            add("engine drifts 0.3 %", Case::Fair, Faults { wander: 0.003, ..d });
            add("control: turn 1°/s", Case::Turn(1.0), d);
            add("control: turn 3°/s", Case::Turn(3.0), d);
            add("control: climb 5 m/s", Case::Climb(5.0), d);
            add("control: clocks 2–20 s off", Case::Clocks, d);
            if mics == 3 {
                add("control: microphones in line", Case::InLine, d);
            }
            add("control: one microphone hears another aircraft", Case::TwoPlanes, d);
            if !lags {
                add("control: two aircraft, each microphone follows the nearer", Case::TwoMixed, d);
            }
        }
    }
    if std::env::args().nth(3).as_deref() == Some("page") {
        rows = page_rows();
    }
    println!("| Mics | Condition | One answer | Several | Too wide | Misfit | Wrong | Place m (50/90 %) | Height m (50/90 %) | Height given | Speed m/s (50/90 %) | Heading ° (50/90 %) | Truth in 90 % place / height |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    for (k, row) in rows.iter().enumerate() {
        let all = run(row, passes, seed * 1_000_000 + k as u64 * 10_000);
        let share = |f: &dyn Fn(&One) -> bool, of: usize| if of == 0 { "–".to_string() } else { format!("{:.0} %", 100.0 * all.iter().filter(|o| f(o)).count() as f64 / of as f64) };
        let given = |o: &One| o.verdict == "one" || o.verdict == "several";
        let n = all.iter().filter(|o| given(o)).count();
        let list = |f: &dyn Fn(&One) -> f64| { let mut v: Vec<f64> = all.iter().filter(|o| given(o)).map(f).collect(); format!("{} / {}", point(&mut v, 0.5), point(&mut v, 0.9)) };
        let known: Vec<&One> = all.iter().filter(|o| given(o) && o.height_known).collect();
        let mut h: Vec<f64> = known.iter().map(|o| o.height).collect();
        println!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} / {} | {} | {} | {} | {} / {} |",
            row.mics, row.name,
            share(&|o| o.verdict == "one", passes), share(&|o| o.verdict == "several", passes), share(&|o| o.verdict == "wide" || o.verdict == "little", passes), share(&|o| o.verdict == "misfit", passes),
            share(&|o| o.wrong, passes),
            list(&|o| o.place), point(&mut h, 0.5), point(&mut h, 0.9), share(&|o| given(o) && o.height_known, n),
            list(&|o| o.speed), list(&|o| o.heading), share(&|o| given(o) && o.inside, n), share(&|o| given(o) && o.height_inside, n),
        );
    }
}
