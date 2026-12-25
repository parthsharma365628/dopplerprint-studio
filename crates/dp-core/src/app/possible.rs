//! Flights that explain a recording about equally well, each shown with its own values and map. They are candidates to
//! look into: the checks that make an answer trusted apply to the best one only, and `Report::status` says how they went.

use std::collections::BTreeSet;

use super::engine::Engine;
use super::report::{Clock, Matched};
use crate::search::hypothesis::UNEXPLAINED_ID;
use crate::search::pipeline::Candidate;

/// Most listed.
pub const MAX: usize = 5;

#[derive(Clone, Debug, serde::Serialize)]
pub struct Possible {
    /// From 1. The files are in the result folder's `possible-<rank>`.
    pub rank: usize,
    pub lat: f64,
    pub lon: f64,
    pub score: f64,
    /// Score of the best one minus this one's.
    pub score_gap: f64,
    pub clock: Clock,
    pub aircraft: Vec<Matched>,
}

/// The flights a candidate rests on.
pub fn flights(c: &Candidate) -> BTreeSet<&str> {
    c.track_ids.iter().map(String::as_str).filter(|id| *id != UNEXPLAINED_ID).collect()
}

/// The best spot of each set of flights that comes close to the best of all, as (search, place in its ranking). `ranked`
/// holds the ranking of each search. A set that adds an aircraft to one already listed is the same match, not another.
pub fn pick(ranked: &[&[Candidate]], engine: Engine) -> Vec<(usize, usize)> {
    let mut all: Vec<(usize, usize, &Candidate)> =
        ranked.iter().enumerate().flat_map(|(s, r)| r.iter().enumerate().map(move |(i, c)| (s, i, c))).collect();
    all.sort_by(|a, b| b.2.score.total_cmp(&a.2.score));
    let Some(top) = all.first().map(|a| a.2.score) else { return Vec::new() };
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut seen: Vec<BTreeSet<&str>> = Vec::new();
    for (s, i, c) in all {
        if out.len() == MAX || top - c.score > engine.window() {
            break;
        }
        let ids = flights(c);
        let heard = c.events.iter().zip(&c.track_ids).filter(|(_, id)| *id != UNEXPLAINED_ID);
        if ids.is_empty() || heard.into_iter().any(|(e, _)| e.z < engine.min_event()) {
            continue;
        }
        if seen.iter().any(|o| o.is_subset(&ids) || ids.is_subset(o)) {
            continue;
        }
        seen.push(ids);
        out.push((s, i));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::albers::Cell;
    use crate::search::score::EventScore;

    fn cand(score: f64, z: f64, ids: &[&str]) -> Candidate {
        let e = EventScore { z, f0: 100.0, coverage: 1.0 };
        Candidate {
            cell: Cell { ix: 0, iy: 0, step_m: 25 },
            lat_deg: 40.0,
            lon_deg: -83.0,
            score,
            raw: score,
            clock: 0.0,
            track_ids: ids.iter().map(|s| s.to_string()).collect(),
            events: vec![e; ids.len()],
            unexplained: 0,
            capped: false,
        }
    }

    #[test]
    fn each_aircraft_is_listed_once_across_days() {
        let a = [cand(30.0, 9.0, &["a"]), cand(29.0, 9.0, &["a"]), cand(27.0, 9.0, &["b"])];
        let b = [cand(28.0, 9.0, &["c"]), cand(12.0, 9.0, &["d"])];
        assert_eq!(pick(&[&a, &b], Engine::Standard), [(0, 0), (1, 0), (0, 2)], "d is too far behind");
        assert!(pick(&[], Engine::Standard).is_empty());
    }

    #[test]
    fn a_weak_match_or_the_same_flight_with_company_is_not_another() {
        let a = [cand(30.0, 9.0, &["a", UNEXPLAINED_ID]), cand(29.0, 9.0, &["a", "b"]), cand(28.0, 1.0, &["c"]), cand(27.0, 9.0, &[UNEXPLAINED_ID])];
        assert_eq!(pick(&[&a], Engine::Standard), [(0, 0)]);
    }
}
