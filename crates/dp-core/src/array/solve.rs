//! From recordings to a flight with its uncertainty, or to "can't tell".

use super::lm::{Fit, inverse, minimise};
use super::model::{EAST, FLIGHT, HEIGHT, METRES, MPS, Model, NORTH, NOTE, SHARE, VE, VN};
use super::start::{guesses, rough};
use super::{CHI2_90_2, Curve, Flight, Outcome, Recording, Trust, Why};

/// Flights within this much of the best `cost` are real alternatives (a likelihood ratio of about 90).
pub(super) const RIVAL: f64 = 9.0;
/// Mean squared misfit above which no straight flight explains the curves.
const MISFIT: f64 = 1.5;
/// Most the clocks, places, wind and climb may strain `Trust` together, as a sum of squares. Left to `MISFIT` alone,
/// hundreds of curve points hide a clock that is seconds off.
const STRAIN: f64 = 25.0;
/// Widest useful 90 % region.
const WIDE_M: f64 = 500.0;
const MIN_POINTS: usize = 20;

/// Error of a traced note, as a share of it: what a parabola through 11 neighbours leaves. Widened because a tracker's
/// errors last a few seconds, so neighbours say less than their number suggests.
fn roughness(c: &Curve) -> f64 {
    const HALF: usize = 5;
    const LASTING: f64 = 1.5;
    let mut left: Vec<f64> = (HALF..c.t.len().saturating_sub(HALF))
        .step_by(2)
        .filter_map(|i| {
            let near = i - HALF..=i + HALF;
            let span = 0.5 * (c.t[i + HALF] - c.t[i - HALF]);
            let miss = |x: &[f64]| -> Vec<f64> {
                near.clone().map(|k| { let u = (c.t[k] - c.t[i]) / span; 1e3 * (c.f_hz[k] / c.f_hz[i] - 1.0) - x[0] - u * (x[1] + u * x[2]) }).collect()
            };
            let fit = minimise(miss, vec![0.0; 3], 3);
            (span < 4.0 * HALF as f64).then(|| (fit.cost / (2 * HALF + 1 - 3) as f64).sqrt() * 1e-3)
        })
        .collect();
    left.sort_by(f64::total_cmp);
    LASTING * left.get(left.len() / 2).copied().unwrap_or(1e-3)
}

fn flight(m: &Model, fit: &Fit, misfit: f64) -> Option<Flight> {
    let n = fit.x.len();
    let cov = inverse(&fit.normal, n)?;
    let widen = misfit.max(1.0);
    let c = |i: usize, j: usize| cov[i * n + j] * widen;
    let s = m.state(&fit.x);
    let v = s.vel[0].hypot(s.vel[1]);
    let (e, k) = (s.vel[0] / v, s.vel[1] / v);
    let along = |a: f64, b: f64| (a * a * c(VE, VE) + 2.0 * a * b * c(VE, VN) + b * b * c(VN, VN)).max(0.0).sqrt() * MPS;
    Some(Flight {
        t: m.t,
        east_m: s.pos[0],
        north_m: s.pos[1],
        height_m: s.pos[2],
        ve: s.vel[0],
        vn: s.vel[1],
        climb_mps: s.vel[2],
        f0_hz: m.f_ref * (1.0 + fit.x[NOTE] * SHARE),
        spread: [c(EAST, EAST), c(EAST, NORTH), c(NORTH, NORTH)].map(|v| v * METRES * METRES),
        height_sd_m: s.pos[2] * c(HEIGHT, HEIGHT).sqrt(),
        speed_sd_mps: along(e, k),
        heading_sd_deg: (along(k, -e) / v).to_degrees(),
        cost: fit.cost,
    })
}

/// Widens the region just enough to reach `shift` from its middle.
fn cover(f: &mut Flight, [e, n]: [f64; 2]) {
    let [a, b, c] = f.spread;
    f.spread = [a + e * e / CHI2_90_2, b + e * n / CHI2_90_2, c + n * n / CHI2_90_2];
}

/// Follows the flight to other heights as long as the recordings allow, and widens `f` to cover them. The distance to a
/// microphone is known far better than the angle, so the doubt runs along an arc that a covariance alone cuts short.
fn follow(m: &Model, fit: &Fit, f: &mut Flight, misfit: f64) {
    const STEP: f64 = 0.25;
    const FIRM: f64 = 0.02;
    if f.height_reach_m() < 0.1 * f.height_m {
        return;
    }
    let prior = m.heard();
    let held = |target: f64| move |x: &[f64]| {
        let mut r = m.residuals(x);
        r[prior] = (x[HEIGHT] - target) / FIRM;
        r
    };
    let mid = m.rec.middle();
    let best = fit.cost - fit.residuals[prior].powi(2);
    let (mut shift, mut higher) = ([0.0f64; 2], 0.0f64);
    for way in [-STEP, STEP] {
        let mut x = fit.x.clone();
        for _ in 0..12 {
            let old = m.state(&x).pos;
            x[HEIGHT] += way;
            // Start on the arc that keeps the distance to the middle of the microphones.
            let (gap, up) = ([old[0] - mid[0], old[1] - mid[1]], m.state(&x).pos[2]);
            let (was, now) = (gap[0].hypot(gap[1]), gap[0].powi(2) + gap[1].powi(2) + old[2].powi(2) - up * up);
            if was > 1.0 && now > 0.0 {
                let more = now.sqrt() / was - 1.0;
                x[EAST] += gap[0] * more / METRES;
                x[NORTH] += gap[1] * more / METRES;
            }
            let next = minimise(held(x[HEIGHT]), x, 15);
            if next.cost > best + CHI2_90_2 * misfit.max(1.0) {
                break;
            }
            x = next.x;
            let p = m.state(&x).pos;
            let d = [p[0] - f.east_m, p[1] - f.north_m];
            if d[0].hypot(d[1]) > shift[0].hypot(shift[1]) {
                shift = d;
            }
            higher = higher.max((p[2] - f.height_m).abs());
        }
    }
    cover(f, shift);
    f.height_sd_m = f.height_sd_m.max(higher / 1.645);
}

/// Same flight: close in place and way, or inside the other's own doubt.
fn same(a: &Flight, b: &Flight) -> bool {
    let wide = Flight { spread: a.spread.map(|s| s * 3.0), ..*a };
    let turn = (a.ve - b.ve).hypot(a.vn - b.vn);
    let gap = (a.east_m - b.east_m).hypot(a.north_m - b.north_m);
    turn < 0.35 * a.speed() && (gap < 60.0 || wide.holds(b.east_m, b.north_m))
}

pub fn locate(rec: &Recording, trust: &Trust) -> Outcome {
    if !rec.fits_together() {
        return Outcome::CantTell(Why::BadInput, vec![]);
    }
    if rec.curves.iter().filter(|c| c.t.len() >= MIN_POINTS).count() < 2 {
        return Outcome::CantTell(Why::TooLittleHeard, vec![]);
    }
    let r = rough(rec);
    let noise = rec.curves.iter().map(|c| roughness(c).max(trust.note)).collect();
    let model = Model::new(rec, trust, noise, r.t, r.f0);
    let mut fits: Vec<Fit> = guesses(rec, trust, &r, 10)
        .into_iter()
        .map(|mut x| {
            x.resize(model.size(), 0.0);
            debug_assert!(x.len() > FLIGHT);
            minimise(|p| model.residuals(p), x, 30)
        })
        .collect();
    fits.sort_by(|a, b| a.cost.total_cmp(&b.cost));
    let misfit = fits[0].cost / model.heard() as f64;
    let mut found: Vec<Flight> = vec![];
    for fit in fits.iter().filter(|f| f.cost < fits[0].cost + RIVAL * misfit.max(1.0)) {
        let Some(mut f) = flight(&model, fit, misfit) else { continue };
        match found.iter_mut().find(|o| same(o, &f)) {
            Some(o) if !o.holds(f.east_m, f.north_m) => cover(o, [f.east_m - o.east_m, f.north_m - o.north_m]),
            Some(_) => {}
            None => {
                follow(&model, fit, &mut f, misfit);
                found.push(f);
            }
        }
    }
    if misfit > MISFIT || model.strain(&fits[0].x) > STRAIN {
        return Outcome::CantTell(Why::NoStraightFlight, found);
    }
    if rec.curves.iter().filter(|c| c.t.len() >= MIN_POINTS).count() < 3 && !rec.arrivals_check_clocks(MIN_POINTS) && !trust.clocks_checked {
        return Outcome::CantTell(Why::ClocksUnchecked, found);
    }
    match found.len() {
        0 => Outcome::CantTell(Why::TooWide, found),
        _ if found.iter().any(|f| f.reach_m() > WIDE_M) => Outcome::CantTell(Why::TooWide, found),
        1 => Outcome::Located(found[0]),
        _ => Outcome::Several(found),
    }
}
