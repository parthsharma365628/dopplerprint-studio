//! The one worker thread: runs queued jobs through the backend, one at a time.

use super::{Also, Job, JobForm, Queue, State, Store, now};
use crate::backend::{LocateBackend, LocateOptions, LocateOutcome, LocateRequest, Link, Other, Progress};
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub fn spawn_worker(store: Arc<Store>, queue: Arc<Queue>, backend: Arc<dyn LocateBackend>) {
    std::thread::Builder::new()
        .name("dp-serve-worker".into())
        .spawn(move || {
            loop {
                let id = queue.pop_blocking();
                if let Some(job) = store.load(&id) {
                    run_job(&store, &queue, backend.as_ref(), job);
                }
            }
        })
        .expect("spawning worker thread");
}

/// What a form asks for, still without a recording.
pub fn request(store: &Store, f: &JobForm) -> LocateRequest {
    LocateRequest {
        start: f.start.clone(),
        tolerance_s: f.tolerance_s,
        near: f.near.clone(),
        options: LocateOptions {
            radius_km: f.radius_km,
            claim: f.claim.clone(),
            flights: f.flights.clone(),
            days: f.days,
            max_gb: f.max_gb,
            engine: f.engine.clone(),
            device: f.device.clone(),
            settings: f.settings.clone(),
            passes: f.passes.clone(),
            flight_logs: f.logs
                .iter()
                // One that can't be is still named, so that the search says it isn't there.
                .map(|l| store.log(l).unwrap_or_else(|| PathBuf::from(&l.name)))
                .collect(),
            also: f.also.iter().map(|a| other(store, a)).collect(),
        },
        ..LocateRequest::default()
    }
}

/// One that was deleted meanwhile keeps its name and has no file, which the backend then says.
fn other(store: &Store, a: &Also) -> Other {
    let Some(j) = store.load(&a.id) else { return Other { name: a.name.clone(), ..Other::default() } };
    Other { audio: store.dir(&j.id).join(&j.audio), name: j.file_name, start: j.form.start, tolerance_s: j.form.tolerance_s, settings: j.form.settings, passes: j.form.passes }
}

fn run_job(store: &Store, queue: &Queue, backend: &dyn LocateBackend, mut job: Job) {
    let dir = store.dir(&job.id);
    job.state = State::Running;
    job.updated = now();
    store.keep(&job);

    let req = LocateRequest { audio: dir.join(&job.audio), out_dir: dir.join("results"), ..request(store, &job.form) };
    let cell = RefCell::new(job);
    let on_progress = |p: Progress| {
        let mut j = cell.borrow_mut();
        // A long search reports every percent; only the newest of a stage says anything.
        if j.events.last().is_some_and(|l| l.stage == p.stage) && !["note", "long"].contains(&p.stage.as_str()) {
            j.events.pop();
        }
        j.events.push(p);
        j.updated = now();
        store.keep(&j);
    };
    let id = cell.borrow().id.clone();
    let link = Link { progress: &on_progress, stopped: &|| queue.stopped(&id) };
    let outcome = match catch_unwind(AssertUnwindSafe(|| backend.locate(req, &link))) {
        Ok(Ok(o)) => o,
        Ok(Err(_)) if queue.stopped(&id) => LocateOutcome::error("You stopped this search. The recording is still here, so you can change the details and search again."),
        Ok(Err(e)) => LocateOutcome::error(format!("{e:#}")),
        Err(_) => LocateOutcome::error("The analysis crashed unexpectedly. Please report this recording."),
    };
    let mut job = cell.into_inner();
    job.outcome = Some(store_artifacts(&dir, outcome));
    job.state = State::Done;
    job.updated = now();
    store.keep(&job);
}

/// Makes artifact paths job-relative, copying in any the backend wrote elsewhere, and moves the
/// inline result JSON to a file so job.json stays small.
fn store_artifacts(dir: &Path, mut o: LocateOutcome) -> LocateOutcome {
    let results = dir.join("results");
    if let Some(value) = o.result.take()
        && o.json.is_none()
    {
        let path = results.join("result.json");
        let written = std::fs::create_dir_all(&results)
            .and_then(|_| std::fs::write(&path, serde_json::to_vec_pretty(&value).unwrap_or_default()));
        if written.is_ok() {
            o.json = Some(path);
        }
    }
    for (slot, name) in [(&mut o.html, "result.html"), (&mut o.geojson, "result.geojson"), (&mut o.json, "result.json")] {
        *slot = slot.take().and_then(|p| relativize(dir, &results, &p, name));
    }
    o
}

fn relativize(dir: &Path, results: &Path, path: &Path, name: &str) -> Option<PathBuf> {
    let dir_c = dir.canonicalize().ok()?;
    let abs = if path.is_absolute() { path.to_path_buf() } else { dir.join(path) }.canonicalize().ok()?;
    if let Ok(rel) = abs.strip_prefix(&dir_c) {
        return Some(rel.to_path_buf());
    }
    std::fs::create_dir_all(results).ok()?;
    std::fs::copy(&abs, results.join(name)).ok()?;
    Some(Path::new("results").join(name))
}
