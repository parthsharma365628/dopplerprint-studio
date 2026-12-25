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

/// Whether two matches are made of the same flights, whichever pass each one made.
pub fn same_flights(a: &Candidate, b: &Candidate) -> bool {
    let sorted = |c: &Candidate| {
        let mut ids = c.track_ids.clone();
        ids.sort();
        ids
    };
    sorted(a) == sorted(b)
}

/// Which searches to keep the ranking of, from the best match of each, best first: `n` of different flights, so that
/// windows side by side that find the same one push no other out, and up to `n` more that repeat one of those. The
/// first that differs from the best is always kept, as it can put the best in doubt.
pub fn keep(bests: &[&Candidate], n: usize) -> Vec<bool> {
    let doubter = bests.iter().position(|c| c.track_ids != bests[0].track_ids);
    let (mut sets, mut again): (Vec<&Candidate>, usize) = (Vec::new(), 0);
    let mut out = Vec::new();
    for (i, c) in bests.iter().enumerate() {
        out.push(if sets.iter().any(|s| same_flights(s, c)) {
            again += 1;
            again <= n || doubter == Some(i)
        } else {
            sets.push(c);
            sets.len() <= n
        });
    }
    out
}

/// The best spot of each set of flights that comes close to the best of all, as (search, place in its ranking). `ranked`
/// holds the ranking of each search. A set that adds an aircraft to one already listed is the same match, not another.
/// `rival` is what put the best one in doubt, so it is listed whatever these rules say.
pub fn pick(ranked: &[&[Candidate]], engine: Engine, rival: Option<(usize, usize)>) -> Vec<(usize, usize)> {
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
    if let Some(r) = rival.filter(|r| !out.is_empty() && !out.contains(r)) {
        out.truncate(MAX - 1);
        out.push(r);
        out.sort_by(|a, b| ranked[b.0][b.1].score.total_cmp(&ranked[a.0][a.1].score));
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
        assert_eq!(pick(&[&a, &b], Engine::Standard, None), [(0, 0), (1, 0), (0, 2)], "d is too far behind");
        assert!(pick(&[], Engine::Standard, None).is_empty());
    }

    #[test]
    fn a_weak_match_or_the_same_flight_with_company_is_not_another() {
        let a = [cand(30.0, 9.0, &["a", UNEXPLAINED_ID]), cand(29.0, 9.0, &["a", "b"]), cand(28.0, 1.0, &["c"]), cand(27.0, 9.0, &[UNEXPLAINED_ID])];
        assert_eq!(pick(&[&a], Engine::Standard, None), [(0, 0)]);
    }

    #[test]
    fn many_searches_that_find_the_same_flight_are_not_all_kept() {
        let (a, ab, ba) = (cand(30.0, 9.0, &["a"]), cand(29.0, 9.0, &["a", "b"]), cand(28.0, 9.0, &["b", "a"]));
        assert!(same_flights(&ab, &ba) && !same_flights(&a, &ab));
        let kept = |c: &[&Candidate]| keep(c, 2).iter().map(|k| u8::from(*k)).collect::<Vec<_>>();
        assert_eq!(kept(&[&a, &a, &a, &a, &ab]), [1, 1, 1, 0, 1], "repeats are limited and push nothing out");
        assert_eq!(kept(&[&ab, &ba, &a, &cand(27.0, 9.0, &["c"])]), [1, 1, 1, 0], "the order of the flights doesn't make another set");
        assert_eq!(kept(&[&ab, &ab, &ab, &ab, &ba]), [1, 1, 1, 0, 1], "what can put the best in doubt stays");
        assert!(keep(&[], 2).is_empty());
    }

    #[test]
    fn what_puts_the_best_in_doubt_is_always_listed() {
        let (best, rival) = ([cand(20.0, 9.0, &["a"])], [cand(18.0, 9.0, &["b"])]);
        assert_eq!(pick(&[&best, &rival], Engine::Geodoppler, None), [(0, 0)]);
        assert_eq!(pick(&[&best, &rival], Engine::Geodoppler, Some((1, 0))), [(0, 0), (1, 0)]);
        let (best, part) = ([cand(30.0, 9.0, &["a", "b"])], [cand(28.0, 9.0, &["a", UNEXPLAINED_ID])]);
        assert_eq!(pick(&[&best, &part], Engine::Standard, Some((1, 0))), [(0, 0), (1, 0)]);
        let many: Vec<Candidate> = (0..8).map(|i| cand(30.0 - 0.1 * f64::from(i), 9.0, &[&i.to_string()])).collect();
        let out = pick(&[&many, &[cand(28.0, 9.0, &["x"])]], Engine::Standard, Some((1, 0)));
        assert!(out.len() == MAX && out[MAX - 1] == (1, 0), "{out:?}");
    }
}
