//! Per-cell association: which flights could explain each event, with one shared recording clock,
//! plus the silence term for unexplained audible flights (`silence`). Gate costs: see `soft`.
//!
//! With `unexplained_cost` = Some(λ_u) an event may also stay unexplained (an unknown source or clutter):
//! it is not scored and adds λ_u to the penalty. A hypothesis needs ≥ 1 explained event and takes its
//! clock from the explained events only. The all-unexplained null scores −N·λ_u (silence 0: some cell in
//! the region hears no flight), and the search abstains when no cell beats it (`SearchResult::abstains`).
//! Partial hypotheses are enumerated and capped separately, after the full ones, which stay as without λ_u.

mod soft;

pub use soft::{Admit, GATE_Z_PER_NAT, Gate, SoftGates};

use super::job::FOLLOWED_SWEEP_S;
use super::score::EventScore;
use super::silence::{SilenceMode, SilenceParams};
use crate::physics::Cpa;

/// Enumeration budget per cell for partial hypotheses, as a multiple of `max_hypotheses`, before keeping the cheapest.
/// They would otherwise be crowded out by those that explain least, which cost the gates least. Full ones need none.
const ENUM_FACTOR: usize = 8;

/// `Candidate::track_ids` entry of an unexplained event.
pub const UNEXPLAINED_ID: &str = "";

/// What the search needs to know about one audio event (from `events::Event` or oracle truth).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct EventSpec {
    /// Audio window (s) to score.
    pub window: (f64, f64),
    /// Audio-relative arrival time of the CPA sound (s).
    pub t_cpa_audio: f64,
    pub d_range: (f64, f64),
    pub v_range: (f64, f64),
    pub f0_range: (f64, f64),
    /// Half-width (s) of the CPA-time band (`CvFit::t_cpa_range`); 0 = exact truth label (see `soft`).
    #[serde(default)]
    pub t_cpa_halfwidth_s: f64,
    /// CPA curvature bounds κ = v²/d from the fit (`CvFit::kappa_range`); None = no constraint.
    #[serde(default)]
    pub kappa_range: Option<(f64, f64)>,
    /// The traced tone as (audio s, log2 Hz), when the aircraft turned: flights are then matched against it along
    /// their real path (`search::path`) and the straight-pass ranges above are ignored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<Vec<[f64; 2]>>,
}

impl EventSpec {
    /// `d_range` narrowed to the slant ranges consistent with κ for a source moving at `v`.
    /// Empty (lo > hi) when the speed cannot produce this curve.
    pub fn d_range_at(&self, v: f64) -> (f64, f64) {
        match self.kappa_range {
            Some((k_lo, k_hi)) => (self.d_range.0.max(v * v / k_hi), self.d_range.1.min(v * v / k_lo)),
            None => self.d_range,
        }
    }

    /// A truth label: exact CPA time and a prior-box d/v, so every association gate is hard.
    pub fn is_exact(&self) -> bool {
        self.t_cpa_halfwidth_s <= 0.0
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AssocParams {
    /// Max disagreement (s) between per-event implied clocks for one hypothesis.
    pub clock_tol_s: f64,
    /// Recording-start prior (UNIX s).
    pub t_start_prior: (f64, f64),
    /// Cap per cell to bound combinatorics in busy airspace; the cheapest (by gate cost) are kept.
    pub max_hypotheses: usize,
    /// Slant range (m) inside which an unassigned flight during the recording counts against a cell.
    pub silence_range_m: f64,
    /// Flat silence penalty per unexplained audible flight (score units).
    pub silence_penalty: f64,
    pub silence: SilenceParams,
    /// λ_u (score units) per unexplained event; None = every event takes a flight. Negative = a credit.
    pub unexplained_cost: Option<f64>,
    pub soft: SoftGates,
}

impl Default for AssocParams {
    fn default() -> Self {
        Self {
            clock_tol_s: 8.0,
            t_start_prior: (f64::NEG_INFINITY, f64::INFINITY),
            max_hypotheses: 64,
            silence_range_m: 6_000.0,
            silence_penalty: 3.0,
            silence: SilenceParams::default(),
            unexplained_cost: None,
            soft: SoftGates::default(),
        }
    }
}

/// `unexplained_cost` for discovered events (unexplained_silence_2026-11-03.md item 4). Oyster Bay at ±120 s:
/// 5.7 km → 118 m, because a junk event no longer forces dropping the faint real pass.
pub const DISCOVERED_UNEXPLAINED_COST: f64 = -6.0;

impl AssocParams {
    /// Lets discovered (non-exact) events stay unexplained at `DISCOVERED_UNEXPLAINED_COST` unless a cost is set.
    /// Truth-label events never do: an exact label is a heard flight, so the oracle eval keeps no abstain null.
    pub fn allow_unexplained_discovered(&mut self, events: &[EventSpec]) {
        if self.unexplained_cost.is_none() && events.iter().any(|e| !e.is_exact()) {
            self.unexplained_cost = Some(DISCOVERED_UNEXPLAINED_COST);
        }
    }

    /// Score of the all-unexplained null for `n_events`, when events may stay unexplained.
    pub fn null_score(&self, n_events: usize) -> Option<f64> {
        self.unexplained_cost.map(|l| -(n_events as f64) * l)
    }
}

/// One way the recording could be explained from a cell: track index per event and the clock.
#[derive(Clone, Debug)]
pub struct Hypothesis {
    /// Track index per event; None = the event is unexplained.
    pub tracks: Vec<Option<usize>>,
    /// `Admit::f0_range` per event.
    pub f0_ranges: Vec<Option<(f64, f64)>>,
    /// UNIX = audio + clock.
    pub clock: f64,
    /// Audible flights no event is assigned to.
    pub unexplained: usize,
    /// Summed soft-gate cost of the pairings (z units).
    pub gate_cost: f64,
    /// Likelihood-mode silence cost (nats).
    pub silence_nats: f64,
}

impl Hypothesis {
    /// Everything subtracted from the joint score; `per_nat` = score units per nat (`silence::score_per_nat`).
    pub fn penalty(&self, p: &AssocParams, per_nat: f64) -> f64 {
        let silence = match p.silence.mode {
            SilenceMode::Flat => p.silence_penalty * self.unexplained as f64,
            SilenceMode::Likelihood => per_nat * self.silence_nats,
        };
        let base = self.gate_cost + silence;
        match p.unexplained_cost {
            Some(l) => base + l * self.n_unexplained_events() as f64,
            None => base,
        }
    }

    pub fn n_unexplained_events(&self) -> usize {
        self.tracks.iter().filter(|t| t.is_none()).count()
    }

    /// Per-event ids, `UNEXPLAINED_ID` for unexplained events.
    pub fn track_ids(&self, id: impl Fn(usize) -> String) -> Vec<String> {
        self.tracks.iter().map(|t| t.map_or_else(|| UNEXPLAINED_ID.to_string(), &id)).collect()
    }

    /// Per-event scores from the explained events' scores (in event order); unexplained events get z = 0.
    pub fn per_event_scores(&self, scored: Vec<EventScore>) -> Vec<EventScore> {
        let mut it = scored.into_iter();
        self.tracks
            .iter()
            .map(|t| match t {
                Some(_) => it.next().expect("one score per explained event"),
                None => EventScore { z: 0.0, f0: 0.0, coverage: 0.0 },
            })
            .collect()
    }
}

/// Enumerate hypotheses for one observer position from the CPA of each nearby track (index = track index).
/// `half_diag_m` is the scored cell's half-diagonal (0 for a point), used as gate slack (see `soft`).
pub fn associate(
    events: &[EventSpec],
    cpas: &[Option<Cpa>],
    duration_s: f64,
    p: &AssocParams,
    half_diag_m: f64,
) -> Vec<Hypothesis> {
    let owner: Vec<usize> = (0..cpas.len()).collect();
    associate_passes(events, &Passes { cpas, owner: &owner }, &vec![None; events.len()], duration_s, p, half_diag_m)
}

/// Every pass the nearby flights make: `owner[i]` is the flight of `cpas[i]`. A flight's nearest pass comes first, at
/// its own index.
pub struct Passes<'a> {
    pub cpas: &'a [Option<Cpa>],
    pub owner: &'a [usize],
}

/// `associate` with several passes per flight, and with the pairings of events matched along whole paths
/// (`search::path`) given in `followed`.
pub fn associate_passes(
    events: &[EventSpec],
    passes: &Passes<'_>,
    followed: &[Option<Vec<(usize, Admit)>>],
    duration_s: f64,
    p: &AssocParams,
    half_diag_m: f64,
) -> Vec<Hypothesis> {
    let Passes { cpas, owner } = *passes;
    let slack = p.soft.slack_m(half_diag_m);
    let options: Vec<Vec<Choice>> = events
        .iter()
        .zip(followed)
        .map(|(e, f)| {
            if let Some(f) = f {
                return f.iter().copied().map(Some).collect();
            }
            let mut o: Vec<(usize, Admit)> = cpas
                .iter()
                .enumerate()
                .filter_map(|(i, c)| c.as_ref().and_then(|c| p.soft.admit(e, c, p.t_start_prior, slack)).map(|a| (i, a)))
                .collect();
            o.sort_by(|a, b| a.1.cost_z.total_cmp(&b.1.cost_z));
            o.into_iter().map(Some).collect()
        })
        .collect();
    let windows: Vec<(f64, f64)> = events.iter().map(|e| e.window).collect();
    let mut out = cheapest(&options, owner, &windows, false, p);
    // Partial hypotheses get their own budget and cap, so full ones are exactly those of the default.
    if p.unexplained_cost.is_some() {
        let with_none: Vec<Vec<Choice>> = options.iter().map(|o| o.iter().copied().chain([None]).collect()).collect();
        out.extend(cheapest(&with_none, owner, &windows, true, p));
    }
    for h in &mut out {
        silence(passes, h, duration_s, p);
    }
    out
}

/// Slant range beyond which a CPA cannot affect `associate` at this `half_diag_m`: the outer soft-gate
/// bound or the silence range. The 1e-9 relative margin keeps `sqrt` rounding at the boundary safe.
pub fn cpa_reach_m(events: &[EventSpec], p: &AssocParams, half_diag_m: f64) -> f64 {
    let slack = p.soft.slack_m(half_diag_m);
    events.iter().map(|e| p.soft.max_slant_m(e, slack)).fold(p.silence_range_m, f64::max) * (1.0 + 1e-9)
}

/// Recording-start window wide enough for every clock `associate` can admit for `events` at this `half_diag_m`.
pub fn clock_window(events: &[EventSpec], p: &AssocParams, half_diag_m: f64) -> (f64, f64) {
    let slack = p.soft.slack_m(half_diag_m);
    let pad = events.iter().map(|e| p.soft.max_clock_pad_s(e, slack)).fold(0.0, f64::max);
    (p.t_start_prior.0 - pad, p.t_start_prior.1 + pad)
}

/// One event's pairing; None = unexplained.
type Choice = Option<(usize, Admit)>;

/// The `max_hypotheses` cheapest (by gate cost) full (`partial` false) or partial hypotheses.
fn cheapest(opts: &[Vec<Choice>], owner: &[usize], windows: &[(f64, f64)], partial: bool, p: &AssocParams) -> Vec<Hypothesis> {
    let mut out = Vec::new();
    let mut stack = Vec::with_capacity(opts.len());
    let budget = p.max_hypotheses.saturating_mul(ENUM_FACTOR);
    let list = Listing { opts, owner, windows, partial, p, budget, rest: rest(opts) };
    if partial {
        expand(&list, &mut stack, &mut out);
        out.sort_by(|a, b| a.gate_cost.total_cmp(&b.gate_cost));
        out.truncate(p.max_hypotheses);
    } else if p.max_hypotheses > 0 {
        cheapest_full(&list, 0.0, &mut stack, &mut out);
    }
    out
}

/// The least the events from `k` on can add to the gate cost.
fn rest(opts: &[Vec<Choice>]) -> Vec<f64> {
    let least = |o: &Vec<Choice>| o.iter().map(|c| c.map_or(0.0, |c| c.1.cost_z)).fold(f64::INFINITY, f64::min);
    let mut rest = vec![0.0; opts.len() + 1];
    for k in (0..opts.len()).rev() {
        rest[k] = rest[k + 1] + least(&opts[k]);
    }
    rest
}

/// What `expand` lists hypotheses from.
struct Listing<'a> {
    opts: &'a [Vec<Choice>],
    owner: &'a [usize],
    /// Audio window of each event.
    windows: &'a [(f64, f64)],
    partial: bool,
    p: &'a AssocParams,
    /// Used for partial ones only.
    budget: usize,
    /// `rest`.
    rest: Vec<f64>,
}

impl Listing<'_> {
    /// Whether event `k` may take pass `i` when event `j` took `s`. A flight makes one tone at a time: a tone matched
    /// along its whole path leaves nothing of it for another event heard at the same moment.
    fn compatible(&self, (j, s): (usize, &(usize, Admit)), (k, i, a): (usize, usize, &Admit)) -> bool {
        let along = [&s.1, a].iter().filter(|a| a.f0_range.is_some()).count();
        let tol = match along {
            2 => self.p.clock_tol_s.min(2.0 * FOLLOWED_SWEEP_S),
            _ => self.p.clock_tol_s,
        };
        let apart = if along > 0 { self.owner[s.0] != self.owner[i] || !overlap(self.windows[j], self.windows[k]) } else { s.0 != i };
        apart && (s.1.clock - a.clock).abs() <= tol + s.1.tau_s + a.tau_s
    }
}

/// True when two events share more than a fifth of the shorter one.
fn overlap(a: (f64, f64), b: (f64, f64)) -> bool {
    a.1.min(b.1) - a.0.max(b.0) > 0.2 * (a.1 - a.0).min(b.1 - b.0)
}

/// Clock of a hypothesis. A tone matched along a whole path fixes the start time to a second or two and is scored over
/// `FOLLOWED_SWEEP_S` only, so such pairings set the clock alone; a straight pass knows it to several seconds.
fn shared_clock<'a>(taken: impl Iterator<Item = &'a Admit> + Clone) -> f64 {
    let along = taken.clone().filter(|a| a.f0_range.is_some()).map(|a| a.clock);
    let (lo, hi) = along.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), c| (lo.min(c), hi.max(c)));
    if lo <= hi {
        return 0.5 * (lo + hi);
    }
    // Plain mean on purpose: an inverse-σ_t² mean moved N788BM_R03 41 → 364 m (band width ≠ error).
    taken.clone().map(|a| a.clock).sum::<f64>() / taken.count() as f64
}

/// The cheapest hypotheses that explain every event, cheapest first and among equals the first met, into `out`. A branch
/// is left as soon as nothing below it can still be among them.
fn cheapest_full(list: &Listing<'_>, cost: f64, stack: &mut Vec<Choice>, out: &mut Vec<Hypothesis>) {
    let most = list.p.max_hypotheses;
    let k = stack.len();
    if k == list.opts.len() {
        let h = hypothesis(stack);
        let at = out.partition_point(|o| o.gate_cost.total_cmp(&h.gate_cost).is_le());
        if k > 0 && at < most {
            out.truncate(most - 1);
            out.insert(at, h);
        }
        return;
    }
    for &c in &list.opts[k] {
        let Some((i, a)) = c else { continue };
        // The margin is for sums taken in another order.
        let least = cost + a.cost_z + list.rest[k + 1];
        if out.len() == most && least > out[most - 1].gate_cost + 1e-9 * (1.0 + least.abs()) {
            continue;
        }
        if stack.iter().enumerate().filter_map(|(j, s)| Some((j, s.as_ref()?))).all(|s| list.compatible(s, (k, i, &a))) {
            stack.push(c);
            cheapest_full(list, cost + a.cost_z, stack, out);
            stack.pop();
        }
    }
}

fn hypothesis(stack: &[Choice]) -> Hypothesis {
    let clock = shared_clock(stack.iter().flatten().map(|s| &s.1));
    let gate_cost = stack.iter().flatten().map(|s| s.1.cost_z).sum();
    let tracks = stack.iter().map(|s| s.map(|s| s.0)).collect();
    let f0_ranges = stack.iter().map(|s| s.and_then(|s| s.1.f0_range)).collect();
    Hypothesis { tracks, f0_ranges, clock, unexplained: 0, gate_cost, silence_nats: 0.0 }
}

fn expand(list: &Listing<'_>, stack: &mut Vec<Choice>, out: &mut Vec<Hypothesis>) {
    let Listing { opts, partial, budget, .. } = *list;
    if out.len() >= budget {
        return;
    }
    if stack.len() == opts.len() {
        let n = stack.iter().flatten().count();
        if n == 0 || (n < stack.len()) != partial {
            return;
        }
        out.push(hypothesis(stack));
        return;
    }
    // A partial pass never walks into a full leaf.
    let only_none = partial && stack.len() + 1 == opts.len() && stack.iter().all(Option::is_some);
    for &c in &opts[stack.len()] {
        let fits = c.is_none_or(|(i, a)| {
            !only_none
                && stack.iter().enumerate().filter_map(|(j, s)| Some((j, s.as_ref()?))).all(|s| list.compatible(s, (stack.len(), i, &a)))
        });
        if fits {
            stack.push(c);
            expand(list, stack, out);
            stack.pop();
        }
    }
}

/// Sets the silence count and likelihood cost of `h`: audible flights that go by while the recording runs and that no
/// event is assigned to. A flight that goes by more than once counts once, at its nearest pass during the recording.
fn silence(passes: &Passes<'_>, h: &mut Hypothesis, duration_s: f64, p: &AssocParams) {
    let Passes { cpas, owner } = *passes;
    let (a, b) = (h.clock, h.clock + duration_s);
    let heard: Vec<usize> = h.tracks.iter().flatten().map(|&i| owner[i]).collect();
    let s = &p.silence;
    let mut silent: Vec<(usize, &Cpa)> = Vec::new();
    for (i, c) in cpas.iter().enumerate().filter_map(|(i, c)| Some((owner[i], c.as_ref()?))) {
        if heard.contains(&i) || c.t_arrive < a || c.t_arrive > b || c.slant_m > p.silence_range_m || !s.counts(c) {
            continue;
        }
        match silent.iter_mut().find(|(j, _)| *j == i) {
            Some(near) if c.slant_m < near.1.slant_m => near.1 = c,
            Some(_) => {}
            None => silent.push((i, c)),
        }
    }
    let (mut n, mut nats) = (0, 0.0);
    for (_, c) in silent {
        n += 1;
        if s.mode == SilenceMode::Likelihood {
            nats += s.miss_cost_nats(c.slant_m);
        }
    }
    (h.unexplained, h.silence_nats) = (n, nats);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(window: (f64, f64), t_cpa_audio: f64) -> EventSpec {
        EventSpec {
            window,
            t_cpa_audio,
            d_range: (200.0, 3000.0),
            v_range: (30.0, 120.0),
            f0_range: (70.0, 110.0),
            t_cpa_halfwidth_s: 5.0,
            kappa_range: None,
            tone: None,
        }
    }

    fn pass(t_arrive: f64, slant_m: f64) -> Option<Cpa> {
        Some(Cpa { t_emit: t_arrive - slant_m / 340.0, t_arrive, slant_m, ground_speed: 60.0, at_track_end: false })
    }

    fn along(clock: f64) -> Admit {
        Admit { clock, tau_s: 0.0, cost_z: 0.0, f0_range: Some((80.0, 100.0)) }
    }

    fn params() -> AssocParams {
        AssocParams { t_start_prior: (-60.0, 60.0), ..Default::default() }
    }

    /// Flight 0 followed along a tone over 0..100 s; the straight event passes at 300 s.
    fn list(cpas: &[Option<Cpa>], owner: &[usize], tone: (f64, f64), along_flight: usize) -> Vec<Hypothesis> {
        let events = [event(tone, 50.0), event((280.0, 320.0), 300.0)];
        associate_passes(&events, &Passes { cpas, owner }, &[Some(vec![(along_flight, along(0.0))]), None], 600.0, &params(), 0.0)
    }

    #[test]
    fn a_followed_tone_sets_the_clock() {
        // The straight pass puts the start 7 s later, within what its fit allows.
        let h = list(&[pass(50.0, 500.0), pass(307.0, 800.0)], &[0, 1], (0.0, 100.0), 0);
        let both = h.iter().find(|h| h.tracks == [Some(0), Some(1)]).expect("both events explained");
        assert_eq!(both.clock, 0.0);
    }

    #[test]
    fn one_flight_can_explain_a_turn_and_a_later_pass() {
        let cpas = [pass(50.0, 500.0), pass(300.0, 900.0)];
        let explained = |tone| list(&cpas, &[0, 0], tone, 0).iter().any(|h| h.tracks == [Some(0), Some(1)]);
        assert!(explained((0.0, 100.0)));
        assert!(!explained((0.0, 315.0)), "but not two tones at once");
        // Also when the later pass is the flight's nearest, which shares its index.
        let h = list(&[pass(300.0, 500.0)], &[0], (0.0, 100.0), 0);
        assert!(h.iter().any(|h| h.tracks == [Some(0), Some(0)]));
    }

    #[test]
    fn a_silent_flight_counts_whichever_pass_falls_in_the_recording() {
        // Flight 1 is nearest before the recording starts, then goes by twice while it runs.
        let cpas = [pass(300.0, 800.0), pass(-500.0, 400.0), pass(200.0, 900.0), pass(400.0, 700.0)];
        let h = associate_passes(&[event((280.0, 320.0), 300.0)], &Passes { cpas: &cpas, owner: &[0, 1, 1, 1] }, &[None], 600.0, &params(), 0.0);
        let h = h.iter().find(|h| h.tracks == [Some(0)]).unwrap();
        assert_eq!(h.unexplained, 1);
    }

    #[test]
    fn what_is_measured_agrees_with_what_is_admitted() {
        let p = params();
        for (d, t) in [(300.0, 300.0), (500.0, 300.0), (3000.0, 300.0), (300.0, 900.0)] {
            let (e, c) = (event((280.0, 320.0), 300.0), pass(t, d).unwrap());
            let ruled_out = p.soft.measure(&e, &c, p.t_start_prior).iter().any(|g| g.needs > 1.0);
            assert_eq!(ruled_out, p.soft.admit(&e, &c, p.t_start_prior, 0.0).is_none(), "{d} m, {t} s");
        }
    }

    #[test]
    fn a_cost_that_is_not_a_number_is_no_match() {
        let p = params();
        assert!(p.soft.admit(&event((280.0, 320.0), 300.0), &pass(300.0, f64::NAN).unwrap(), p.t_start_prior, 0.0).is_none());
    }
}
