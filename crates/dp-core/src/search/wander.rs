//! Engine notes that move. A tone followed for minutes is rarely perfectly steady, and a changing engine note looks
//! like Doppler: held rigid, it drags the answer sideways, and left free, it would excuse any wrong position. So the
//! note may step between short blocks at the price a real engine's wander justifies, and the best such path is found
//! exactly (dynamic programming). A turn costs nothing because the flight's logged path already contains it. A sudden
//! throttle change costs a fixed amount however large it is.

use super::hypothesis::GATE_Z_PER_NAT;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WanderParams {
    /// Length (s) over which the note is taken as steady.
    pub block_s: f64,
    /// Typical change (log2 Hz) from one block to the next.
    pub sigma_log2: f64,
    /// Most a single change can cost (nats).
    pub jump_nats: f64,
}

impl Default for WanderParams {
    fn default() -> Self {
        Self { block_s: 8.0, sigma_log2: 0.0050, jump_nats: 12.0 }
    }
}

impl WanderParams {
    pub fn block_frames(&self, dt: f64) -> usize {
        ((self.block_s / dt).round() as usize).max(1)
    }

    /// Cost (score units) of moving 0, 1, 2… steps of `step_log2` between blocks.
    pub fn costs(&self, step_log2: f64, n_steps: usize) -> Vec<f64> {
        let nats = |d: usize| (0.5 * (d as f64 * step_log2 / self.sigma_log2).powi(2)).min(self.jump_nats);
        (0..n_steps.max(1)).map(|d| if d == 0 { 0.0 } else { GATE_Z_PER_NAT * nats(d) }).collect()
    }
}

/// Best total over paths of one step per block, fed block by block.
pub struct BestPath {
    /// Best total ending at each step, and the sum of the steps on that path (for the mean note).
    best: Vec<(f64, usize)>,
    next: Vec<(f64, usize)>,
    costs: Vec<f64>,
    /// Steps from which `costs` stays at its largest.
    reach: usize,
    blocks: usize,
}

impl BestPath {
    pub fn new(n_steps: usize, costs: Vec<f64>) -> Self {
        let last = costs.len() - 1;
        let reach = costs.iter().position(|c| *c >= costs[last]).unwrap_or(last);
        Self { best: vec![(0.0, 0); n_steps], next: vec![(0.0, 0); n_steps], costs, reach, blocks: 0 }
    }

    pub fn block(&mut self, gain: impl Fn(usize) -> f64) {
        if self.blocks == 0 {
            self.best.iter_mut().enumerate().for_each(|(s, b)| *b = (gain(s), s));
        } else {
            // Every move of `reach` steps or more costs the same, so one look at the best of all steps covers them.
            let any = self.best.iter().fold((f64::NEG_INFINITY, 0), |a, b| if b.0 > a.0 { *b } else { a });
            let any = (any.0 - self.costs[self.reach], any.1);
            for (s, out) in self.next.iter_mut().enumerate() {
                let mut top = if any.0 > self.best[s].0 { any } else { self.best[s] };
                let from = (s + 1).saturating_sub(self.reach);
                for (r, b) in self.best.iter().enumerate().take(s + self.reach).skip(from) {
                    let v = b.0 - self.costs[r.abs_diff(s)];
                    if v > top.0 {
                        top = (v, b.1);
                    }
                }
                *out = (top.0 + gain(s), top.1 + s);
            }
            std::mem::swap(&mut self.best, &mut self.next);
        }
        self.blocks += 1;
    }

    /// Best total and the mean step of its path.
    pub fn finish(self) -> (f64, usize) {
        let blocks = self.blocks.max(1);
        let top = self.best.into_iter().fold((f64::NEG_INFINITY, 0), |a, b| if b.0 > a.0 { b } else { a });
        (top.0, (top.1 as f64 / blocks as f64).round() as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(notes: &[usize], p: &WanderParams) -> (f64, usize) {
        let mut d = BestPath::new(21, p.costs(0.0026, 21));
        for &n in notes {
            d.block(|s| if s == n { 10.0 } else { 0.0 });
        }
        d.finish()
    }

    #[test]
    fn a_steady_note_costs_nothing_and_a_change_costs_its_price() {
        let p = WanderParams::default();
        assert_eq!(run(&[5; 6], &p), (60.0, 5));
        let one = p.costs(0.0026, 21)[1];
        assert!(one > 0.0 && (run(&[5, 5, 5, 6, 6, 6], &p).0 - (60.0 - one)).abs() < 1e-9);
    }

    #[test]
    fn a_note_that_may_not_move_still_stays_for_free() {
        let p = WanderParams { sigma_log2: 0.0, ..Default::default() };
        assert_eq!(p.costs(0.0026, 3), [0.0, p.jump_nats * GATE_Z_PER_NAT, p.jump_nats * GATE_Z_PER_NAT]);
    }

    #[test]
    fn a_throttle_change_is_capped() {
        let p = WanderParams { jump_nats: 4.0, ..Default::default() };
        let cap = 4.0 * GATE_Z_PER_NAT;
        assert!((run(&[2, 2, 2, 18, 18, 18], &p).0 - (60.0 - cap)).abs() < 1e-9);
    }
}
