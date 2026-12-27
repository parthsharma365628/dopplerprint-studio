//! The calibrated part of the locate report: the 90% region (conformal mass q̂ at the fitted temperature)
//! and its modes with their probability. Calibration and its limits: docs/research/calibration_discovered_2026-11-03.md.

use std::collections::HashSet;

use super::report::{offset_to, osm_url};
use crate::eval::coverage::{MIN_MODE_MASS, mirror_of_top};
use crate::eval::distance_m;
use crate::geo::albers::{self, Cell, Xy};
use crate::output::features::{RegionKind, RegionRow};
use crate::search::calibration;
use crate::search::modes::{Mode, answer, modes};
use crate::search::pipeline::{Candidate, Region};
use crate::search::surface::Surface;

pub const NOMINAL: f64 = 0.9;
const MAX_MODES: usize = 4;
/// What counts as the right place when answers are measured (m).
const NEAR_M: f64 = 1000.0;
/// An answer needs at least this much of the probability within `NEAR_M` of it. Chosen on 40 phone clips, tried on other
/// recordings: docs/research/far_spots_2026-12-27.md.
const NEAR_LIKELY: f64 = 0.4;

#[derive(Clone, Debug, serde::Serialize)]
pub struct Posterior {
    /// Nominal coverage of `area_km2` (0.9) and the HPD mass reported for it.
    pub nominal: f64,
    pub hpd_mass: f64,
    /// False when no calibration case covers this many passes: the region is then the raw 90% HPD, or a set mass that
    /// nothing has checked.
    pub calibrated: bool,
    /// How many located recordings that calibration rests on.
    pub cases: usize,
    /// Where q̂ came from: "real", "sim" or "real+sim" recordings.
    pub source: String,
    pub area_km2: f64,
    /// Reported location: probability-weighted centre of the peak's core (`modes::answer`); the peak cell
    /// stays in the report's `location`.
    pub answer: Answer,
    /// Share of the probability of the spots searched that lies within a kilometre of `answer`.
    pub within_1km: f64,
    /// Heaviest first; `[0]` holds the best spot.
    pub modes: Vec<ModeReport>,
    /// False when every pass is one aircraft that did not turn, or that turned but whose mirror is still in the region: one straight pass cannot tell which side of its track the
    /// microphone was on, so the mirror's share is model error, not evidence.
    pub side_resolved: bool,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct ModeReport {
    /// Peak cell of the mode.
    pub lat: f64,
    pub lon: f64,
    /// Probability-weighted centre of the mode.
    pub centroid_lat: f64,
    pub centroid_lon: f64,
    pub probability: f64,
    pub region_km2: f64,
    pub distance_km: f64,
    pub direction: String,
    pub same_aircraft: bool,
    /// The mirror (same flights, other side) of the heaviest mode.
    pub mirror: bool,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Answer {
    pub lat: f64,
    pub lon: f64,
    pub osm_url: String,
    /// Distance from the peak cell (m).
    pub from_peak_m: f64,
}

impl Posterior {
    /// Too much of the probability lies more than a kilometre from the answer to call it found.
    pub fn far_spots(&self) -> bool {
        self.within_1km < NEAR_LIKELY
    }

    pub fn far_spots_message(&self) -> String {
        format!(
            "the sound narrows it down to a likely area of about {:.0} km², not to one spot. Spots more than a kilometre apart in it fit about as well: only {:.0}% of the probability lies within a kilometre of the best one.",
            self.area_km2.max(1.0),
            // Rounded down, so that it never reads as the 40 % it fell short of.
            (100.0 * self.within_1km).floor()
        )
    }

    /// The same for several recordings of one spot. Two flights that flew along one line leave the mirror as open as one
    /// flight does, so the side only counts as settled when the mirror has dropped out of the region.
    pub fn of_several(mut self) -> Self {
        self.side_resolved = self.modes.iter().all(|m| !m.mirror || m.region_km2 == 0.0);
        self
    }
}

/// Leaves inside the region, for the cell layer.
pub struct Inside(pub HashSet<Cell>);

pub fn posterior(ranked: &[Candidate], region: &Region, coarse_step_m: u32, n_events: usize, turned: bool) -> Option<(Posterior, Inside, Vec<RegionRow>)> {
    let cal = calibration::get();
    let s = Surface::new(ranked, region, coarse_step_m);
    if s.leaves.is_empty() {
        return None;
    }
    let stratum = if turned { cal.turning() } else { None }.or_else(|| cal.stratum(n_events));
    let q = stratum.and_then(|s| s.q_hat_at(NOMINAL));
    let hpd_mass = q.unwrap_or(NOMINAL);
    let post = s.posterior(cal.temperature, cal.floor);
    let level = post.level(hpd_mass);
    let m = modes(&s, &post, cal.temperature, cal.persistence_nats, level);
    let total: f64 = m.modes.iter().map(|x| x.mass).sum();
    let mirror = mirror_of_top(&m);
    let top = &m.modes[0];
    let flights: HashSet<&String> = s.tuples[top.tuple as usize].iter().collect();
    let shown: Vec<(usize, &Mode)> =
        m.modes.iter().enumerate().filter(|(k, x)| x.mass >= MIN_MODE_MASS * total || Some(*k) == mirror).take(MAX_MODES).collect();
    let reports = shown
        .iter()
        .map(|&(k, x)| {
            let (d, dir) = offset_to(top.lat, top.lon, x.lat, x.lon);
            ModeReport {
                lat: x.lat,
                lon: x.lon,
                centroid_lat: x.centroid_lat,
                centroid_lon: x.centroid_lon,
                probability: x.mass / total,
                region_km2: x.region_km2,
                distance_km: d / 1000.0,
                direction: dir.into(),
                same_aircraft: x.tuple == top.tuple,
                mirror: Some(k) == mirror,
            }
        })
        .collect();
    let inside: HashSet<Cell> = s.leaves.iter().zip(&post.density).filter(|(_, d)| **d >= level).map(|(l, _)| l.cell).collect();
    let rows = shown
        .iter()
        .filter(|(_, x)| x.region_km2 > 0.0)
        .enumerate()
        .map(|(i, &(k, x))| {
            let cells: Vec<Cell> = s.leaves.iter().enumerate().filter(|(j, l)| m.label[*j] == k && inside.contains(&l.cell)).map(|(_, l)| l.cell).collect();
            RegionRow { rank: i as u32 + 1, kind: RegionKind::Credible90, mass: x.region_mass, area_km2: x.region_km2, ring: hull(&cells) }
        })
        .collect();
    let (lat, lon) = answer(&s, &post, &m, cal.temperature)?;
    // Of what was scored alone: the calibration's floor stands for places that were not.
    let own = |i: usize| (post.density[i] - post.floor_density) * post.area[i];
    let near = |i: usize| { let (a, o) = albers::inverse(s.leaves[i].cell.center()); distance_m(lat, lon, a, o) <= NEAR_M };
    let all: f64 = (0..s.leaves.len()).map(own).sum();
    let within_1km = if all > 0.0 { (0..s.leaves.len()).filter(|&i| near(i)).map(own).sum::<f64>() / all } else { 0.0 };
    let answer = Answer { lat, lon, osm_url: osm_url(lat, lon), from_peak_m: distance_m(lat, lon, ranked[0].lat_deg, ranked[0].lon_deg) };
    let p = Posterior {
        nominal: NOMINAL,
        hpd_mass,
        calibrated: q.is_some() && stratum.is_some_and(|s| s.n > 0),
        cases: stratum.map_or(0, |s| s.n),
        source: stratum.map_or_else(String::new, |s| s.source.clone()),
        area_km2: post.area_above(level),
        answer,
        within_1km,
        modes: reports,
        side_resolved: flights.len() > 1 || turned && mirror.is_none_or(|k| m.modes[k].region_km2 == 0.0),
    };
    Some((p, Inside(inside), rows))
}

/// Convex hull of the cells' corners as a closed (lat, lon) ring: an outline for display; the region
/// itself is the cell set (`in_cr90`) and `area_km2` is its exact area.
fn hull(cells: &[Cell]) -> Vec<[f64; 2]> {
    let mut pts: Vec<(f64, f64)> = cells
        .iter()
        .flat_map(|c| {
            let (s, x, y) = (c.step_m as f64, c.ix as f64 * c.step_m as f64, c.iy as f64 * c.step_m as f64);
            [(x, y), (x + s, y), (x, y + s), (x + s, y + s)]
        })
        .collect();
    pts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    pts.dedup();
    let cross = |o: (f64, f64), a: (f64, f64), b: (f64, f64)| (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0);
    let mut h: Vec<(f64, f64)> = Vec::new();
    for &p in &pts {
        while h.len() >= 2 && cross(h[h.len() - 2], h[h.len() - 1], p) <= 0.0 {
            h.pop();
        }
        h.push(p);
    }
    let lower = h.len() + 1;
    for &p in pts.iter().rev().skip(1) {
        while h.len() >= lower && cross(h[h.len() - 2], h[h.len() - 1], p) <= 0.0 {
            h.pop();
        }
        h.push(p);
    }
    h.iter()
        .map(|&(x, y)| {
            let (lat, lon) = albers::inverse(Xy { x, y });
            [lat, lon]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two spots of one flight 2 km apart on a 200 m grid, the second `gap` points behind.
    fn mirrored(gap: f64, turned: bool) -> Posterior {
        let at = Cell { ix: -10_000, iy: 10_000, step_m: 200 };
        let cand = |dx: i32, dy: i32, score: f64| {
            let cell = Cell { ix: at.ix + dx, iy: at.iy + dy, ..at };
            let (lat_deg, lon_deg) = albers::inverse(cell.center());
            Candidate { cell, lat_deg, lon_deg, score, raw: score, clock: 0.0, track_ids: vec!["a".into()], events: Vec::new(), unexplained: 0, capped: false }
        };
        let mut ranked: Vec<Candidate> = (-15..=15).flat_map(|x| (-15..=15).map(move |y| (x, y))).map(|(x, y)| {
            let peak = |x0: i32, top: f64| top - 8.0 * f64::from((x - x0).pow(2) + y * y).sqrt();
            cand(x, y, peak(-5, 60.0).max(peak(5, 60.0 - gap)).max(0.0))
        }).collect();
        ranked.sort_by(|a, b| b.score.total_cmp(&a.score));
        let (lat_deg, lon_deg) = albers::inverse(at.center());
        posterior(&ranked, &Region { lat_deg, lon_deg, radius_m: 4000.0 }, 200, 1, turned).unwrap().0
    }

    #[test]
    fn a_turn_settles_the_side_only_when_the_mirror_is_ruled_out() {
        assert!(!mirrored(30.0, false).side_resolved, "a straight pass never tells the side");
        assert!(mirrored(30.0, true).side_resolved);
        let p = mirrored(0.5, true);
        assert!(p.modes.iter().any(|m| m.mirror) && !p.side_resolved, "{p:?}");
    }

    #[test]
    fn far_apart_spots_that_fit_as_well_are_no_answer() {
        let clear = mirrored(30.0, false);
        assert!(clear.within_1km > 0.95 && !clear.far_spots(), "{clear:?}");
        let even = mirrored(0.0, false);
        assert!(even.within_1km < 0.55, "{even:?}");
        let less = Posterior { within_1km: 0.39, ..even.clone() };
        assert!(less.far_spots() && !Posterior { within_1km: NEAR_LIKELY, ..even }.far_spots());
        let just = Posterior { within_1km: 0.3999, ..less.clone() };
        assert!(just.far_spots() && just.far_spots_message().contains("only 39%"), "{}", just.far_spots_message());
        assert!(less.far_spots_message().contains("only 39% of the probability"), "{}", less.far_spots_message());
    }

    #[test]
    fn several_recordings_settle_the_side_only_without_a_mirror() {
        let p = mirrored(0.5, false).of_several();
        assert!(p.modes.iter().any(|m| m.mirror) && !p.side_resolved, "{p:?}");
        assert!(mirrored(60.0, false).of_several().side_resolved);
    }

    #[test]
    fn says_what_the_region_rests_on() {
        for turned in [false, true] {
            let p = mirrored(30.0, turned);
            let row = if turned { calibration::get().turning() } else { calibration::get().stratum(1) }.unwrap();
            assert_eq!((p.cases, p.calibrated, p.hpd_mass), (row.n, row.n > 0, row.q_hat_at(NOMINAL).unwrap()));
        }
    }

    #[test]
    fn hull_of_a_block_is_its_square() {
        let cells: Vec<Cell> = (0..2).flat_map(|i| (0..2).map(move |j| Cell { ix: i, iy: j, step_m: 100 })).collect();
        let ring = hull(&cells);
        assert_eq!(ring.len(), 5);
        assert_eq!(ring[0], ring[4]);
    }
}
