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

pub struct SearchInput<'a> {
    pub scorer: &'a Scorer<'a>,
    pub events: &'a [EventSpec],
    pub catalog: &'a dyn Catalog,
    pub region: Region,
    pub duration_s: f64,
    pub dem: Option<&'a Dem>,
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
        let scored = score_level(inp, p, &level, &mut timing, &mut |n| seen(cells + n, expected))?;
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
            return Some(SearchResult { ranked: all, cells_scored: cells, hypotheses_scored: hyps, null_score, timing, device: inp.scorer.device() });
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
    let batch = plan_batch(inp, p, cells);
    score_planned(inp, p, batch)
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
    let batch = if inp.scorer.defers_offsets() { BATCH_CELLS } else { CPU_BATCH_CELLS };
    let mut out = Vec::with_capacity(level.len());
    let mut pending: Option<Batch<'_>> = None;
    for chunk in level.chunks(batch).map(Some).chain([None]) {
        let ((next, plan_s), scored) = rayon::join(
            || {
                let t = Instant::now();
                (chunk.map(|c| plan_batch(inp, p, c)), t.elapsed().as_secs_f64())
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
    }
    Some(out)
}

struct Batch<'c> {
    plans: Vec<CellPlan<'c>>,
    jobs: Vec<Job>,
}

fn plan_batch<'c>(inp: &SearchInput<'c>, p: &SearchParams, cells: &[Cell]) -> Batch<'c> {
    let mut plans: Vec<CellPlan<'_>> = cells.par_iter().map(|&c| plan_cell(inp, p, c)).collect();
    let jobs: Vec<Job> = plans.iter_mut().flat_map(|pl| std::mem::take(&mut pl.jobs)).collect();
    Batch { plans, jobs }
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
    nearby: Vec<Nearby<'c>>,
    /// Flight (index into `nearby`) of each pass a hypothesis can name.
    owner: Vec<usize>,
    hyps: Vec<Hypothesis>,
    jobs: Vec<Job>,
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
            let mut m: Vec<(f64, (usize, Admit))> = nearby
                .iter()
                .enumerate()
                .flat_map(|(i, n)| {
                    let found = path::matches(tone, n.track, obs, &p.atmosphere, p.assoc.t_start_prior, p.track_radius_m);
                    found.into_iter().map(move |m| (m.cost, (i, m.admit)))
                })
                .collect();
            m.sort_by(|a, b| a.0.total_cmp(&b.0));
            m.truncate(MAX_PATHS);
            let worst = m.first().map_or(0.0, |b| b.0) + PATH_MARGIN;
            m.retain(|c| c.0 <= worst);
            Some(m.into_iter().map(|m| m.1).collect())
        })
        .collect();
    let hyps = associate_passes(inp.events, &Passes { cpas: &cpas, owner: &owner }, &followed, inp.duration_s, &p.assoc, half_diag);
    let spec = &inp.scorer.plane().spec;
    let defer = inp.scorer.defers_offsets();
    let jobs = hyps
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
            prepare_job_with(spec, &targets, defer.then_some(&index[..]), obs, &p.atmosphere, h.clock, &p.score)
        })
        .collect();
    CellPlan { cell, lat, lon, nearby, owner, hyps, jobs }
}

fn best_candidate(
    pl: &CellPlan<'_>,
    scores: impl Iterator<Item = Option<JointScore>>,
    p: &SearchParams,
) -> Option<Candidate> {
    let mut best: Option<Candidate> = None;
    let per_nat = score_per_nat(p.score.mode, GATE_Z_PER_NAT);
    let capped = pl.hyps.iter().filter(|h| h.tracks.iter().all(Option::is_some)).count() >= p.assoc.max_hypotheses;
    for (h, js) in pl.hyps.iter().zip(scores) {
        let Some(js) = js else { continue };
        let score = js.total - h.penalty(&p.assoc, per_nat);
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
                capped,
            });
        }
    }
    best
}
