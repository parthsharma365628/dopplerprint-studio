//! One search over several recordings made at the same spot, at any times. Each recording is scored at every cell as in
//! `pipeline`, with its own flights and clock, and the scores are added: the recordings share nothing but the spot.
//!
//! A recording never counts for less than its all-unexplained null (`AssocParams::null_score`). One that doesn't belong
//! to a spot is then as good as absent there, instead of ruling the spot out.

use super::hypothesis::UNEXPLAINED_ID;
use super::keep::kept;
use super::pipeline::{Candidate, Region, SearchInput, SearchParams, SearchResult, SearchTiming, coarse_cells, score_level, tightened};
use super::score::EventScore;
use crate::geo::albers::{self, Cell};

/// One recording: what `pipeline::search` takes. Its `region` is not used.
pub struct Member<'a> {
    pub inp: SearchInput<'a>,
    pub params: SearchParams,
}

impl Member<'_> {
    /// Its score where nothing explains it.
    pub fn null(&self) -> f64 {
        self.params.assoc.null_score(self.inp.events.len()).unwrap_or(0.0)
    }

    /// What it scores at `cells`, never less than `null`; `None` once `seen` says to stop.
    pub fn at(&self, cells: &[Cell], seen: &mut dyn FnMut(usize) -> bool) -> Option<Vec<(f64, Option<Candidate>)>> {
        let null = self.null();
        let scored = score_level(&self.inp, &tightened(&self.params), cells, &mut SearchTiming::default(), seen)?;
        Some(scored.into_iter().map(|(c, _)| c.filter(|c| c.score > null).map_or((null, None), |c| (c.score, Some(c)))).collect())
    }
}

/// A scored cell.
#[derive(Clone, Debug)]
pub struct Spot {
    pub cell: Cell,
    /// Sum over the recordings.
    pub score: f64,
    /// Per recording, its score and how it is explained here, if at all.
    pub each: Vec<(f64, Option<Candidate>)>,
}

impl Spot {
    /// The spot as a candidate of recording `i` (with `n_events` passes), under the score of all recordings together.
    pub fn candidate(&self, i: usize, n_events: usize, clock: f64) -> Candidate {
        let own = self.each[i].1.clone().unwrap_or_else(|| {
            let (lat_deg, lon_deg) = albers::inverse(self.cell.center());
            Candidate {
                cell: self.cell,
                lat_deg,
                lon_deg,
                score: 0.0,
                raw: 0.0,
                clock,
                track_ids: vec![UNEXPLAINED_ID.into(); n_events],
                events: vec![EventScore { z: 0.0, f0: 0.0, coverage: 0.0 }; n_events],
                unexplained: 0,
                capped: false,
            }
        });
        Candidate { score: self.score, ..own }
    }
}

/// Coarse-to-fine search for the spot that fits all `members` best. Every scored spot at every level, best first, with
/// what `pipeline::search` says about its run; its `ranked` is left empty. `seen(done, expected)` counts cells times recordings, and
/// stops the search by returning false.
pub fn search(members: &[Member<'_>], region: Region, seen: &mut dyn FnMut(usize, usize) -> bool) -> Option<(Vec<Spot>, SearchResult)> {
    let p = &members.first()?.params;
    let mut level = coarse_cells(&region, p.coarse_step_m);
    let mut finer = (p.coarse_step_m / p.min_step_m.max(1)).max(1).ilog2() as usize;
    let mut expected = (level.len() + 4 * p.keep_top * finer) * members.len();
    let mut all: Vec<Spot> = Vec::new();
    let (mut cells, t) = (0, std::time::Instant::now());
    loop {
        let mut spots: Vec<Spot> = level.iter().map(|&cell| Spot { cell, score: 0.0, each: Vec::with_capacity(members.len()) }).collect();
        for m in members {
            for (s, e) in spots.iter_mut().zip(m.at(&level, &mut |n| seen(cells + n, expected))?) {
                s.score += e.0;
                s.each.push(e);
            }
            cells += level.len();
        }
        // Where nothing explains any recording there is nothing to refine.
        spots.retain(|s| s.each.iter().any(|e| e.1.is_some()));
        spots.sort_by(|a, b| b.score.total_cmp(&a.score));
        let found: Vec<Candidate> = spots.iter().map(|s| s.candidate(0, 0, 0.0)).collect();
        let next: Vec<Cell> = kept(&found, p.keep_top, &p.keep).into_iter().flat_map(|i| spots[i].cell.children()).collect();
        let step = level.first().map_or(0, |c| c.step_m);
        all.extend(spots);
        if step / 2 < p.min_step_m || next.is_empty() {
            all.sort_by(|a, b| b.score.total_cmp(&a.score));
            let about = SearchResult {
                cells_scored: cells,
                null_score: Some(members.iter().map(Member::null).sum()),
                timing: SearchTiming { plan_s: 0.0, score_s: t.elapsed().as_secs_f64() },
                device: members[0].inp.scorer.device(),
                ..SearchResult::default()
            };
            return Some((all, about));
        }
        level = next;
        finer = finer.saturating_sub(1);
        expected = cells + level.len() * (1 + finer) * members.len();
    }
}
