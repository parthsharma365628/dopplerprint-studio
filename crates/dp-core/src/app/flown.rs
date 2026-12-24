//! What a turning aircraft's tone looks like against the path it really flew: when it was closest, how far away, and
//! the pitch the logged path predicts at the reported spot. A straight flyby says none of this for a turning flight.

use crate::events::Event;
use crate::geo::{Vec3, east_north, ecef_to_geodetic};
use crate::output::features::CurveRow;
use crate::physics::cpa::approaches;
use crate::physics::{Atmosphere, Emission, emission};
use crate::track::Track;

/// Points kept per drawn curve.
pub(super) const CURVE_POINTS: usize = 160;

/// A flight that turned this much while heard went by on more than one line, which a straight pass never does.
pub const TURNED_DEG: f64 = 60.0;

/// Slower than this (m/s) over the ground, as when hovering, a heading means nothing.
const MIN_HEADING_MPS: f64 = 5.0;

/// One pass as the matched flight flew it.
#[derive(Clone, Debug)]
pub struct Flown {
    /// Audio seconds at which the sound from the nearest heard point of the path arrived.
    pub t_closest_s: f64,
    /// Median engine note (Hz, at `ridge_harmonic`) once the path's Doppler is taken out.
    pub note_hz: f64,
    /// How far (degrees) the flight's heading ranged while it was heard.
    pub turned_deg: f64,
    pub curve: CurveRow,
}

/// `None` when the path covers less than two points of the tone.
pub fn flown(e: &Event, track: &Track, obs: Vec3, atm: &Atmosphere, start_unix: f64) -> Option<Flown> {
    let step = e.ridge.t.len().div_ceil(CURVE_POINTS).max(1);
    let heard: Vec<[f64; 2]> = e.ridge.t.iter().zip(&e.ridge.f_hz).step_by(step).map(|(&t, &f)| [t, f]).collect();
    let times: Vec<f64> = heard.iter().map(|p| p[0] + start_unix).collect();
    let path: Vec<_> = emission::emissions(track, obs, &times, atm).collect();
    let on: Vec<([f64; 2], &Emission)> = heard.iter().zip(&path).filter_map(|(&p, e)| Some((p, e.as_ref()?))).collect();
    if on.len() < 2 {
        return None;
    }
    let mut note: Vec<f64> = on.iter().map(|(p, e)| p[1] / e.factor).collect();
    note.sort_by(f64::total_cmp);
    let note = note[note.len() / 2];
    let fit: Vec<[f64; 2]> = on.iter().map(|(p, e)| [p[0], note * e.factor]).collect();
    let miss = on.iter().zip(&fit).map(|((p, _), q)| (p[1] - q[1]).powi(2)).sum::<f64>() / on.len() as f64;
    let (p, near) = on.iter().min_by(|a, b| a.1.range_m.total_cmp(&b.1.range_m))?;
    // The nearest drawn point can be a step away from the true closest approach.
    let gap = 2.0 * step as f64 * e.ridge.t.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
    // It has to be a moment that was heard: a flight may come closer just after its tone ends.
    let heard_tau = (on[0].1.tau, on[on.len() - 1].1.tau);
    let window = ((near.tau - gap).max(heard_tau.0), (near.tau + gap).min(heard_tau.1));
    let cpa = approaches(track, obs, atm, near.range_m, window).into_iter().min_by(|a, b| a.slant_m.total_cmp(&b.slant_m));
    let (t_closest_s, distance_m, speed_mps) =
        cpa.map_or((p[0], near.range_m, near.vel.norm()), |c| (c.t_arrive - start_unix, c.slant_m, track.state_at(c.t_emit).map_or(near.vel.norm(), |s| s.vel.norm())));
    let curve = CurveRow { harmonic: e.ridge_harmonic.max(1), ridge: heard.clone(), fit, speed_mps, distance_m, rmse_hz: miss.sqrt(), follows_flight: true };
    Some(Flown { t_closest_s, note_hz: note, turned_deg: turned_deg(on.iter().map(|(_, e)| *e), obs), curve })
}

/// Range of the unwrapped ground heading.
fn turned_deg<'a>(path: impl Iterator<Item = &'a Emission>, obs: Vec3) -> f64 {
    let (east, north) = {
        let g = ecef_to_geodetic(obs);
        east_north(g.lat_deg, g.lon_deg)
    };
    let (mut last, mut lo, mut hi) = (None, 0.0_f64, 0.0_f64);
    for e in path {
        let (ve, vn) = (e.vel.dot(east), e.vel.dot(north));
        if ve.hypot(vn).partial_cmp(&MIN_HEADING_MPS) != Some(std::cmp::Ordering::Greater) {
            continue;
        }
        let h = ve.atan2(vn).to_degrees();
        let h = last.map_or(h, |l: f64| l + (h - l + 180.0).rem_euclid(360.0) - 180.0);
        (lo, hi) = if last.is_none() { (h, h) } else { (lo.min(h), hi.max(h)) };
        last = Some(h);
    }
    hi - lo
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{Ridge, fit_cv};
    use crate::geo::{Geodetic, geodetic_to_ecef};
    use crate::physics::cv::StraightLine;

    #[test]
    fn the_closest_point_was_heard() {
        let obs = geodetic_to_ecef(Geodetic { lat_deg: 40.0, lon_deg: -83.0, h_ell_m: 200.0 });
        let (east, north) = east_north(40.0, -83.0);
        // Closest at 60 s, heard a second or so later.
        let line = StraightLine { obs, dir: east, offset: north * 500.0, speed: 50.0, t_cpa_emit: 60.0, half_span_s: 60.0, dt: 1.0 };
        let track = line.track("passing");
        let until = |end: f64| {
            let t: Vec<f64> = (0..).map(|i| 20.0 + f64::from(i)).take_while(|&t| t <= end).collect();
            let n = t.len();
            let ridge = Ridge { t, f_hz: vec![100.0; n], snr: vec![1.0; n] };
            let fit = fit_cv(&ridge, 343.0);
            let e = Event { id: 0, ridge, harmonics: vec![1], fit, ridge_harmonic: 1, snr: 10.0, pass_p: 1.0, fit_span: None };
            flown(&e, &track, obs, &Atmosphere::default(), 0.0).unwrap()
        };
        let whole = until(100.0);
        assert!((whole.t_closest_s - 61.5).abs() < 0.1 && (whole.curve.distance_m - 500.0).abs() < 1.0, "{whole:?}");
        // The tone ends just before the closest approach, so its last point is the nearest one heard.
        let cut = until(60.0);
        assert!((cut.t_closest_s - 60.0).abs() < 1e-6 && cut.curve.distance_m > 500.0, "{cut:?}");
    }

    #[test]
    fn a_hover_is_not_a_turn() {
        let obs = geodetic_to_ecef(Geodetic { lat_deg: 40.0, lon_deg: -83.0, h_ell_m: 200.0 });
        let (east, north) = east_north(40.0, -83.0);
        let going = |v: Vec3| Emission { tau: 0.0, pos: obs, vel: v, range_m: 0.0, factor: 1.0 };
        let deg = |v: &[Vec3]| turned_deg(v.iter().map(|v| going(*v)).collect::<Vec<_>>().iter(), obs);
        let still = Vec3 { x: 0.0, y: 0.0, z: 0.0 };
        assert!(deg(&[north * -50.0, still, north * -50.0]) < 1e-6, "a stop has no heading");
        assert!((deg(&[north * 50.0, east * 50.0, north * -50.0]) - 180.0).abs() < 1e-6);
    }
}
