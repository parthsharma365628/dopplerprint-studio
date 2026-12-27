//! Routing and handlers. Every API error is `{"error": "<human sentence>"}` with a 4xx/5xx status.
//!
//! - `GET  /api/info` → `{max_upload_bytes, version, card, phone?}`; `card` names the NVIDIA card that can be used, or is null; `phone` is there when this page can turn on an address for a phone
//! - `GET  /api/phone` → `{step}`: how far a phone got, "waiting", "reached" or "open"
//! - `POST /api/phone` `{on, ip?}` → `{url, code, ip, fingerprint, addresses: [{ip, name, unlikely}]}`: turns that address on or off, only for a page on this computer
//! - `GET  /api/jobs` → `{jobs: [Job], total}`: the newest [`LISTED`], with only what a list shows; `?before={id}` gives
//!   the ones older than that recording
//! - `POST /api/jobs` raw audio body, `X-Filename`, `X-Locate: <percent-encoded JobForm JSON>` → 202 Job
//! - `GET  /api/jobs/{id}` → Job (job.json plus `files: {html,geojson,json → url}` and `ahead`)
//! - `POST /api/jobs/{id}/rerun` JobForm JSON → 202 Job, a new job on the same audio
//! - `GET  /api/jobs/{id}/files/{html|geojson|json|gpkg|spectrogram}`
//! - `GET  /api/jobs/{id}/files/possible-{rank}.{json|geojson}` → the values and map of one possible match
//! - `POST /api/look` raw audio body, `X-Filename`, `X-Page` (a page's newer look replaces its older one) → what can be told before a search; nothing is kept
//! - `POST /api/plane` two or three recordings one after another as the body, `X-Plane: <percent-encoded {clocks, recordings: [{name, lat, lon, at_s, bytes}]}>`, `X-Page` → the path of the aircraft heard in all of them; nothing is kept
//! - `POST /api/estimate` JobForm JSON → what that search would download and how long it might take
//! - `POST /api/jobs/{id}/trace` `{settings}` → how passes are found, step by step, under those settings
//! - `POST /api/jobs/{id}/fit` `{settings, points, snap}` → the pass a hand-drawn curve gives
//! - `GET  /api/jobs/{id}/audio` → the uploaded recording
//! - `DELETE /api/jobs/{id}` → 200, removes the recording and its results; while it is being analysed → 202, stops that and keeps it

use crate::phone;
use crate::jobs::{Job, JobForm, Queue, State, Store, now, request};
use crate::assets;
use crate::backend::{LocateBackend, PlaneMic};
use crate::upload::{UploadError, display_name, percent_decode, save_audio};
use serde_json::{Value, json};
use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::Duration;
use tiny_http::{Header, Method, Request, Response};

/// How many recordings `GET /api/jobs` gives.
const LISTED: usize = 200;

const DISK_FULL: &str = "The disk is full, so the recording can't be kept. Free some space or delete old recordings here, then try again.";

type Resp = Response<Box<dyn Read + Send>>;

pub struct Ctx {
    pub store: Arc<Store>,
    pub queue: Arc<Queue>,
    pub backend: Arc<dyn LocateBackend>,
    pub max_upload: u64,
    /// Accepted `Host` header values; anything else is refused (DNS-rebinding guard). `None` when
    /// bound to all interfaces, where the LAN address is unknowable.
    pub hosts: Option<Vec<String>>,
    pub looks: Looks,
    /// Turns the phone's address on. `None` on that address itself and on anything else reached over a network.
    pub phone: Option<phone::Switch>,
    /// What a request has to know, on the phone's address.
    pub key: Option<phone::Key>,
}

/// Answers requests, each on a thread of its own, until the server is unblocked.
pub fn accept(server: Arc<tiny_http::Server>, ctx: Arc<Ctx>) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new().name("dp-serve-accept".into()).spawn(move || {
        for req in server.incoming_requests() {
            let ctx = ctx.clone();
            let _ = std::thread::Builder::new().name("dp-serve-req".into()).spawn(move || handle(&ctx, req));
        }
    })
}

/// Recordings being looked at. One is listened to at a time, and a page's newer file replaces its older one, so that
/// choosing file after file takes neither all the memory nor all the disk.
#[derive(Default)]
pub struct Looks {
    /// (page, number) of each look under way.
    now: Mutex<Vec<(String, u64)>>,
    next: AtomicU64,
    listening: Mutex<()>,
}

/// Most looks under way at once, from all pages.
const MOST_LOOKS: usize = 4;

/// One look under way, until it is dropped.
struct Turn<'a>(&'a Looks, u64);

impl Looks {
    fn list(&self) -> MutexGuard<'_, Vec<(String, u64)>> {
        self.now.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Takes the place of the page's older look. `None` when too many others are waiting.
    fn begin(&self, page: String) -> Option<Turn<'_>> {
        let mut now = self.list();
        now.retain(|(p, _)| page.is_empty() || *p != page);
        if now.len() >= MOST_LOOKS {
            return None;
        }
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        now.push((page, n));
        Some(Turn(self, n))
    }
}

impl Turn<'_> {
    fn replaced(&self) -> bool {
        !self.0.list().iter().any(|(_, n)| *n == self.1)
    }

    /// Waits until no other recording is listened to; `None` when this look was replaced meanwhile.
    fn listen(&self) -> Option<MutexGuard<'_, ()>> {
        while !self.replaced() {
            match self.0.listening.try_lock() {
                Ok(g) => return Some(g),
                Err(TryLockError::Poisoned(e)) => return Some(e.into_inner()),
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
        None
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.list().retain(|(_, n)| *n != self.1);
    }
}

/// A body that stops with an error once its look was replaced.
struct Body<'a>(&'a mut dyn Read, &'a Turn<'a>);

impl Read for Body<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.1.replaced() {
            return Err(std::io::Error::other(REPLACED));
        }
        self.0.read(buf)
    }
}

const REPLACED: &str = "Another file was chosen.";

pub fn handle(ctx: &Ctx, mut req: Request) {
    let answer = route(ctx, &mut req);
    // It may have been turned off while the answer was worked out.
    let resp = if closed(ctx) { shut() } else { answer };
    let _ = req.respond(resp);
}

fn route(ctx: &Ctx, req: &mut Request) -> Resp {
    let host = header(req, "Host").unwrap_or_default().to_ascii_lowercase();
    if ctx.hosts.as_ref().is_some_and(|hs| !hs.contains(&host)) {
        return error(421, "This app only answers on the address it was started with.");
    }
    let path = req.url().split('?').next().unwrap_or("").to_string();
    let method = req.method().clone();
    if let Some(key) = &ctx.key {
        if closed(ctx) {
            return shut();
        }
        if path.strip_prefix("/open/").is_some_and(|k| phone::same(k, &key.secret)) {
            let cookie = format!("{COOKIE}={}; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=2592000", key.secret);
            key.opened.store(true, Ordering::Relaxed);
            return Response::empty(303).with_header(h("Location", "/#new")).with_header(h("Set-Cookie", &cookie)).with_header(h("Referrer-Policy", "no-referrer")).boxed();
        }
        let known = header(req, "Cookie").is_some_and(|c| c.split(';').any(|c| c.trim().split_once('=').is_some_and(|(n, v)| n == COOKIE && phone::same(v, &key.secret))));
        if !known {
            return error(403, "Scan the code on the computer again to open DopplerPin here.");
        }
    }
    if method == Method::Get
        && let Some((body, ctype)) = assets::get(path.trim_start_matches('/'))
    {
        return Response::from_data(body)
            .with_header(h("Content-Type", ctype))
            .with_header(h("Content-Security-Policy", assets::APP_CSP))
            .with_header(h("X-Content-Type-Options", "nosniff"))
            .boxed();
    }
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    match (method, parts.as_slice()) {
        (Method::Get, ["api", "info"]) => ok(json!({ "max_upload_bytes": ctx.max_upload, "version": env!("CARGO_PKG_VERSION"), "card": ctx.backend.card(), "phone": ctx.phone.as_ref().map(|p| json!({ "on": p.is_on() })) })),
        (Method::Get, ["api", "phone"]) => match &ctx.phone {
            Some(p) => ok(json!({ "step": p.step() })),
            None => not_found(),
        },
        (Method::Post, ["api", "phone"]) => for_phone(ctx, req),
        (Method::Get, ["api", "jobs"]) => ok(library(ctx, before(req.url()).as_deref())),
        (Method::Post, ["api", "jobs"]) => create(ctx, req),
        (Method::Post, ["api", "look"]) => look(ctx, req),
        (Method::Post, ["api", "plane"]) => plane(ctx, req),
        (Method::Post, ["api", "logs"]) => flight_log(ctx, req),
        (Method::Post, ["api", "overhead"]) => overhead(ctx, req),
        (Method::Post, ["api", "estimate"]) => estimate(ctx, req),
        (Method::Get, ["api", "jobs", id]) => match ctx.store.load(id) {
            Some(job) => ok(view(ctx, &job)),
            None => not_found(),
        },
        (Method::Post, ["api", "jobs", id, "rerun"]) => rerun(ctx, req, id),
        (Method::Post, ["api", "jobs", id, "trace"]) => ask(ctx, req, id, |audio, body| ctx.backend.trace(audio, &body["settings"])),
        (Method::Post, ["api", "jobs", id, "fit"]) => ask(ctx, req, id, |audio, body| ctx.backend.fit(audio, &body["settings"], &body)),
        (Method::Delete, ["api", "jobs", id]) => delete(ctx, id),
        (Method::Get, ["api", "jobs", id, "audio"]) => audio(ctx, id),
        (Method::Get, ["api", "jobs", id, "files", kind]) => file(ctx, id, kind),
        (Method::Get | Method::Post, _) => not_found(),
        _ => error(405, "Method not allowed."),
    }
}

/// Body is the raw audio; the form travels as percent-encoded JSON in `X-Locate`. Custom headers
/// force a CORS preflight, which we never grant, so other sites can't post here.
fn create(ctx: &Ctx, req: &mut Request) -> Resp {
    let form = match header(req, "X-Locate").map(|s| parse_form(&percent_decode(&s))).unwrap_or(Err("Missing request details.".into())) {
        Ok(f) => f,
        Err(e) => return error(400, &e),
    };
    if req.body_length().is_some_and(|n| n as u64 > ctx.max_upload) {
        return too_large(ctx);
    }
    if let Err(e) = logs_here(ctx, &form) {
        return error(400, &e);
    }
    if !form.also.is_empty() {
        return error(400, "Upload the recording first, then search it together with others.");
    }
    let file_name = display_name(&header(req, "X-Filename").unwrap_or_default());
    let (id, dir) = match ctx.store.reserve() {
        Ok(r) => r,
        Err(e) => return error(500, &format!("Couldn't create a job folder: {e:#}")),
    };
    let length = req.body_length();
    let saved = save_audio(req.as_reader(), ctx.max_upload, &dir);
    let (audio, bytes) = match saved.and_then(|s| if length.is_some_and(|l| l as u64 != s.1) { Err(UploadError::CutOff) } else { Ok(s) }) {
        Ok(r) => r,
        Err(e) => {
            ctx.store.discard(&id);
            return refused(ctx, e);
        }
    };
    enqueue(ctx, Job { source: id.clone(), attempt: 1, id, created: 0, updated: 0, file_name, audio, bytes, form, state: State::Queued, events: vec![], outcome: None })
}

fn refused(ctx: &Ctx, e: UploadError) -> Resp {
    match e {
        UploadError::TooLarge => too_large(ctx),
        UploadError::Empty => error(400, "The upload was empty."),
        UploadError::NotAudio => {
            error(415, "That doesn't look like an audio file. Try WAV, MP3, FLAC, OGG or M4A (from a phone's voice recorder), or a phone video (MP4 or MOV).")
        }
        UploadError::CutOff => error(400, "The upload was cut off. Send the recording again."),
        UploadError::DiskFull => error(507, DISK_FULL),
        UploadError::Io(e) => error(500, &format!("Saving the upload failed: {e}")),
    }
}

/// `{saved, heard, error}` of a recording just chosen: when its metadata says it was made, and whether a plane that could
/// place it is heard. `X-Filename` is required, which forces a preflight like `X-Locate` does.
fn look(ctx: &Ctx, req: &mut Request) -> Resp {
    if header(req, "X-Filename").is_none() {
        return error(400, "Missing request details.");
    }
    if req.body_length().is_some_and(|n| n as u64 > ctx.max_upload) {
        return too_large(ctx);
    }
    let Some(turn) = ctx.looks.begin(header(req, "X-Page").unwrap_or_default()) else {
        return error(503, "Other recordings are being checked. Try again in a moment.");
    };
    let length = req.body_length();
    let dir = match ctx.store.reserve_look() {
        Ok(d) => d,
        Err(e) => return error(500, &format!("{e:#}")),
    };
    let resp = match save_audio(&mut Body(req.as_reader(), &turn), ctx.max_upload, &dir) {
        _ if turn.replaced() => error(409, REPLACED),
        Err(e) => refused(ctx, e),
        // The page went away or chose another file while sending.
        Ok((_, n)) if length.is_some_and(|l| l as u64 != n) => error(400, "The file didn't arrive whole."),
        Ok((name, _)) => {
            let audio = dir.join(name);
            let saved = catch_unwind(AssertUnwindSafe(|| ctx.backend.saved_time(&audio))).unwrap_or(Value::Null);
            let one = turn.listen();
            let heard = catch_unwind(AssertUnwindSafe(|| if one.is_some() { ctx.backend.listen(&audio) } else { anyhow::bail!(REPLACED) })).unwrap_or_else(|_| Err(anyhow::anyhow!("The recording couldn't be checked.")));
            let (heard, wrong) = heard.map_or_else(|e| (Value::Null, json!(format!("{e:#}"))), |v| (v, Value::Null));
            ok(json!({ "saved": saved, "heard": heard, "error": wrong }))
        }
    };
    let _ = std::fs::remove_dir_all(&dir);
    resp
}

/// What `X-Plane` says.
#[derive(serde::Deserialize)]
struct PlaneForm {
    clocks: String,
    recordings: Vec<PlaneMic>,
}

/// The path of an aircraft heard at two or three places. The recordings come as one body, so that nothing has to be kept
/// between requests. `X-Plane` is required, which forces a preflight like `X-Locate` does.
fn plane(ctx: &Ctx, req: &mut Request) -> Resp {
    let Some(mut form) = header(req, "X-Plane").and_then(|s| serde_json::from_str::<PlaneForm>(&percent_decode(&s)).ok()) else {
        return error(400, "Missing request details.");
    };
    if !(2..=3).contains(&form.recordings.len()) {
        return error(400, "Add two or three recordings.");
    }
    let total = form.recordings.iter().fold(0u64, |n, m| n.saturating_add(m.bytes));
    if total > ctx.max_upload {
        return error(413, &format!("These recordings are larger than {} together. Trim them to the part with the plane.", megabytes(ctx.max_upload)));
    }
    if req.body_length().map(|n| n as u64) != Some(total) {
        return error(400, "The recordings didn't arrive whole.");
    }
    let Some(turn) = ctx.looks.begin(header(req, "X-Page").unwrap_or_default()) else {
        return error(503, "Other recordings are being checked. Try again in a moment.");
    };
    let dir = match ctx.store.reserve_look() {
        Ok(d) => d,
        Err(e) => return error(500, &format!("{e:#}")),
    };
    let mut body = Body(req.as_reader(), &turn);
    let mut wrong = None;
    for (i, m) in form.recordings.iter_mut().enumerate() {
        m.name = display_name(&m.name);
        let own = dir.join(i.to_string());
        let saved = std::fs::create_dir_all(&own).map_err(UploadError::from).and_then(|()| save_audio(&mut (&mut body).take(m.bytes), ctx.max_upload, &own));
        match saved {
            Ok((name, n)) if n == m.bytes => m.audio = own.join(name),
            Ok(_) => wrong = Some(error(400, "The recordings didn't arrive whole.")),
            Err(e) => wrong = Some(refused(ctx, e)),
        }
        if wrong.is_some() {
            break;
        }
    }
    let one = if wrong.is_none() { turn.listen() } else { None };
    let resp = match (wrong, one) {
        _ if turn.replaced() => error(409, REPLACED),
        (Some(r), _) => r,
        (None, None) => error(409, REPLACED),
        (None, Some(_one)) => match catch_unwind(AssertUnwindSafe(|| ctx.backend.plane(&form.recordings, &form.clocks))) {
            Ok(Ok(v)) => ok(v),
            Ok(Err(e)) => error(422, &format!("{e:#}")),
            Err(_) => error(500, "Working out the plane's path failed unexpectedly."),
        },
    };
    let _ = std::fs::remove_dir_all(&dir);
    resp
}

/// What a search would take. A POST with JSON for the same reason as `overhead`: it can look up a place name.
fn estimate(ctx: &Ctx, req: &mut Request) -> Resp {
    let form = match json_body(req) {
        Ok(b) => parse_form(&b),
        Err(r) => return r,
    };
    let form = match form {
        Ok(f) if f.start.is_none() => return error(400, "Say when the recording could have started."),
        Ok(f) => f,
        Err(e) => return error(400, &e),
    };
    if let Err(e) = logs_here(ctx, &form) {
        return error(400, &e);
    }
    match catch_unwind(AssertUnwindSafe(|| ctx.backend.estimate(&request(&ctx.store, &form)))) {
        Ok(Ok(v)) => ok(v),
        Ok(Err(e)) => error(422, &format!("{e:#}")),
        Err(_) => error(500, "Working out what the search needs failed unexpectedly."),
    }
}

/// Planes about to pass a place. A POST with JSON, so that no other site can make this one ask.
fn overhead(ctx: &Ctx, req: &mut Request) -> Resp {
    let body = match json_body(req) {
        Ok(b) => serde_json::from_str::<Value>(&b).unwrap_or(Value::Null),
        Err(r) => return r,
    };
    let Some(near) = body["near"].as_str().map(str::trim).filter(|n| !n.is_empty() && n.len() <= 200) else {
        return error(400, "Say roughly where you are.");
    };
    // Sea level when the page couldn't find out.
    let ground = body["ground_m"].as_f64().unwrap_or(0.0).clamp(-500.0, 9000.0);
    match catch_unwind(AssertUnwindSafe(|| ctx.backend.overhead(near, ground, body["source"].as_str().unwrap_or("adsb.lol")))) {
        Ok(Ok(v)) => ok(v),
        Ok(Err(e)) => error(422, &format!("{e:#}")),
        Err(_) => error(500, "Looking for planes failed unexpectedly."),
    }
}

/// Keeps a flight log and says what is in it. `X-Filename` is required, which forces a preflight like `X-Locate` does.
fn flight_log(ctx: &Ctx, req: &mut Request) -> Resp {
    let Some(name) = header(req, "X-Filename") else { return error(400, "Missing request details.") };
    let mut bytes = Vec::new();
    let most = MAX_LOG.min(ctx.max_upload);
    match req.as_reader().take(most + 1).read_to_end(&mut bytes) {
        Ok(0) => return error(400, "The flight log is empty."),
        Ok(n) if n as u64 > most => return error(413, &format!("That flight log is over {}. Export only the flight you need.", megabytes(most))),
        Ok(_) => {}
        Err(_) => return error(400, "Couldn't read the request."),
    }
    if closed(ctx) {
        return shut();
    }
    ctx.store.drop_unused_logs(LOG_KEPT_S);
    let kept = ctx.store.reserve_log(display_name(&name)).and_then(|(log, path)| Ok(std::fs::write(&path, bytes).map(|()| (log, path))?));
    let (log, path) = match kept {
        Ok(k) => k,
        Err(e) => return error(500, &format!("Couldn't keep the flight log: {e:#}")),
    };
    let read = catch_unwind(AssertUnwindSafe(|| ctx.backend.read_log(&path))).unwrap_or_else(|_| Err(anyhow::anyhow!("The flight log couldn't be read.")));
    match read {
        // Nobody will learn its id.
        Ok(_) if closed(ctx) => {
            let _ = std::fs::remove_dir_all(path.parent().unwrap_or(&path));
            shut()
        }
        Ok(v) => ok(json!({ "id": log.id, "name": log.name, "holds": v })),
        Err(e) => {
            let _ = std::fs::remove_dir_all(path.parent().unwrap_or(&path));
            error(422, &format!("{e:#}"))
        }
    }
}

/// Same audio, new answers (typically after a needs-input result). Requires a JSON content type,
/// which likewise forces a preflight.
/// The cookie that lets a phone in once it has opened the address with the secret.
const COOKIE: &str = "dopplerprint";

fn for_phone(ctx: &Ctx, req: &mut Request) -> Resp {
    let Some(switch) = &ctx.phone else { return error(403, "Only a page on the computer itself can turn this on.") };
    let body: Value = match json_body(req) {
        Ok(b) => serde_json::from_str(&b).unwrap_or_default(),
        Err(r) => return r,
    };
    // A request that isn't understood changes nothing.
    let Some(on) = body["on"].as_bool() else { return error(400, "Say whether to turn the phone's address on or off.") };
    if !on {
        switch.off();
        return ok(json!({ "url": null }));
    }
    let ip = match &body["ip"] {
        Value::Null => None,
        v => match v.as_str().and_then(|s| s.parse().ok()) {
            Some(i) => Some(i),
            None => return error(400, "That isn't a network address."),
        },
    };
    match switch.on(ctx, ip).and_then(|s| Ok(json!({ "code": phone::code(&s.url)?, "url": s.url, "ip": s.ip, "fingerprint": s.fingerprint, "addresses": s.addresses }))) {
        Ok(v) => ok(v),
        Err(e) => error(409, &e.to_string()),
    }
}

fn rerun(ctx: &Ctx, req: &mut Request, id: &str) -> Resp {
    let body = match json_body(req) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let Some(prev) = ctx.store.load(id) else { return not_found() };
    let form = match parse_form(&body) {
        Ok(f) => f,
        Err(e) => return error(400, &e),
    };
    if let Err(e) = logs_here(ctx, &form) {
        return error(400, &e);
    }
    let form = match known(ctx, &prev, form) {
        Ok(f) => f,
        Err(e) => return error(400, &e),
    };
    let (new_id, dir) = match ctx.store.reserve() {
        Ok(r) => r,
        Err(e) => return error(500, &format!("Couldn't create a job folder: {e:#}")),
    };
    let src = ctx.store.dir(&prev.id).join(&prev.audio);
    let dst = dir.join(&prev.audio);
    if std::fs::hard_link(&src, &dst).or_else(|_| std::fs::copy(&src, &dst).map(|_| ())).is_err() {
        ctx.store.discard(&new_id);
        return error(410, "The original recording is no longer available. Please upload it again.");
    }
    let source = if prev.source.is_empty() { prev.id.clone() } else { prev.source.clone() };
    // Until the new one is saved, so that two at once don't get the same number.
    let _one = ctx.store.numbering();
    let tries = ctx.store.list(usize::MAX).iter().filter(|j| j.source == source).map(|j| j.attempt).max();
    let attempt = tries.unwrap_or(1).max(prev.attempt) + 1;
    enqueue(ctx, Job { id: new_id, source, attempt, state: State::Queued, events: vec![], outcome: None, form, ..prev })
}

/// Most other recordings searched together with one.
const ALSO: usize = 7;

/// A log that is named but isn't here would leave its aircraft out of the search without a word.
fn logs_here(ctx: &Ctx, form: &JobForm) -> Result<(), String> {
    match form.logs.iter().find(|l| !ctx.store.log(l).is_some_and(|p| p.is_file())) {
        Some(l) => Err(format!("The flight log {} isn't here any more. Add it again or leave it out.", l.name)),
        None => Ok(()),
    }
}

/// Fills in the names of the other recordings of a form, and refuses ones that can't be searched with `job`.
fn known(ctx: &Ctx, job: &Job, mut form: JobForm) -> Result<JobForm, String> {
    let sound = |j: &Job| if j.source.is_empty() { j.id.clone() } else { j.source.clone() };
    let mut sounds = vec![sound(job)];
    for a in &mut form.also {
        let Some(o) = ctx.store.load(&a.id) else { return Err("One of the other recordings isn't here any more.".into()) };
        if o.form.start.is_none() {
            return Err(format!("{} has no start time yet. Add it there first.", o.file_name));
        }
        // The same sound twice would count its evidence twice.
        if sounds.contains(&sound(&o)) {
            return Err("The same recording can only be used once.".into());
        }
        sounds.push(sound(&o));
        a.name = o.file_name;
    }
    Ok(form)
}

/// Largest body of details (bytes).
const MAX_JSON: u64 = 256 * 1024;

/// Requires a JSON content type, which forces a CORS preflight that is never granted.
fn json_body(req: &mut Request) -> Result<String, Resp> {
    if !header(req, "Content-Type").is_some_and(|c| c.split(';').next().is_some_and(|t| t.trim().eq_ignore_ascii_case("application/json"))) {
        return Err(error(415, "Expected JSON."));
    }
    let mut body = String::new();
    match req.as_reader().take(MAX_JSON + 1).read_to_string(&mut body) {
        Ok(n) if n as u64 > MAX_JSON => Err(error(413, "These details are too long.")),
        Ok(_) => Ok(body),
        Err(_) => Err(error(400, "Couldn't read the request.")),
    }
}

/// A question about a stored recording that the backend answers while the page waits.
fn ask(ctx: &Ctx, req: &mut Request, id: &str, answer: impl FnOnce(&Path, Value) -> anyhow::Result<Value>) -> Resp {
    let body = json_body(req);
    if closed(ctx) {
        return shut();
    }
    let body = match body {
        Ok(b) => b,
        Err(r) => return r,
    };
    let Ok(body) = serde_json::from_str::<Value>(&body) else { return error(400, "The request wasn't valid JSON.") };
    let Some(job) = ctx.store.load(id) else { return not_found() };
    let audio = ctx.store.dir(id).join(&job.audio);
    match catch_unwind(AssertUnwindSafe(|| answer(&audio, body))) {
        Ok(Ok(v)) => ok(v),
        Ok(Err(e)) => error(422, &format!("{e:#}")),
        Err(_) => error(500, "The analysis crashed unexpectedly. Please report this recording."),
    }
}

/// Whether this is a phone's address that was turned off. A request can have arrived before.
fn closed(ctx: &Ctx) -> bool {
    ctx.key.as_ref().is_some_and(|k| !k.live.load(Ordering::SeqCst))
}

fn shut() -> Resp {
    error(403, "This address was turned off on the computer. Scan the new code there.")
}

fn enqueue(ctx: &Ctx, mut job: Job) -> Resp {
    if closed(ctx) {
        ctx.store.discard(&job.id);
        return shut();
    }
    job.created = now();
    job.updated = job.created;
    if let Err(e) = ctx.store.save(&job) {
        ctx.store.discard(&job.id);
        let full = e.downcast_ref::<std::io::Error>().is_some_and(|e| e.kind() == std::io::ErrorKind::StorageFull);
        return if full { error(507, DISK_FULL) } else { error(500, &format!("Couldn't save the job: {e:#}")) };
    }
    ctx.queue.push(job.id.clone());
    respond_json(202, &view(ctx, &job))
}

/// Cross-origin DELETE needs a CORS preflight, which is never granted.
fn delete(ctx: &Ctx, id: &str) -> Resp {
    if closed(ctx) {
        return shut();
    }
    let Some(job) = ctx.store.load(id) else { return not_found() };
    // A queued job leaves the queue first, so the worker can't pick it up half deleted.
    if job.state != State::Done && !ctx.queue.remove(id) {
        ctx.queue.stop(id);
        return respond_json(202, &json!({ "stopping": id }));
    }
    ctx.store.discard(id);
    // Its own logs go with it, unless another recording uses them.
    ctx.store.drop_logs(&job.form.logs);
    ctx.store.drop_unused_logs(LOG_KEPT_S);
    ok(json!({ "deleted": id }))
}

fn audio(ctx: &Ctx, id: &str) -> Resp {
    let Some(job) = ctx.store.load(id) else { return not_found() };
    let Ok(f) = std::fs::File::open(ctx.store.dir(id).join(&job.audio)) else { return not_found() };
    Response::from_file(f)
        .with_header(h("Content-Type", "application/octet-stream"))
        .with_header(h("X-Content-Type-Options", "nosniff"))
        .boxed()
}

fn file(ctx: &Ctx, id: &str, kind: &str) -> Resp {
    let Some(job) = ctx.store.load(id) else { return not_found() };
    let Some(path) = ctx.store.artifact(&job, kind) else { return not_found() };
    let Ok(f) = std::fs::File::open(&path) else { return not_found() };
    let ctype = match kind {
        "html" => "text/html; charset=utf-8",
        k if k.ends_with("geojson") => "application/geo+json",
        "gpkg" => "application/geopackage+sqlite3",
        _ => "application/json",
    };
    let resp = Response::from_file(f).with_header(h("Content-Type", ctype)).boxed();
    // The viewer may load map tiles and scripts, but must never reach this API with our origin.
    if kind == "html" { resp.with_header(h("Content-Security-Policy", "sandbox allow-scripts allow-popups")) } else { resp }
}

/// Largest flight log, and how long one that no recording uses is kept (s).
const MAX_LOG: u64 = 50 * 1024 * 1024;
pub const LOG_KEPT_S: u64 = 86_400;

fn parse_form(raw: &str) -> Result<JobForm, String> {
    let mut f: JobForm = serde_json::from_str(raw).map_err(|_| "The request details weren't valid JSON.".to_string())?;
    // Cut off, a place could be another one.
    for (what, s, max) in [
        ("start time", &mut f.start, 64),
        ("place", &mut f.near, 200),
        ("claimed place", &mut f.claim, 200),
        ("choice of flight data", &mut f.flights, 16),
        ("search method", &mut f.engine, 16),
        ("choice of processor", &mut f.device, 16),
    ] {
        *s = s.take().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        if s.as_ref().is_some_and(|s| s.chars().count() > max) {
            return Err(format!("The {what} is too long."));
        }
    }
    f.settings = f.settings.filter(|v| !v.is_null());
    f.passes = f.passes.filter(|v| !v.is_null());
    if f.tolerance_s.is_some_and(|t| !(0.0..=7.0 * 86400.0).contains(&t)) {
        return Err("The time window must be between 0 seconds and 7 days.".into());
    }
    if f.radius_km.is_some_and(|r| !(0.1..=50.0).contains(&r)) {
        return Err("The search radius must be between 0.1 and 50 km.".into());
    }
    if f.flights.as_deref().is_some_and(|s| !["auto", "area", "day"].contains(&s)) {
        return Err("Flight data must be \"auto\", \"area\" or \"day\".".into());
    }
    if f.days.is_some_and(|d| !(1..=31).contains(&d)) {
        return Err("A search can cover 1 to 31 days.".into());
    }
    if f.max_gb.is_some_and(|g| !(0.0..=100_000.0).contains(&g)) {
        return Err("The disk space allowed must be a number of GB.".into());
    }
    if f.engine.as_deref().is_some_and(|s| !["standard", "geodoppler"].contains(&s)) {
        return Err("The engine must be \"standard\" or \"geodoppler\".".into());
    }
    if f.device.as_deref().is_some_and(|s| !["auto", "cpu", "cuda", "cuda-light"].contains(&s)) {
        return Err("Where a search runs must be \"auto\", \"cpu\", \"cuda\" or \"cuda-light\".".into());
    }
    if f.also.len() > ALSO {
        return Err(format!("At most {} recordings can be searched together.", ALSO + 1));
    }
    if !f.also.is_empty() && (f.near.is_none() && f.claim.is_none() || f.start.is_none()) {
        return Err("Recordings can only be searched together with a start time and a place to search near.".into());
    }
    if !f.also.is_empty() && (f.days.is_some_and(|d| d > 1) || f.engine.as_deref() == Some("geodoppler")) {
        return Err("Recordings can only be searched together on known days, with the standard engine.".into());
    }
    if f.logs.len() > 5 {
        return Err("At most 5 flight logs can be searched at once.".into());
    }
    if !f.logs.is_empty() && f.near.is_none() && f.claim.is_none() {
        return Err("Your own flight log needs a place to search near.".into());
    }
    Ok(f)
}

/// The `before` of a list request.
fn before(url: &str) -> Option<String> {
    url.split_once('?')?.1.split('&').find_map(|p| p.strip_prefix("before=")).map(percent_decode).filter(|id| !id.is_empty())
}

/// The newest recordings with only what a list shows, and how many there are in all.
fn library(ctx: &Ctx, before: Option<&str>) -> Value {
    let jobs: Vec<Value> = ctx
        .store
        .list_before(before, LISTED)
        .iter()
        .map(|job| {
            let mut v = summary(job);
            for k in ["events", "audio", "bytes", "updated"] {
                v.as_object_mut().map(|o| o.remove(k));
            }
            if let Some(f) = v.get_mut("form").and_then(Value::as_object_mut) {
                f.retain(|k, _| ["start", "near", "claim", "also"].contains(&k.as_str()));
            }
            v
        })
        .collect();
    let total = if before.is_none() && jobs.len() < LISTED { jobs.len() } else { ctx.store.count() };
    json!({ "jobs": jobs, "total": total })
}

fn view(ctx: &Ctx, job: &Job) -> Value {
    let mut v = summary(job);
    let files: serde_json::Map<String, Value> = ["html", "geojson", "json", "gpkg", "spectrogram"]
        .into_iter()
        .filter(|k| ctx.store.artifact(job, k).is_some())
        .map(|k| (k.to_string(), json!(format!("/api/jobs/{}/files/{k}", job.id))))
        .collect();
    v["files"] = Value::Object(files);
    v["audio_url"] = json!(format!("/api/jobs/{}/audio", job.id));
    v["ahead"] = json!(ctx.queue.ahead_of(&job.id));
    v
}

/// A job without the paths of its files on this computer.
fn summary(job: &Job) -> Value {
    let mut v = serde_json::to_value(job).unwrap_or(Value::Null);
    if let Some(o) = v.get_mut("outcome").and_then(Value::as_object_mut) {
        for k in ["html", "geojson", "json", "result"] {
            o.remove(k);
        }
    }
    v
}

fn header(req: &Request, name: &str) -> Option<String> {
    req.headers().iter().find(|x| x.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|x| x.value.as_str().to_string())
}

fn h(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).expect("static header")
}

fn respond_json(code: u16, v: &Value) -> Resp {
    Response::from_data(v.to_string().into_bytes())
        .with_status_code(code)
        .with_header(h("Content-Type", "application/json"))
        .with_header(h("Cache-Control", "no-store"))
        .boxed()
}

fn ok(v: Value) -> Resp {
    respond_json(200, &v)
}

fn error(code: u16, msg: &str) -> Resp {
    respond_json(code, &json!({ "error": msg }))
}

fn not_found() -> Resp {
    error(404, "Not found.")
}

fn too_large(ctx: &Ctx) -> Resp {
    error(413, &format!("That file is too large. The limit is {}; trim the recording to the part with aircraft.", megabytes(ctx.max_upload)))
}

fn megabytes(bytes: u64) -> String {
    format!("{} MB", bytes / (1024 * 1024))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_look_replaces_the_pages_older_one_and_the_rest_are_limited() {
        let looks = Looks::default();
        let old = looks.begin("a".into()).unwrap();
        let busy = old.listen().unwrap();
        let waiting = looks.begin("b".into()).unwrap();
        std::thread::scope(|s| {
            let gave_up = s.spawn(|| waiting.listen().is_none());
            let newer = looks.begin("b".into()).unwrap();
            assert!(gave_up.join().unwrap(), "it left without waiting for the one being listened to");
            assert!(Body(&mut &b"sound"[..], &waiting).read(&mut [0; 5]).is_err() && !newer.replaced());
        });
        drop(busy);
        assert!(old.listen().is_some());
        let others: Vec<_> = (0..9).filter_map(|_| looks.begin(String::new())).collect();
        assert_eq!(others.len(), MOST_LOOKS - 1, "the newer look of b is over");
        drop(others);
        assert_eq!(looks.list().len(), 1);
    }
}
