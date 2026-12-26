//! Coarse-to-fine search over an EPSG:5070 lattice. Each cell keeps its best hypothesis
//! (flights per event + shared clock) under locked joint scoring minus the silence penalty.
//! Per level: plan cells in parallel on the CPU → score every hypothesis in one batch (CPU or CUDA) → reduce.

use std::time::Instant;

use rayon::prelude::*;

use super::backend::{Backend, Scorer};
use super::catalog::{Catalog, Nearby};
use super::hypothesis::{Admit, AssocParams, EventSpec, GATE_Z_PER_NAT, Hypothesis, Passes, associate_passes, clock_window, cpa_reach_m};
use super::path;
use super::job::{Job, prepare_job_with};
use super::score::{EventScore, EventTarget, JointScore, ScoreParams};
use super::silence::score_per_nat;
use crate::dem::Dem;
use crate::geo::albers::{self, Cell};
use crate::geo::{Geodetic, Vec3, geodetic_to_ecef};
use crate::physics::{Atmosphere, cpa};

/// Cells per scoring batch (one GPU launch); bounds the prepared Doppler offsets held at once.
const BATCH_CELLS: usize = 4096;
/// The same on the CPU, where a batch can take long and nothing is gained by a larger one.
const CPU_BATCH_CELLS: usize = 256;
/// Closest approaches of one flight nearer in time than this (s) are one pass.
const SAME_PASS_S: f64 = 10.0;
/// Pairings of one whole tone scored per cell, best fit first.
const MAX_PATHS: usize = 8;
/// Pairings whose traced tone fits worse than the cell's best by this mean cost per point are not scored.
const PATH_MARGIN: f64 = 0.75;

/// After a rough look at least this many times the cells that are refined are scored in full, also every cell within
/// `ROUGH_CELL_MARGIN` of the best (unless only the best is wanted), and of each cell the pairings within `ROUGH_MARGIN` of its
/// best. Measured in docs/research/faster_search_2026-12-26.md.
const ROUGH_CELLS: usize = 2;
const ROUGH_MARGIN: f64 = 8.0;
const ROUGH_CELL_MARGIN: f64 = 20.0;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SearchParams {
    pub coarse_step_m: u32,
    pub min_step_m: u32,
    /// Cells carried into each refinement level.
    pub keep_top: usize,
    pub keep: super::keep::KeepParams,
    /// Catalogue radius around a cell (m); beyond this a flight is assumed inaudible.
    pub track_radius_m: f64,
    pub mic_height_m: f64,
    /// Ellipsoidal ground height used when no DEM is supplied.
    pub flat_h_ell_m: f64,
    pub atmosphere: Atmosphere,
    pub assoc: AssocParams,
    pub score: ScoreParams,
    pub backend: Backend,
    /// Eval coverage table (`calibration::Choice`); the app always uses the shipped one.
    #[serde(skip_serializing_if = "super::calibration::Choice::is_auto")]
    pub calibration: super::calibration::Choice,
}

impl Default for SearchParams {
    fn default() -> Self {
        Self {
            coarse_step_m: 200,
            min_step_m: 25,
            keep_top: 200,
            keep: Default::default(),
            track_radius_m: 10_000.0,
            mic_height_m: 1.5,
            flat_h_ell_m: 0.0,
            atmosphere: Atmosphere::default(),
            assoc: AssocParams::default(),
            score: ScoreParams::default(),
            backend: Backend::default(),
            calibration: Default::default(),
        }
    }
}

/// Circular search region.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Region {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub radius_m: f64,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Candidate {
    pub cell: Cell,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub score: f64,
    pub raw: f64,
    pub clock: f64,
    pub track_ids: Vec<String>,
    pub events: Vec<EventScore>,
    pub unexplained: usize,
    /// The cell's full hypotheses hit `max_hypotheses`: the true pairing may have been cut.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub capped: bool,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct SearchResult {
    /// Every scored cell at every level, best first.
    pub ranked: Vec<Candidate>,
    pub cells_scored: usize,
    pub hypotheses_scored: usize,
    /// All-unexplained null score (`AssocParams::null_score`); None when every event must take a flight.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub null_score: Option<f64>,
    /// Wall time per stage; not serialised, so ranking dumps stay comparable across runs.
    #[serde(skip)]
    pub timing: SearchTiming,
    /// Where the sweep ran (`Scorer::device`); not serialised either.
    #[serde(skip)]
    pub device: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SearchTiming {
    /// near + CPA + association + Doppler offsets (CPU, parallel over cells).
    pub plan_s: f64,
    /// f0 sweep + assembly (CPU or CUDA).
    pub score_s: f64,
}

impl std::ops::AddAssign for SearchTiming {
    fn add_assign(&mut self, o: Self) {
        self.plan_s += o.plan_s;
        self.score_s += o.score_s;
    }
}

/// See `score_promising`.
#[derive(Clone, Copy)]
pub struct Rough<'a> {
    /// Scores the same sound joined over time (`ScoringPlane::rough`).
    pub scorer: &'a Scorer<'a>,
    /// Only the best cell is wanted, so the result needs no others.
    pub best_only: bool,
}

pub struct SearchInput<'a> {
    pub scorer: &'a Scorer<'a>,
    /// A quick look before the full scores; `None` scores everything in full.
    pub rough: Option<Rough<'a>>,
    pub events: &'a [EventSpec],
    pub catalog: &'a dyn Catalog,
    pub region: Region,
    pub duration_s: f64,
    pub dem: Option<&'a Dem>,
}

impl SearchInput<'_> {
    /// Where the scoring ran: the GPU if it did any of it.
    fn device(&self) -> String {
        let full = self.scorer.device();
        if full == "cpu" { self.rough.as_ref().map_or(full, |r| r.scorer.device()) } else { full }
    }
}

pub fn search(inp: &SearchInput<'_>, p: &SearchParams) -> SearchResult {
    search_watched(inp, p, &mut |_, _| true).expect("nothing stops it")
}

/// `search`, calling `seen(cells done, cells expected)` as it goes; `None` once that says to stop. The number expected
/// is an estimate, as refinement ends early where little is found.
pub fn search_watched(inp: &SearchInput<'_>, p: &SearchParams, seen: &mut dyn FnMut(usize, usize) -> bool) -> Option<SearchResult> {
    let p = &tightened(p);
    let mut level = coarse_cells(&inp.region, p.coarse_step_m);
    let mut finer = (p.coarse_step_m / p.min_step_m.max(1)).max(1).ilog2() as usize;
    let mut expected = level.len() + 4 * p.keep_top * finer;
    let mut all: Vec<Candidate> = Vec::new();
    let (mut hyps, mut cells) = (0usize, 0usize);
    let mut timing = SearchTiming::default();
    loop {
        let mut told = |n| seen(cells + n, expected);
        let scored = match &inp.rough {
            Some(rough) => score_promising(inp, rough, p, &level, &mut timing, &mut told)?,
            None => score_level(inp, p, &level, &mut timing, &mut told)?,
        };
        cells += level.len();
        hyps += scored.iter().map(|s| s.1).sum::<usize>();
        let mut found: Vec<Candidate> = scored.into_iter().filter_map(|s| s.0).collect();
        found.sort_by(|a, b| b.score.total_cmp(&a.score));
        let step = level.first().map_or(0, |c| c.step_m);
        let next: Vec<Cell> =
            super::keep::kept(&found, p.keep_top, &p.keep).into_iter().flat_map(|i| found[i].cell.children()).collect();
        all.extend(found);
        if step / 2 < p.min_step_m || next.is_empty() {
            all.sort_by(|a, b| b.score.total_cmp(&a.score));
            let null_score = p.assoc.null_score(inp.events.len());
            return Some(SearchResult { ranked: all, cells_scored: cells, hypotheses_scored: hyps, null_score, timing, device: inp.device() });
        }
        level = next;
        finer = finer.saturating_sub(1);
        expected = cells + level.len() * (1 + finer);
    }
}

/// Padding only pays when the start is loose enough for the answer to slide along a track; with a start
/// known to a few seconds it is noise (Oyster Bay ±5 s: 61 → 105 m at 20 s).
pub(super) fn tightened(p: &SearchParams) -> SearchParams {
    let (lo, hi) = p.assoc.t_start_prior;
    let mut p = p.clone();
    p.score.window_pad_s = p.score.window_pad_s.min(0.5 * (hi - lo)).max(0.0);
    p
}

pub fn coarse_cells(r: &Region, step: u32) -> Vec<Cell> {
    let c = albers::forward(r.lat_deg, r.lon_deg);
    let n = (r.radius_m / step as f64).ceil() as i32;
    let center = Cell::of(c, step);
    let mut out = Vec::new();
    for dy in -n..=n {
        for dx in -n..=n {
            let cell = Cell { ix: center.ix + dx, iy: center.iy + dy, step_m: step };
            let xy = cell.center();
            if (xy.x - c.x).hypot(xy.y - c.y) <= r.radius_m {
                out.push(cell);
            }
        }
    }
    out
}

pub fn cell_observer(cell: Cell, dem: Option<&Dem>, p: &SearchParams) -> (f64, f64, Vec3) {
    let (lat, lon) = albers::inverse(cell.center());
    let ground = dem.and_then(|d| d.height_ellipsoid_latlon(lat, lon)).unwrap_or(p.flat_h_ell_m);
    (lat, lon, geodetic_to_ecef(Geodetic { lat_deg: lat, lon_deg: lon, h_ell_m: ground + p.mic_height_m }))
}

pub fn score_cell(inp: &SearchInput<'_>, p: &SearchParams, cell: Cell) -> (Option<Candidate>, usize) {
    score_cells(inp, p, &[cell]).pop().expect("one result per cell")
}

/// Best candidate per cell and the number of hypotheses scored there; all cells' hypotheses form one batch.
pub fn score_cells(inp: &SearchInput<'_>, p: &SearchParams, cells: &[Cell]) -> Vec<(Option<Candidate>, usize)> {
    let batch = plan_batch(inp, inp.scorer, p, cells);
    score_planned(inp, p, batch)
}

/// Whether the GPU could score these events: a traced tone is scored with a drifting engine note, on the CPU only.
fn gpu_can_score(events: &[EventSpec]) -> bool {
    events.iter().all(|e| e.tone.is_none())
}

fn batch_cells(scorer: &Scorer<'_>, events: &[EventSpec]) -> usize {
    if scorer.wants_large_batches() && gpu_can_score(events) { BATCH_CELLS } else { CPU_BATCH_CELLS }
}

/// `score_cells` over a level in batches, planning batch i+1 on the CPU while batch i scores.
/// Timing fields are per-stage busy time, so plan_s + score_s can exceed the wall time. `seen` gets the cells done after
/// each batch, and stops it by returning false.
pub(super) fn score_level(
    inp: &SearchInput<'_>,
    p: &SearchParams,
    level: &[Cell],
    timing: &mut SearchTiming,
    seen: &mut dyn FnMut(usize) -> bool,
) -> Option<Vec<(Option<Candidate>, usize)>> {
    let mut out = Vec::with_capacity(level.len());
    let mut pending: Option<Batch<'_>> = None;
    let mut left = level;
    loop {
        let (chunk, rest) = left.split_at(batch_cells(inp.scorer, inp.events).min(left.len()));
        left = rest;
        let chunk = Some(chunk).filter(|c| !c.is_empty());
        let ((next, plan_s), scored) = rayon::join(
            || {
                let t = Instant::now();
                (chunk.map(|c| plan_batch(inp, inp.scorer, p, c)), t.elapsed().as_secs_f64())
            },
            || {
                pending.take().map(|b| {
                    let t = Instant::now();
                    (score_planned(inp, p, b), t.elapsed().as_secs_f64())
                })
            },
        );
        timing.plan_s += plan_s;
        if let Some((s, score_s)) = scored {
            timing.score_s += score_s;
            out.extend(s);
        }
        if !seen(out.len()) {
            return None;
        }
        pending = next;
        if pending.is_none() {
            return Some(out);
        }
    }
}

/// `score_level` after a rough look at every cell. Cells that look promising are scored in full, with the pairings that look
/// about as good as the cell's best. The others keep their rough score, or are left out when only the best is wanted. A rough score never
/// competes with full ones: a cell that would still be near the top once those are known is scored in full too.
fn score_promising(
    inp: &SearchInput<'_>,
    rough: &Rough<'_>,
    p: &SearchParams,
    level: &[Cell],
    timing: &mut SearchTiming,
    seen: &mut dyn FnMut(usize) -> bool,
) -> Option<Vec<(Option<Candidate>, usize)>> {
    let mut looked: Vec<(Candidate, CellPlan<'_>)> = Vec::new();
    let mut out: Vec<(Option<Candidate>, usize)> = Vec::with_capacity(level.len());
    let mut passed: Vec<(Candidate, usize)> = Vec::new();
    let margin = if rough.best_only { 0.0 } else { ROUGH_CELL_MARGIN };
    let mut left = level;
    while !left.is_empty() {
        if !seen(level.len() - left.len()) {
            return None;
        }
        let (chunk, rest) = left.split_at(batch_cells(rough.scorer, inp.events).min(left.len()));
        left = rest;
        let t = Instant::now();
        let mut b = plan_batch(inp, rough.scorer, p, chunk);
        timing.plan_s += t.elapsed().as_secs_f64();
        let t = Instant::now();
        let mut scores = rough.scorer.score(&mut b.jobs, &p.score, inp.catalog.all()).into_iter();
        for mut pl in b.plans {
            let scores: Vec<Option<JointScore>> = scores.by_ref().take(pl.hyps.len()).collect();
            let each: Vec<f64> = pl.hyps.iter().zip(&scores).map(|(h, s)| s.as_ref().map_or(f64::NEG_INFINITY, |s| net(h, s, p))).collect();
            if let Some(best) = best_candidate(&pl, scores.into_iter(), p) {
                let mut each = each.into_iter();
                pl.hyps.retain(|_| each.next().is_some_and(|s| s >= best.score - ROUGH_MARGIN));
                looked.push((best, pl));
            }
        }
        // A cell passed over now would be passed over at the end too, so its plan needn't be held until then.
        looked.sort_by(|a, b| b.0.score.total_cmp(&a.0.score));
        let top = looked.first().map_or(0.0, |l| l.0.score);
        let n = looked.partition_point(|l| l.0.score >= top - margin).max(ROUGH_CELLS * p.keep_top).min(looked.len());
        let rest = looked.drain(n..).map(|(c, pl)| (c, pl.hyps.len()));
        if rough.best_only { drop(rest) } else { passed.extend(rest) }
        timing.score_s += t.elapsed().as_secs_f64();
    }
    let t = Instant::now();
    let mut plans = looked.into_iter().map(|l| l.1).peekable();
    while plans.peek().is_some() {
        if !seen(level.len()) {
            return None;
        }
        let some: Vec<CellPlan<'_>> = plans.by_ref().take(batch_cells(inp.scorer, inp.events)).collect();
        let jobs: Vec<Vec<Job>> = some.par_iter().map(|pl| jobs_of(inp, inp.scorer, p, pl)).collect();
        out.extend(score_planned(inp, p, Batch { plans: some, jobs: jobs.into_iter().flatten().collect() }));
    }
    while !passed.is_empty() {
        let near = near_the_top(out.iter().filter_map(|o| Some(o.0.as_ref()?.score)).collect(), p.keep_top);
        let (again, rest): (Vec<_>, Vec<_>) = passed.into_iter().partition(|c| c.0.score >= near);
        passed = rest;
        if again.is_empty() {
            break;
        }
        let cells: Vec<Cell> = again.iter().map(|c| c.0.cell).collect();
        for some in cells.chunks(batch_cells(inp.scorer, inp.events)) {
            if !seen(level.len()) {
                return None;
            }
            out.extend(score_cells(inp, p, some));
        }
    }
    out.extend(passed.into_iter().map(|(c, n)| (Some(c), n)));
    timing.score_s += t.elapsed().as_secs_f64();
    seen(level.len()).then_some(out)
}

/// The score from which a cell counts beside these full scores: among the `keep` best, or within `ROUGH_CELL_MARGIN` of the best.
fn near_the_top(mut full: Vec<f64>, keep: usize) -> f64 {
    full.sort_by(|a, b| b.total_cmp(a));
    let Some(top) = full.first() else { return f64::NEG_INFINITY };
    full.get(keep.saturating_sub(1)).map_or(f64::INFINITY, |k| *k).min(top - ROUGH_CELL_MARGIN)
}

struct Batch<'c> {
    plans: Vec<CellPlan<'c>>,
    jobs: Vec<Job>,
}

/// Plans for `cells`, with what `scorer` needs to score them.
fn plan_batch<'c>(inp: &SearchInput<'c>, scorer: &Scorer<'_>, p: &SearchParams, cells: &[Cell]) -> Batch<'c> {
    let (plans, jobs): (Vec<CellPlan<'_>>, Vec<Vec<Job>>) = cells
        .par_iter()
        .map(|&c| {
            let pl = plan_cell(inp, p, c);
            let jobs = jobs_of(inp, scorer, p, &pl);
            (pl, jobs)
        })
        .unzip();
    Batch { plans, jobs: jobs.into_iter().flatten().collect() }
}

fn score_planned(inp: &SearchInput<'_>, p: &SearchParams, mut b: Batch<'_>) -> Vec<(Option<Candidate>, usize)> {
    let mut scores = inp.scorer.score(&mut b.jobs, &p.score, inp.catalog.all()).into_iter();
    b.plans
        .iter()
        .map(|pl| (best_candidate(pl, scores.by_ref().take(pl.hyps.len()), p), pl.hyps.len()))
        .collect()
}

struct CellPlan<'c> {
    cell: Cell,
    lat: f64,
    lon: f64,
    obs: Vec3,
    nearby: Vec<Nearby<'c>>,
    /// Flight (index into `nearby`) of each pass a hypothesis can name.
    owner: Vec<usize>,
    hyps: Vec<Hypothesis>,
    /// `Candidate::capped`.
    capped: bool,
}

fn plan_cell<'c>(inp: &SearchInput<'c>, p: &SearchParams, cell: Cell) -> CellPlan<'c> {
    let (lat, lon, obs) = cell_observer(cell, inp.dem, p);
    // Albers scale error is < 1 % over CONUS; the 2 % keeps the slack an upper bound on ground distance.
    let half_diag = cell.step_m as f64 * std::f64::consts::FRAC_1_SQRT_2 * 1.02;
    let (t0, t1) = clock_window(inp.events, &p.assoc, half_diag);
    let reach = cpa_reach_m(inp.events, &p.assoc, half_diag);
    let radius = if inp.events.iter().any(|e| e.tone.is_some()) { p.track_radius_m } else { p.track_radius_m.min(reach) };
    // Tracks beyond `reach` get no CPA, so they cannot enter a hypothesis or the silence count.
    let nearby = inp.catalog.near(obs, radius, t0, t1 + inp.duration_s);
    let mut cpas: Vec<_> = nearby.iter().map(|n| n.cpa(obs, &p.atmosphere, reach)).collect();
    let mut owner: Vec<usize> = (0..cpas.len()).collect();
    for i in 0..nearby.len() {
        let Some(nearest) = cpas[i] else { continue };
        for c in cpa::approaches(nearby[i].track, obs, &p.atmosphere, reach, (t0 - reach / p.atmosphere.c, t1 + inp.duration_s)) {
            if (c.t_emit - nearest.t_emit).abs() > SAME_PASS_S {
                cpas.push(Some(c));
                owner.push(i);
            }
        }
    }
    let followed: Vec<_> = inp
        .events
        .iter()
        .map(|e| {
            let tone = e.tone.as_ref()?;
            let mut m: Vec<(f64, (usize, Admit))> = Vec::new();
            let mut best = f64::INFINITY;
            for (i, n) in nearby.iter().enumerate() {
                // What is further than the margin from the best so far would be dropped below.
                let found = path::matches_under(tone, n.track, obs, &p.atmosphere, p.assoc.t_start_prior, p.track_radius_m, best + PATH_MARGIN);
                best = found.iter().map(|m| m.cost).fold(best, f64::min);
                m.extend(found.into_iter().map(|m| (m.cost, (i, m.admit))));
            }
            m.sort_by(|a, b| a.0.total_cmp(&b.0));
            m.truncate(MAX_PATHS);
            let worst = m.first().map_or(0.0, |b| b.0) + PATH_MARGIN;
            m.retain(|c| c.0 <= worst);
            Some(m.into_iter().map(|m| m.1).collect())
        })
        .collect();
    let hyps = associate_passes(inp.events, &Passes { cpas: &cpas, owner: &owner }, &followed, inp.duration_s, &p.assoc, half_diag);

    let capped = hyps.iter().filter(|h| h.tracks.iter().all(Option::is_some)).count() >= p.assoc.max_hypotheses;
    CellPlan { cell, lat, lon, obs, nearby, owner, hyps, capped }
}

/// What `scorer` needs to score every hypothesis of `pl`.
fn jobs_of(inp: &SearchInput<'_>, scorer: &Scorer<'_>, p: &SearchParams, pl: &CellPlan<'_>) -> Vec<Job> {
    let CellPlan { obs, nearby, owner, .. } = pl;
    let spec = &scorer.plane().spec;
    let defer = scorer.defers_offsets() && gpu_can_score(inp.events);
    pl.hyps
        .iter()
        .map(|h| {
            let targets: Vec<EventTarget<'_>> = inp
                .events
                .iter()
                .zip(h.tracks.iter().zip(&h.f0_ranges))
                .filter_map(|(e, (ti, f0))| {
                    ti.map(|ti| EventTarget {
                        track: nearby[owner[ti]].track,
                        window: e.window,
                        f0_range: f0.unwrap_or(e.f0_range),
                        wander: f0.is_some(),
                    })
                })
                .collect();
            let index: Vec<u32> = h.tracks.iter().flatten().map(|&ti| nearby[owner[ti]].index).collect();
            prepare_job_with(spec, &targets, defer.then_some(&index[..]), *obs, &p.atmosphere, h.clock, &p.score)
        })
        .collect()
}

/// The score of `h` less what its pairing costs.
fn net(h: &Hypothesis, js: &JointScore, p: &SearchParams) -> f64 {
    js.total - h.penalty(&p.assoc, score_per_nat(p.score.mode, GATE_Z_PER_NAT))
}

fn best_candidate(
    pl: &CellPlan<'_>,
    scores: impl Iterator<Item = Option<JointScore>>,
    p: &SearchParams,
) -> Option<Candidate> {
    let mut best: Option<Candidate> = None;
    for (h, js) in pl.hyps.iter().zip(scores) {
        let Some(js) = js else { continue };
        let score = net(h, &js, p);
        if !score.is_finite() {
            continue;
        }
        if best.as_ref().is_none_or(|b| score > b.score) {
            best = Some(Candidate {
                cell: pl.cell,
                lat_deg: pl.lat,
                lon_deg: pl.lon,
                score,
                raw: js.total,
                clock: js.clock_offset,
                track_ids: h.track_ids(|i| pl.nearby[pl.owner[i]].track.id.clone()),
                events: h.per_event_scores(js.events),
                unexplained: h.unexplained,
                capped: pl.capped,
            });
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rough_scores_near_the_top_are_scored_in_full() {
        // Full scores fell far below the rough ones: a cell passed over at 60 would now lead.
        assert_eq!(near_the_top(vec![40.0, 55.0, 30.0], 2), 35.0, "within the margin of the best");
        assert_eq!(near_the_top(vec![100.0, 50.0, 10.0], 2), 50.0, "among those refined");
        assert_eq!(near_the_top(vec![100.0], 2), 80.0);
        assert_eq!(near_the_top(vec![], 2), f64::NEG_INFINITY, "no full score: everything counts");
    }
}
