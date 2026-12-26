//! Where the f0 sweep runs. `Auto` (default) gives large batches to an NVIDIA GPU when a usable one is present, and the rest to the
//! CPU. Given the same Doppler offsets both sweeps are bit-identical; CUDA computes offsets on the device,
//! equal to the CPU's to rounding (see search/gpu/mod.rs), so scores agree to ~1e-9 relative.

use super::job::{Job, materialise};
use super::score::{JointScore, ScoreMode, ScoreParams, ScoringPlane};
use super::sweep;
use crate::track::Track;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    /// Light batches on the CPU, heavy ones on the GPU.
    #[default]
    Auto,
    Cpu,
    /// Everything the GPU can score.
    Cuda,
    /// Light batches on the GPU, heavy ones on the CPU.
    #[serde(rename = "cuda-light")]
    CudaLight,
}

impl std::str::FromStr for Backend {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "auto" => Ok(Self::Auto),
            "cpu" => Ok(Self::Cpu),
            "cuda" => Ok(Self::Cuda),
            "cuda-light" => Ok(Self::CudaLight),
            _ => Err(format!("\"{s}\" is not auto, cpu, cuda or cuda-light")),
        }
    }
}

/// The name of the NVIDIA GPU, unless it is known not to work. Quick: it isn't started for this.
pub fn card() -> Option<String> {
    #[cfg(feature = "cuda")]
    return super::gpu::named();
    #[cfg(not(feature = "cuda"))]
    None
}

/// Where a sweep would run: "cpu" or "cuda (<device name>)". Starts the GPU unless `backend` is `Cpu`, which takes a moment the first time.
pub fn device(backend: Backend) -> String {
    #[cfg(feature = "cuda")]
    if backend != Backend::Cpu
        && let Ok(name) = super::gpu::device_name()
    {
        return format!("cuda ({name})");
    }
    let _ = backend;
    "cpu".into()
}

/// A batch with at least this many steps of arithmetic (`work`) is heavy: a laptop RTX 3050 beats the 16-thread processor beside it from
/// about here on (2 ms each). Measured in docs/research/faster_search_2026-12-26.md.
#[cfg(feature = "cuda")]
const HEAVY: u64 = 20_000_000;

pub struct Scorer<'a> {
    plane: &'a ScoringPlane,
    #[cfg(feature = "cuda")]
    gpu: Option<Gpu>,
}

/// The GPU's part of a `Scorer`. Starting the GPU takes time, so it waits for the first batch that goes there.
#[cfg(feature = "cuda")]
struct Gpu {
    light: bool,
    heavy: bool,
    plane: std::sync::OnceLock<Result<super::gpu::GpuPlane, String>>,
    /// Whether it scored anything.
    used: std::sync::atomic::AtomicBool,
}

#[cfg(feature = "cuda")]
impl Gpu {
    fn plane(&self, plane: &ScoringPlane) -> Result<&super::gpu::GpuPlane, String> {
        self.plane.get_or_init(|| super::gpu::GpuPlane::new(&plane.spec)).as_ref().map_err(Clone::clone)
    }

    /// Whether it was tried and can't be used.
    fn failed(&self) -> bool {
        matches!(self.plane.get(), Some(Err(_)))
    }

    /// Whether these jobs should and can be scored here. Drifting engine notes run on the CPU only.
    fn takes(&self, jobs: &[Job], p: &ScoreParams) -> bool {
        // TODO: CUDA drift sweep (gpu/sweep.cu); until then a drift grid scores on the CPU.
        if self.failed() {
            return false;
        }
        let can = p.drift_grid.is_empty() && !jobs.iter().any(|j| j.events.iter().any(|e| e.wander));
        let work = work(jobs, p);
        can && work > 0 && if work >= HEAVY { self.heavy } else { self.light }
    }
}

/// Steps of arithmetic in scoring `jobs`: frames, start times, pitches and harmonics.
#[cfg(feature = "cuda")]
fn work(jobs: &[Job], p: &ScoreParams) -> u64 {
    let one = |j: &Job| j.events.iter().map(|e| (e.frames.len() * e.n_steps) as u64).sum::<u64>() * j.n_k() as u64;
    jobs.iter().map(one).sum::<u64>() * p.harmonics.len() as u64
}

impl<'a> Scorer<'a> {
    /// `Cuda` fails without a usable GPU; the mixed choices fall back to the CPU.
    pub fn new(plane: &'a ScoringPlane, backend: Backend) -> anyhow::Result<Self> {
        if plane.mode == ScoreMode::PowerLlr {
            anyhow::ensure!(backend != Backend::Cuda, "mode = \"power_llr\" runs on the CPU only");
            return Ok(Self::cpu(plane));
        }
        match backend {
            Backend::Cpu => Ok(Self::cpu(plane)),
            Backend::Auto => Ok(Self::with_gpu(plane, false, true)),
            Backend::CudaLight => Ok(Self::with_gpu(plane, true, false)),
            Backend::Cuda => {
                let s = Self::with_gpu(plane, true, true);
                s.start().map_err(|e| anyhow::anyhow!("backend = \"cuda\": {e}"))?;
                Ok(s)
            }
        }
    }

    pub fn cpu(plane: &'a ScoringPlane) -> Self {
        Self {
            plane,
            #[cfg(feature = "cuda")]
            gpu: None,
        }
    }

    #[cfg(feature = "cuda")]
    fn with_gpu(plane: &'a ScoringPlane, light: bool, heavy: bool) -> Self {
        let gpu = super::gpu::may_work().then(|| Gpu { light, heavy, plane: Default::default(), used: Default::default() });
        Self { plane, gpu }
    }

    #[cfg(feature = "cuda")]
    fn start(&self) -> Result<(), String> {
        self.gpu.as_ref().ok_or("no NVIDIA driver (libcuda) found")?.plane(self.plane).map(|_| ())
    }

    #[cfg(not(feature = "cuda"))]
    fn with_gpu(plane: &'a ScoringPlane, _: bool, _: bool) -> Self {
        Self::cpu(plane)
    }

    #[cfg(not(feature = "cuda"))]
    fn start(&self) -> Result<(), String> {
        Err("built without the `cuda` feature".into())
    }

    pub fn plane(&self) -> &ScoringPlane {
        self.plane
    }

    /// Where the scoring so far ran: "cpu", or "cuda (<device name>)" once the GPU has scored anything.
    pub fn device(&self) -> String {
        #[cfg(feature = "cuda")]
        if let Some(g) = &self.gpu
            && g.used.load(std::sync::atomic::Ordering::Relaxed)
            && let Ok(plane) = g.plane(self.plane)
        {
            return format!("cuda ({})", plane.device_name());
        }
        "cpu".into()
    }

    /// Whether many cells should be scored at once, which only the GPU gains from. No longer once it turned out not to work.
    pub fn wants_large_batches(&self) -> bool {
        #[cfg(feature = "cuda")]
        return self.gpu.as_ref().is_some_and(|g| g.heavy && !g.failed());
        #[cfg(not(feature = "cuda"))]
        false
    }

    /// Whether jobs should leave their Doppler offsets to the scorer (`job::prepare_job_with`).
    /// `DP_CUDA_HOST_OFFSETS=1` keeps them on the CPU: tools/gpu_parity.sh's sweep bit-identity check.
    pub fn defers_offsets(&self) -> bool {
        #[cfg(feature = "cuda")]
        if self.gpu.is_some() {
            return std::env::var_os("DP_CUDA_HOST_OFFSETS").is_none_or(|v| v != "1");
        }
        false
    }

    /// One `JointScore` per job; deferred offsets index `tracks`. A failing GPU launch is reported once
    /// per batch and the batch is rescored on the CPU, offsets included.
    pub fn score(&self, jobs: &mut [Job], p: &ScoreParams, tracks: &[Track]) -> Vec<Option<JointScore>> {
        if self.plane.mode == ScoreMode::PowerLlr {
            materialise(&self.plane.spec, jobs, tracks, &[]);
            return super::power_llr::score_jobs(&self.plane.spec, jobs, p);
        }
        #[cfg(feature = "cuda")]
        if let Some(g) = self.gpu.as_ref().filter(|g| g.takes(jobs, p)) {
            match g.plane(self.plane).and_then(|plane| plane.sweep(&self.plane.spec, jobs, p, tracks)) {
                Ok((picks, evs)) => {
                    g.used.store(true, std::sync::atomic::Ordering::Relaxed);
                    return joint_scores(self.plane, jobs, p, &picks, &evs);
                }
                Err(e) => eprintln!("warning: {e}; scoring this batch on the CPU"),
            }
        }
        materialise(&self.plane.spec, jobs, tracks, &p.drift_grid);
        sweep::score_jobs(&self.plane.spec, jobs, p)
    }
}

/// `JointScore`s from the GPU's picks; `evs` holds each job's events at its pick, in job order.
#[cfg(feature = "cuda")]
fn joint_scores(
    plane: &ScoringPlane,
    jobs: &[Job],
    p: &ScoreParams,
    picks: &[super::job::Pick],
    evs: &[super::job::StepBest],
) -> Vec<Option<JointScore>> {
    let mut rest = evs;
    jobs.iter()
        .zip(picks)
        .map(|(job, &pick)| {
            let (win, tail) = rest.split_at(job.events.len());
            rest = tail;
            Some(super::job::joint(&plane.spec, job, p, pick, win))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_reads_back() {
        for (b, s) in [(Backend::Auto, "auto"), (Backend::Cpu, "cpu"), (Backend::Cuda, "cuda"), (Backend::CudaLight, "cuda-light")] {
            assert_eq!(s.parse(), Ok(b));
            assert_eq!(serde_json::to_value(b).unwrap(), s);
        }
        assert!("gpu".parse::<Backend>().is_err());
    }

    /// Light and heavy batches go where they were sent, and a drifting note never to the GPU.
    #[cfg(feature = "cuda")]
    #[test]
    fn batches_go_where_they_were_sent() {
        use crate::search::job::Prepared;
        let p = ScoreParams::default();
        let job = |steps: usize, wander: bool| Job {
            events: vec![Prepared { frames: 0..1000, offsets: Vec::new(), emit: None, drift: Vec::new(), b0_start: 0.0, b0_start_fx: 0, n_steps: steps, norm: 1.0, wander }],
            clock_nominal: 0.0,
            k_max: 0,
        };
        let gpu = |light, heavy| Gpu { light, heavy, plane: Default::default(), used: Default::default() };
        let n_k = job(1, false).n_k().max(1) as u64;
        let broken = gpu(true, true);
        assert!(broken.takes(&[job(1, false)], &p));
        let _ = broken.plane.set(Err("driver too old".into()));
        assert!(broken.failed() && !broken.takes(&[job(1, false)], &p), "tried once, not for every batch");
        let heavy = (HEAVY / (1000 * n_k * p.harmonics.len() as u64)) as usize + 1;
        for (light_on, heavy_on) in [(false, true), (true, true), (true, false), (false, false)] {
            let g = gpu(light_on, heavy_on);
            assert_eq!(g.takes(&[job(1, false)], &p), light_on);
            assert_eq!(g.takes(&[job(heavy, false)], &p), heavy_on);
            assert!(!g.takes(&[job(heavy, true)], &p));
            assert!(!g.takes(&[], &p));
        }
    }
}
