//! What a turning aircraft's tone looks like against the path it really flew: when it was closest, how far away, and
//! the pitch the logged path predicts at the reported spot. A straight flyby says none of this for a turning flight.

use crate::events::Event;
use crate::geo::{Vec3, east_north, ecef_to_geodetic};
use crate::output::features::CurveRow;
use crate::physics::{Atmosphere, Emission, emission};
use crate::track::Track;

/// Points kept per drawn curve.
pub(super) const CURVE_POINTS: usize = 160;

/// A flight that turned this much while heard went by on more than one line, which a straight pass never does.
pub const TURNED_DEG: f64 = 60.0;

/// One pass as the matched flight flew it.
#[derive(Clone, Debug)]
pub struct Flown {
    /// Audio seconds at which the sound from the nearest heard point of the path arrived.
    pub t_closest_s: f64,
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
    let speed_mps = near.vel.norm();
    let curve = CurveRow { harmonic: e.ridge_harmonic.max(1), ridge: heard.clone(), fit, speed_mps, distance_m: near.range_m, rmse_hz: miss.sqrt(), follows_flight: true };
    Some(Flown { t_closest_s: p[0], turned_deg: turned_deg(on.iter().map(|(_, e)| *e), obs), curve })
}

/// Range of the unwrapped ground heading.
fn turned_deg<'a>(path: impl Iterator<Item = &'a Emission>, obs: Vec3) -> f64 {
    let (east, north) = {
        let g = ecef_to_geodetic(obs);
        east_north(g.lat_deg, g.lon_deg)
    };
    let (mut last, mut lo, mut hi) = (None, 0.0_f64, 0.0_f64);
    for e in path {
        let h = e.vel.dot(east).atan2(e.vel.dot(north)).to_degrees();
        let h = last.map_or(h, |l: f64| l + (h - l + 180.0).rem_euclid(360.0) - 180.0);
        (lo, hi) = if last.is_none() { (h, h) } else { (lo.min(h), hi.max(h)) };
        last = Some(h);
    }
    hi - lo
}
