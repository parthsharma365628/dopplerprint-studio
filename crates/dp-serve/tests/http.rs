use dp_serve::{FakeBackend, Handle, ServeArgs};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::{Duration, Instant};

const WAV: &[u8] = b"RIFF\x24\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\0\0\0\0";
const START: &str = "2026-05-01T14:03:00-07:00";

fn serve(jobs: &Path) -> Handle {
    let args = ServeArgs { host: "127.0.0.1".into(), port: 0, open: false, jobs: Some(jobs.into()), max_upload_mb: 1 };
    dp_serve::start(&args, Box::new(FakeBackend { step_delay: Duration::ZERO })).unwrap()
}

struct Resp {
    status: u16,
    headers: String,
    body: Vec<u8>,
}

impl Resp {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

fn request(h: &Handle, method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> Resp {
    let host = h.addr.to_string();
    let mut s = TcpStream::connect(h.addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut head = format!("{method} {path} HTTP/1.0\r\nContent-Length: {}\r\n", body.len());
    if !headers.iter().any(|(k, _)| *k == "Host") {
        head += &format!("Host: {host}\r\n");
    }
    for (k, v) in headers {
        head += &format!("{k}: {v}\r\n");
    }
    head += "\r\n";
    // The server may answer and close before reading the whole body; that's what we test for.
    let _ = s.write_all(head.as_bytes()).and_then(|_| s.write_all(body));
    let mut raw = Vec::new();
    let _ = s.read_to_end(&mut raw);
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").expect("no response head");
    let headers = String::from_utf8_lossy(&raw[..split]).to_string();
    let status = headers.split_whitespace().nth(1).unwrap().parse().unwrap();
    Resp { status, headers, body: raw[split + 4..].to_vec() }
}

fn upload(h: &Handle, name: &str, form: Value, body: &[u8]) -> Resp {
    let form = form.to_string();
    let enc: String = form.bytes().map(|b| format!("%{b:02X}")).collect();
    request(h, "POST", "/api/jobs", &[("X-Filename", name), ("X-Locate", &enc), ("Content-Type", "application/octet-stream")], body)
}

fn wait_done(h: &Handle, id: &str) -> Value {
    let t0 = Instant::now();
    loop {
        let j = request(h, "GET", &format!("/api/jobs/{id}"), &[], b"").json();
        if j["state"] == "done" {
            return j;
        }
        assert!(t0.elapsed() < Duration::from_secs(10), "job {id} never finished: {j}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn job_dirs(jobs: &Path) -> usize {
    // Not the two files that say which server has the folder.
    std::fs::read_dir(jobs).unwrap().flatten().filter(|e| e.path().is_dir()).count()
}

#[test]
fn upload_runs_to_a_found_result_with_artifacts() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    assert!(request(&h, "GET", "/", &[], b"").body.starts_with(b"<!doctype html>"));

    let r = upload(&h, "walk.wav", json!({ "start": START, "tolerance_s": 60, "near": "Livermore, CA", "claim": " Tracy, CA " }), WAV);
    assert_eq!(r.status, 202, "{}", String::from_utf8_lossy(&r.body));
    let id = r.json()["id"].as_str().unwrap().to_string();
    let job = wait_done(&h, &id);
    assert_eq!(job["outcome"]["status"], "found");
    assert_eq!(job["file_name"], "walk.wav");
    assert_eq!(job["form"]["start"], START);
    assert_eq!(job["form"]["claim"], "Tracy, CA");
    assert!(job["outcome"]["summary"]["best"]["lat"].is_f64());
    assert_eq!(job["events"].as_array().unwrap().len(), 4);

    let html = request(&h, "GET", job["files"]["html"].as_str().unwrap(), &[], b"");
    assert_eq!(html.status, 200);
    assert!(html.headers.contains("sandbox"), "result viewer must be sandboxed");
    let geo = request(&h, "GET", job["files"]["geojson"].as_str().unwrap(), &[], b"").json();
    assert_eq!(geo["type"], "FeatureCollection");

    let list = request(&h, "GET", "/api/jobs", &[], b"").json();
    assert_eq!(list["jobs"][0]["id"], id.as_str());
    assert_eq!(list["total"], 1);
    assert_eq!(list["jobs"][0]["outcome"]["status"], "found");
    for k in ["files", "events", "audio"] {
        assert!(list["jobs"][0].get(k).is_none(), "the list leaves out {k}");
    }
    h.stop();
}

#[test]
fn needs_input_then_rerun_reuses_the_upload() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let id = upload(&h, "walk.wav", json!({ "near": "Livermore" }), WAV).json()["id"].as_str().unwrap().to_string();
    let job = wait_done(&h, &id);
    assert_eq!(job["outcome"]["status"], "needs_input");
    assert_eq!(job["outcome"]["needs"], json!(["start"]));
    assert!(job["outcome"]["message"].as_str().unwrap().contains("when the recording started"));

    let body = json!({ "start": START, "tolerance_s": 300, "near": "Livermore" }).to_string();
    let no_type = request(&h, "POST", &format!("/api/jobs/{id}/rerun"), &[], body.as_bytes());
    assert_eq!(no_type.status, 415);
    let r = request(&h, "POST", &format!("/api/jobs/{id}/rerun"), &[("Content-Type", "application/json")], body.as_bytes());
    assert_eq!(r.status, 202);
    let id2 = r.json()["id"].as_str().unwrap().to_string();
    assert_ne!(id, id2);
    let job2 = wait_done(&h, &id2);
    assert_eq!(job2["outcome"]["status"], "found");
    assert_eq!(job2["file_name"], "walk.wav");
    assert!(tmp.path().join(&id2).join("audio.wav").is_file());
    h.stop();
}

#[test]
fn backend_errors_and_inconclusive_are_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    for (near, status) in [("explode", "error"), ("nowhere", "inconclusive")] {
        let id = upload(&h, "a.wav", json!({ "start": START, "near": near }), WAV).json()["id"].as_str().unwrap().to_string();
        let job = wait_done(&h, &id);
        assert_eq!(job["outcome"]["status"], status);
        assert!(!job["outcome"]["message"].as_str().unwrap().is_empty());
        assert_eq!(job["files"], json!({}));
    }
    h.stop();
}

#[test]
fn what_a_search_takes_can_be_asked_before_it_starts() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let ask = |form: Value| {
        let r = request(&h, "POST", "/api/estimate", &[("Content-Type", "application/json")], form.to_string().as_bytes());
        (r.status, r.json())
    };
    let (code, e) = ask(json!({ "start": "2026-05-01T14:00:00-07:00", "near": "Livermore, CA", "days": 7 }));
    assert_eq!((code, e["days"].as_u64(), e["windows"].as_u64()), (200, Some(7), Some(7)));
    assert_eq!(ask(json!({ "days": 7 })).0, 400);
    assert_eq!(ask(json!({ "start": "2026-05-01T14:00:00-07:00", "days": 32 })).0, 400);
    assert_eq!(request(&h, "POST", "/api/estimate", &[], b"{}").status, 415);
    assert_eq!(job_dirs(tmp.path()), 0);
}

#[test]
fn possible_matches_have_their_own_files() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let form = json!({ "start": "2026-05-01T14:00:00-07:00", "near": "Livermore, CA", "days": 7, "max_gb": 40 });
    let id = upload(&h, "a.wav", form, WAV).json()["id"].as_str().unwrap().to_string();
    let job = wait_done(&h, &id);
    assert_eq!((job["form"]["days"].as_u64(), job["form"]["max_gb"].as_f64()), (Some(7), Some(40.0)));
    let get = |kind: &str| request(&h, "GET", &format!("/api/jobs/{id}/files/{kind}"), &[], b"");
    assert_eq!(get("possible-1.json").status, 404);
    let dir = tmp.path().join(&id).join("results/possible-1");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("result.json"), "{\"status\":\"inconclusive\"}").unwrap();
    std::fs::write(dir.join("result.geojson"), "{}").unwrap();
    assert_eq!(get("possible-1.json").json()["status"], "inconclusive");
    assert_eq!(get("possible-1.geojson").status, 200);
    for bad in ["possible-2.json", "possible-1.html", "possible-.json", "possible-..%2F1.json", "possible-1"] {
        assert_eq!(get(bad).status, 404, "{bad}");
    }
}

#[test]
fn asking_for_planes_needs_json_and_a_place() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let ask = |kind: &str, body: &str| request(&h, "POST", "/api/overhead", &[("Content-Type", kind)], body.as_bytes()).status;
    assert_eq!(ask("text/plain", r#"{"near":"40,-83"}"#), 415, "another site could send this");
    assert_eq!(ask("application/json", r#"{"near":" "}"#), 400);
    assert_eq!(ask("application/json", r#"{"near":"40,-83"}"#), 422, "the fake engine can't");
    h.stop();
}

#[test]
fn flight_logs_are_kept_only_when_they_can_be_read() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let send = |headers: &[(&str, &str)], body: &[u8]| request(&h, "POST", "/api/logs", headers, body);
    assert_eq!(send(&[], b"x").status, 400, "without the header another site could send it");
    assert_eq!(send(&[("X-Filename", "a.gpx")], b"").status, 400);
    assert_eq!(send(&[("X-Filename", "a.gpx")], b"x").status, 422, "the fake engine reads none");
    let kept = std::fs::read_dir(tmp.path().join("logs")).unwrap().count();
    assert_eq!((kept, job_dirs(tmp.path())), (0, 1), "only the empty folder for logs");
    let form = |near: Value, id: &str| json!({ "start": START, "near": near, "logs": [{ "id": id, "name": "a.gpx" }] });
    assert_eq!(upload(&h, "x.wav", form(Value::Null, "0123456789ab-cdef01"), WAV).status, 400, "no place");
    // BUG-20261228-33: a log that isn't there was left out without a word.
    for id in ["0123456789ab-cdef01", "x", ""] {
        let r = upload(&h, "x.wav", form(json!("Livermore"), id), WAV);
        assert!(r.status == 400 && r.json()["error"].as_str().unwrap().contains("a.gpx"), "{id}");
    }
    let id = upload(&h, "x.wav", json!({}), WAV).json()["id"].as_str().unwrap().to_string();
    let json = [("Content-Type", "application/json")];
    for path in [format!("/api/jobs/{id}/rerun"), "/api/estimate".into()] {
        assert_eq!(request(&h, "POST", &path, &json, form(json!("Livermore"), "0123456789ab-cdef01").to_string().as_bytes()).status, 400, "{path}");
    }
    // BUG-20261228-37: what a recording alone used goes with it, and what a crash left goes at the next start.
    let log = "0123456789ab-cdef01";
    std::fs::create_dir_all(tmp.path().join("logs").join(log)).unwrap();
    std::fs::write(tmp.path().join("logs").join(log).join("a.gpx"), "x").unwrap();
    // BUG-20261228-32: not more than any upload.
    assert_eq!(send(&[("X-Filename", "a.gpx")], &vec![b'x'; (1 << 20) + 1]).status, 413);
    assert_eq!(send(&[("X-Filename", "a.gpx")], b"x").status, 422);
    assert!(!tmp.path().join("logs").join(log).exists(), "long out of date");
    h.stop();
    std::fs::create_dir_all(tmp.path().join("looks/0123456789ab-cdef01")).unwrap();
    std::fs::create_dir_all(tmp.path().join("logs").join(log)).unwrap();
    let h = serve(tmp.path());
    assert!(!tmp.path().join("looks").exists());
    let t0 = Instant::now();
    while tmp.path().join("logs").join(log).exists() {
        assert!(t0.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(20));
    }
    h.stop();
}

/// BUG-20261228-34: a place cut off at 200 letters could be another one.
#[test]
fn details_that_are_too_long_or_cannot_be_searched_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let long = "x".repeat(201);
    for form in [json!({ "near": long }), json!({ "claim": long }), json!({ "start": "2".repeat(65) }), json!({ "near": "Livermore", "radius_km": 100 })] {
        assert_eq!(upload(&h, "a.wav", form.clone(), WAV).status, 400, "{form}");
    }
    let r = upload(&h, "a.wav", json!({ "near": "x".repeat(200), "radius_km": 50 }), WAV);
    assert_eq!(r.status, 202);
    let again = format!("/api/jobs/{}/rerun", r.json()["id"].as_str().unwrap());
    assert_eq!(request(&h, "POST", &again, &[("Content-Type", "Application/JSON; charset=utf-8")], b"{}").status, 202);
    assert_eq!(request(&h, "POST", &again, &[("Content-Type", "application/jsonp")], b"{}").status, 415);
    let big = json!({ "passes": "x".repeat(300 << 10) }).to_string();
    assert_eq!(request(&h, "POST", &again, &json_type(), big.as_bytes()).status, 413);
    h.stop();
}

fn json_type() -> [(&'static str, &'static str); 1] {
    [("Content-Type", "application/json")]
}

/// BUG-20261228-36: each scanned before the other was saved.
#[test]
fn searches_started_together_get_numbers_of_their_own() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let id = upload(&h, "a.wav", json!({}), WAV).json()["id"].as_str().unwrap().to_string();
    let path = format!("/api/jobs/{id}/rerun");
    let mut got: Vec<u64> = std::thread::scope(|s| {
        let all: Vec<_> = (0..8).map(|_| s.spawn(|| request(&h, "POST", &path, &json_type(), b"{}").json()["attempt"].as_u64().unwrap())).collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    });
    got.sort_unstable();
    assert_eq!(got, (2..=9).collect::<Vec<_>>());
    h.stop();
}

#[test]
fn recordings_of_one_spot_can_be_searched_together() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let send = |name: &str, form: Value| upload(&h, name, form, WAV).json()["id"].as_str().unwrap().to_string();
    let (a, b, timeless) = (send("a.wav", json!({ "start": START, "near": "Livermore" })), send("b.wav", json!({ "start": START })), send("c.wav", json!({})));
    let join = |form: Value| request(&h, "POST", &format!("/api/jobs/{a}/rerun"), &[("Content-Type", "application/json")], form.to_string().as_bytes());
    let form = |ids: &[&str]| json!({ "start": START, "near": "Livermore", "also": ids.iter().map(|i| json!({ "id": i })).collect::<Vec<_>>() });
    let r = join(form(&[&b]));
    assert_eq!((r.status, r.json()["form"]["also"][0]["name"].clone()), (202, json!("b.wav")));
    let again = r.json()["id"].as_str().unwrap().to_string();
    for ids in [vec![a.as_str()], vec![again.as_str()], vec![b.as_str(), b.as_str()], vec![timeless.as_str()], vec!["0123456789ab-cdef01"], vec![b.as_str(); 8]] {
        assert_eq!(join(form(&ids)).status, 400, "{ids:?}");
    }
    assert_eq!(join(json!({ "start": START, "also": [{ "id": b }] })).status, 400, "no place");
    let mut other = form(&[&b]);
    other["engine"] = json!("geodoppler");
    assert_eq!(join(other).status, 400);
    assert_eq!(upload(&h, "d.wav", form(&[&b]), WAV).status, 400);
    h.stop();
}

#[test]
fn bad_uploads_are_rejected_and_leave_nothing_behind() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let form = json!({ "start": START });
    assert_eq!(upload(&h, "x.wav", form.clone(), b"<html><script>alert(1)</script>").status, 415);
    assert_eq!(upload(&h, "x.wav", form.clone(), b"").status, 400);
    let mut big = WAV.to_vec();
    big.resize(1024 * 1024 + 1, 0);
    assert_eq!(upload(&h, "x.wav", form.clone(), &big).status, 413);
    assert_eq!(upload(&h, "x.wav", json!({ "start": START, "tolerance_s": -5 }), WAV).status, 400);
    assert_eq!(upload(&h, "x.wav", json!({ "start": START, "flights": "elsewhere" }), WAV).status, 400);
    assert_eq!(upload(&h, "x.wav", json!({ "start": START, "engine": "other" }), WAV).status, 400);
    assert_eq!(upload(&h, "x.wav", json!({ "start": START, "device": "gpu" }), WAV).status, 400);
    assert_eq!(request(&h, "POST", "/api/jobs", &[("X-Locate", "not json")], WAV).status, 400);
    assert_eq!(job_dirs(tmp.path()), 0);
    h.stop();
}

#[test]
fn path_traversal_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let jobs = tmp.path().join("jobs");
    let h = serve(&jobs);
    let r = upload(&h, "..%2F..%2F..%2Fevil.wav", json!({ "start": START }), WAV);
    assert_eq!(r.status, 202);
    let j = r.json();
    assert_eq!(j["file_name"], "evil.wav");
    assert_eq!(j["audio"], "audio.wav");
    assert!(!tmp.path().join("evil.wav").exists());
    let id = j["id"].as_str().unwrap();
    wait_done(&h, id);

    for path in [
        "/api/jobs/..%2F..%2Fetc",
        "/api/jobs/../jobs",
        &format!("/api/jobs/{id}/files/..%2Fjob.json"),
        &format!("/api/jobs/{id}/files/..%2F..%2F..%2Fetc%2Fpasswd"),
        &format!("/api/jobs/{id}/files/audio"),
        "/api/jobs/..%2F..%2Fetc/files/html",
        "/../../etc/passwd",
    ] {
        assert_eq!(request(&h, "GET", path, &[], b"").status, 404, "{path}");
    }
    let r = request(&h, "POST", "/api/jobs/..%2F..%2Fx/rerun", &[("Content-Type", "application/json")], b"{}");
    assert_eq!(r.status, 404);
    h.stop();
}

#[test]
fn foreign_host_header_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    assert_eq!(request(&h, "GET", "/api/jobs", &[("Host", "evil.example:80")], b"").status, 421);
    let port = h.addr.port();
    assert_eq!(request(&h, "GET", "/api/jobs", &[("Host", &format!("localhost:{port}"))], b"").status, 200);
    h.stop();
}

#[test]
fn jobs_survive_a_restart_and_interrupted_runs_fail_cleanly() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let id = upload(&h, "a.wav", json!({ "start": START }), WAV).json()["id"].as_str().unwrap().to_string();
    wait_done(&h, &id);
    let id2 = upload(&h, "b.wav", json!({ "start": START }), WAV).json()["id"].as_str().unwrap().to_string();
    wait_done(&h, &id2);
    h.stop();

    let path = tmp.path().join(&id2).join("job.json");
    let mut j: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    j["state"] = json!("running");
    j["outcome"] = Value::Null;
    std::fs::write(&path, j.to_string()).unwrap();

    let h = serve(tmp.path());
    assert_eq!(request(&h, "GET", &format!("/api/jobs/{id}"), &[], b"").json()["outcome"]["status"], "found");
    let j2 = request(&h, "GET", &format!("/api/jobs/{id2}"), &[], b"").json();
    assert_eq!(j2["state"], "done");
    assert_eq!(j2["outcome"]["status"], "error");
    assert_eq!(request(&h, "GET", "/api/jobs", &[], b"").json()["jobs"].as_array().unwrap().len(), 2);
    h.stop();
}

#[test]
fn recordings_can_be_played_back_and_deleted() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let id = upload(&h, "a.wav", json!({ "start": START }), WAV).json()["id"].as_str().unwrap().to_string();
    let job = wait_done(&h, &id);
    let audio = request(&h, "GET", job["audio_url"].as_str().unwrap(), &[], b"");
    assert_eq!((audio.status, audio.body.as_slice()), (200, WAV));
    let path = format!("/api/jobs/{id}");
    assert_eq!(request(&h, "DELETE", &path, &[], b"").json()["deleted"], id.as_str());
    assert_eq!(job_dirs(tmp.path()), 0);
    for (method, p) in [("DELETE", path.clone()), ("GET", format!("{path}/audio")), ("DELETE", "/api/jobs/..%2F..%2Fx".into())] {
        assert_eq!(request(&h, method, &p, &[], b"").status, 404, "{method} {p}");
    }
    h.stop();
}

#[test]
fn deleting_a_recording_being_analysed_stops_the_search() {
    let tmp = tempfile::tempdir().unwrap();
    let args = ServeArgs { host: "127.0.0.1".into(), port: 0, open: false, jobs: Some(tmp.path().into()), max_upload_mb: 1 };
    let h = dp_serve::start(&args, Box::new(FakeBackend { step_delay: Duration::from_millis(300) })).unwrap();
    let new = |n: &str| upload(&h, n, json!({ "start": START }), WAV).json()["id"].as_str().unwrap().to_string();
    let (running, waiting) = (new("a.wav"), new("b.wav"));
    let state = || request(&h, "GET", &format!("/api/jobs/{running}"), &[], b"").json()["state"].as_str().unwrap().to_string();
    let limit = Instant::now() + Duration::from_secs(10);
    while state() != "running" {
        assert!(Instant::now() < limit, "the first recording is still {}", state());
        std::thread::sleep(Duration::from_millis(10));
    }
    // The waiting one first: it starts as soon as the other has stopped.
    assert_eq!(request(&h, "DELETE", &format!("/api/jobs/{waiting}"), &[], b"").status, 200);
    let r = request(&h, "DELETE", &format!("/api/jobs/{running}"), &[], b"");
    assert_eq!((r.status, r.json()["stopping"].as_str()), (202, Some(running.as_str())));
    let outcome = &wait_done(&h, &running)["outcome"];
    assert!(outcome["status"] == "error" && outcome["message"].as_str().unwrap().contains("You stopped this search"), "{outcome}");
    assert_eq!(request(&h, "GET", "/api/jobs", &[], b"").json()["jobs"].as_array().unwrap().len(), 1);
    h.stop();
}

/// Every local file the page and its modules refer to is embedded.
#[test]
fn the_site_serves_all_its_files() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/web");
    for dir in ["", "samples/", "vendor/"] {
        for f in std::fs::read_dir(root.join(dir)).unwrap().flatten().filter(|f| f.path().is_file()) {
            let name = f.file_name().into_string().unwrap();
            if name.ends_with(".txt") {
                continue;
            }
            let r = request(&h, "GET", &format!("/{dir}{name}"), &[], b"");
            assert_eq!(r.status, 200, "{dir}{name} is missing from assets.rs");
            assert!(r.headers.contains("Content-Security-Policy"));
        }
    }
    h.stop();
}

#[test]
fn reruns_count_attempts_and_carry_edits() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let first = upload(&h, "walk.wav", json!({ "start": START }), WAV).json();
    assert_eq!((&first["attempt"], &first["source"]), (&json!(1), &first["id"]));
    let id = first["id"].as_str().unwrap();
    wait_done(&h, id);
    let json_type = [("Content-Type", "application/json")];
    let form = json!({ "start": START, "settings": { "min_snr": 5.0 }, "passes": [{ "found": 0 }] });
    for n in [2, 3] {
        // Both start from the first job, so the count must come from the recording and not the parent.
        let j = request(&h, "POST", &format!("/api/jobs/{id}/rerun"), &json_type, form.to_string().as_bytes()).json();
        assert_eq!((&j["attempt"], &j["source"]), (&json!(n), &json!(id)));
        assert_eq!(j["form"]["settings"]["min_snr"], 5.0);
        assert_eq!(j["form"]["passes"][0]["found"], 0);
    }
    h.stop();
}

#[test]
fn trace_and_fit_answer_or_explain() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let id = upload(&h, "walk.wav", json!({}), WAV).json()["id"].as_str().unwrap().to_string();
    let json_type = [("Content-Type", "application/json")];
    for what in ["trace", "fit"] {
        let path = format!("/api/jobs/{id}/{what}");
        assert_eq!(request(&h, "POST", &path, &[], b"{}").status, 415);
        assert_eq!(request(&h, "POST", &path, &json_type, b"{").status, 400);
        let r = request(&h, "POST", &path, &json_type, b"{}");
        assert_eq!(r.status, 422, "the fake engine has nothing to show");
        assert!(r.json()["error"].as_str().unwrap().contains("can't"));
        assert_eq!(request(&h, "POST", &format!("/api/jobs/000000000000-000000/{what}"), &json_type, b"{}").status, 404);
    }
    h.stop();
}

#[test]
fn older_recordings_come_in_pages() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let id = upload(&h, "walk.wav", json!({ "start": START }), WAV).json()["id"].as_str().unwrap().to_string();
    wait_done(&h, &id);
    let job: serde_json::Value = serde_json::from_slice(&std::fs::read(tmp.path().join(&id).join("job.json")).unwrap()).unwrap();
    for i in 0..250 {
        let old = format!("00000000{i:04x}-00000a");
        let mut j = job.clone();
        (j["id"], j["file_name"]) = (json!(old), json!(format!("old {i}.wav")));
        std::fs::create_dir(tmp.path().join(&old)).unwrap();
        std::fs::write(tmp.path().join(&old).join("job.json"), j.to_string()).unwrap();
    }
    let first = request(&h, "GET", "/api/jobs", &[], b"");
    assert!(first.body.len() < 200 * 1024, "{} bytes for 200 recordings", first.body.len());
    let first = first.json();
    let page = first["jobs"].as_array().unwrap();
    assert_eq!((page.len(), &first["total"], &page[0]["id"]), (200, &json!(251), &json!(id)));
    let last = page[199]["id"].as_str().unwrap();
    let rest = request(&h, "GET", &format!("/api/jobs?before={last}"), &[], b"").json();
    let more = rest["jobs"].as_array().unwrap();
    assert_eq!((more.len(), &rest["total"], &more[50]["file_name"]), (51, &json!(251), &json!("old 0.wav")));
    assert!(more.iter().all(|j| !page.contains(j)));
    let same = |query: String| request(&h, "GET", &format!("/api/jobs{query}"), &[], b"").json();
    assert_eq!(same("?before=".into()), first, "an empty one is as good as none");
    assert_eq!(same(format!("?before={}", last.replace('-', "%2D"))), rest);
    h.stop();
}

/// A browser opens several connections at once and keeps them. Each must be answered while the others stay open:
/// one that waited for them left the page at "Loading the map".
#[test]
fn connections_opened_together_are_all_answered() {
    let dir = tempfile::tempdir().unwrap();
    for round in 0..40 {
        let h = serve(dir.path());
        let mut open: Vec<TcpStream> = (0..24).map(|_| TcpStream::connect(h.addr).unwrap()).collect();
        for s in &mut open {
            s.write_all(format!("GET /api/info HTTP/1.1\r\nHost: {}\r\n\r\n", h.addr).as_bytes()).unwrap();
        }
        for (i, s) in open.iter_mut().enumerate() {
            s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            let mut head = [0; 12];
            s.read_exact(&mut head).unwrap_or_else(|e| panic!("round {round}, connection {i} got no answer: {e}"));
            assert_eq!(&head, b"HTTP/1.1 200");
        }
        drop(open);
        h.stop();
    }
}

#[test]
fn a_look_at_a_recording_keeps_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let look = |headers: &[(&str, &str)], body: &[u8]| request(&h, "POST", "/api/look", headers, body);
    let r = look(&[("X-Filename", "walk.wav")], WAV);
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    assert_eq!((r.json()["saved"]["is_start"].clone(), r.json()["heard"]["verdict"].clone()), (json!(false), json!("usable")));
    assert_eq!(look(&[], WAV).status, 400, "a page elsewhere could send that");
    assert_eq!(look(&[("X-Filename", "x.html")], b"<html><body></body></html>").status, 415);
    assert_eq!(look(&[("X-Filename", "x.wav")], &[WAV, &vec![0; 2 << 20]].concat()).status, 413);
    assert_eq!(std::fs::read_dir(tmp.path().join("looks")).unwrap().count(), 0);
    assert_eq!(request(&h, "GET", "/api/jobs", &[], b"").json()["total"], 0);
    h.stop();
}

#[test]
fn recordings_of_one_plane_arrive_apart_and_are_not_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let other = [WAV, &[7; 100]].concat();
    let form = |clocks: &str, sizes: &[usize]| {
        let all: Vec<_> = sizes.iter().map(|n| json!({ "name": "../a.wav", "lat": 40.0, "lon": -83.0, "at_s": 1.0, "bytes": n })).collect();
        json!({ "clocks": clocks, "recordings": all }).to_string().replace('"', "%22")
    };
    let ask = |form: &str, body: &[u8]| request(&h, "POST", "/api/plane", &[("X-Plane", form)], body);
    let both = [WAV, &other].concat();
    let r = ask(&form("clap", &[WAV.len(), other.len()]), &both);
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(r.json()["sizes"], json!([WAV.len(), other.len()]));
    assert_eq!(ask(&form("times", &[WAV.len(), other.len()]), &both).status, 422);
    assert_eq!(ask(&form("clap", &[WAV.len()]), WAV).status, 400);
    assert_eq!(ask(&form("clap", &[WAV.len(), other.len() + 1]), &both).status, 400);
    assert_eq!(ask(&form("clap", &[WAV.len() + 50, other.len() - 50]), &both).status, 415, "cut in the wrong place, the second is no sound");
    assert_eq!(ask(&form("clap", &[WAV.len(), 2 << 20]), &both).status, 413);
    assert_eq!(ask(&form("clap", &[700 << 10, 700 << 10]), &both).status, 413, "too much together");
    assert_eq!(request(&h, "POST", "/api/plane", &[], &both).status, 400, "a page elsewhere could send that");
    assert_eq!(std::fs::read_dir(tmp.path().join("looks")).unwrap().count(), 0);
    h.stop();
}

#[test]
fn a_phone_gets_in_over_https_with_the_code_only_while_it_is_on() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let turn = |on: bool| request(&h, "POST", "/api/phone", &[("Content-Type", "application/json")], json!({ "on": on, "ip": "127.0.0.1" }).to_string().as_bytes());
    assert_eq!(request(&h, "GET", "/api/info", &[], b"").json()["phone"]["on"], false);
    assert_eq!(request(&h, "POST", "/api/phone", &[("Content-Type", "text/plain")], b"{\"on\":true}").status, 415, "another site can't turn it on");
    // BUG-20261228-30: what isn't understood changes nothing.
    let odd = |body: &[u8]| request(&h, "POST", "/api/phone", &json_type(), body).status;
    let step = || request(&h, "GET", "/api/phone", &[], b"").json()["step"].clone();
    assert!(step().is_null());
    let r = turn(true).json();
    assert_eq!((r["ip"].clone(), step()), (json!("127.0.0.1"), json!("waiting")));
    let url = r["url"].as_str().unwrap().to_string();
    let (base, key) = url.split_once("/open/").unwrap();
    assert!(base.starts_with("https://127.0.0.1:") && key.len() == 32, "{url}");
    let rows: Vec<&str> = r["code"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
    assert!(rows.len() >= 21 && rows.iter().all(|x| x.len() == rows.len()) && rows[0].starts_with("11111110"));
    for body in [&b"{}"[..], b"{", b"{\"on\":\"yes\"}", b"{\"on\":true,\"ip\":123}"] {
        assert_eq!(odd(body), 400);
    }
    assert_eq!(turn(true).json()["url"], url.as_str(), "a phone keeps its access");

    // A phone that stops at the certificate's warning never sends a request.
    drop(TcpStream::connect(base.trim_start_matches("https://")).unwrap());
    let t0 = Instant::now();
    while step() != "reached" {
        assert!(t0.elapsed() < Duration::from_secs(5), "{}", step());
        std::thread::sleep(Duration::from_millis(20));
    }

    let tls = ureq::tls::TlsConfig::builder().disable_verification(true).build();
    let agent: ureq::Agent = ureq::Agent::config_builder().tls_config(tls).http_status_as_error(false).max_redirects(0).timeout_global(Some(Duration::from_secs(10))).build().into();
    let get = |path: &str, cookie: &str| {
        let mut r = agent.get(format!("{base}{path}")).header("Cookie", cookie).call().unwrap();
        let cookie = r.headers().get("set-cookie").map(|v| v.to_str().unwrap().to_string());
        (r.status().as_u16(), cookie, r.body_mut().read_to_string().unwrap())
    };
    for (path, cookie) in [("/", "x=1"), ("/api/jobs", "x=1"), ("/api/jobs", "dopplerprint=0123"), ("/open/0123", "x=1")] {
        assert_eq!(get(path, cookie).0, 403, "{path} {cookie}");
    }
    assert_eq!(step(), "reached", "no secret, so not in");
    let (status, cookie, _) = get(&format!("/open/{key}"), "x=1");
    let cookie = cookie.unwrap();
    assert!(status == 303 && cookie.contains("; Secure; HttpOnly; SameSite=Lax"), "{status} {cookie}");
    assert_eq!(step(), "open");
    let cookie = cookie.split(';').next().unwrap();
    assert_eq!(get("/api/phone", cookie).0, 404);
    assert!(get("/", cookie).2.contains("<html"));
    let info: Value = serde_json::from_str(&get("/api/info", cookie).2).unwrap();
    assert!(info["phone"].is_null(), "only the computer itself can turn it on or off");
    assert_eq!(agent.post(format!("{base}/api/phone")).header("Cookie", cookie).content_type("application/json").send("{\"on\":false}").unwrap().status(), 403);
    // A recording sent from the phone is on the computer.
    let sound = WAV.repeat(2000);
    let mut sent = agent.post(format!("{base}/api/jobs")).header("Cookie", cookie).header("X-Filename", "phone.wav").header("X-Locate", "%7B%7D").send(&sound[..]).unwrap();
    assert_eq!(sent.status(), 202, "{:?}", sent.body_mut().read_to_string());
    assert_eq!(request(&h, "GET", "/api/jobs", &[], b"").json()["jobs"][0]["file_name"], "phone.wav");

    let gone = request(&h, "POST", "/api/phone", &[("Content-Type", "application/json")], b"{\"on\":true,\"ip\":\"203.0.113.9\"}");
    assert!(gone.status == 409 && step() == "open", "an address this computer doesn't have changes nothing");
    assert_eq!(get("/api/jobs", cookie).0, 200);
    let print = turn(true).json()["fingerprint"].as_str().unwrap().to_string();
    assert!(print.len() == 95 && print.split(':').all(|b| b.len() == 2), "SHA-256 as phones show it: {print}");
    // An upload that is still coming in when it is turned off doesn't start a search.
    struct Slow(usize, std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>);
    impl Read for Slow {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            self.0 += 1;
            if self.0 == 20 {
                self.1.send(()).unwrap();
                self.2.recv().unwrap();
            }
            let n = if self.0 > 40 { 0 } else { b.len().min(4096) };
            b[..n].fill(0);
            if self.0 == 1 {
                b[..WAV.len()].copy_from_slice(WAV);
            }
            Ok(n)
        }
    }
    // The same goes for a flight log and for a question (BUG-20261226-79).
    let id = request(&h, "GET", "/api/jobs", &[], b"").json()["jobs"][0]["id"].as_str().unwrap().to_string();
    let logs = || std::fs::read_dir(tmp.path().join("logs")).map_or(0, |d| d.count());
    let before = logs();
    let late: Vec<_> = [("/api/jobs".to_string(), "late.wav"), ("/api/logs".into(), "late.csv"), (format!("/api/jobs/{id}/trace"), "")]
        .into_iter()
        .map(|(path, name)| {
            let (seen, go) = (std::sync::mpsc::channel::<()>(), std::sync::mpsc::channel::<()>());
            let (mut slow, a, to, c) = (Slow(0, seen.0, go.1), agent.clone(), format!("{base}{path}"), cookie.to_string());
            let sent = std::thread::spawn(move || a.post(to).header("Cookie", c).header("X-Filename", name).header("X-Locate", "%7B%7D").content_type("application/json").send(ureq::SendBody::from_reader(&mut slow)).map(|r| r.status().as_u16()));
            seen.1.recv().unwrap();
            (go.0, sent)
        })
        .collect();
    std::thread::sleep(Duration::from_millis(200));
    assert!(turn(false).json()["url"].is_null());
    for (go, sent) in late {
        go.send(()).unwrap();
        assert_eq!(sent.join().unwrap().unwrap(), 403);
    }
    assert_eq!(logs(), before, "the late flight log is not kept");
    assert!(!request(&h, "GET", "/api/jobs", &[], b"").json()["jobs"].to_string().contains("late.wav"));
    std::thread::sleep(Duration::from_millis(200));
    let shut = agent.get(format!("{base}/api/info")).header("Cookie", cookie).config().timeout_global(Some(Duration::from_secs(1))).build().call();
    assert!(shut.is_err(), "{shut:?}");
    let again = turn(true).json()["url"].as_str().unwrap().to_string();
    assert!(!again.ends_with(key), "a new secret each time");
    h.stop();
}

#[test]
fn an_upload_that_was_cut_off_is_not_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let mut s = TcpStream::connect(h.addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    write!(s, "POST /api/jobs HTTP/1.1\r\nHost: {}\r\nX-Locate: %7B%7D\r\nContent-Length: 5000\r\n\r\n", h.addr).unwrap();
    s.write_all(WAV).unwrap();
    s.shutdown(std::net::Shutdown::Write).unwrap();
    let mut said = String::new();
    let _ = s.read_to_string(&mut said);
    assert!(said.starts_with("HTTP/1.1 400") && said.contains("cut off"), "{said}");
    assert_eq!(request(&h, "GET", "/api/jobs", &[], b"").json()["total"], 0);
    assert_eq!(job_dirs(tmp.path()), 0);
    h.stop();
}

#[test]
fn what_a_crash_leaves_is_cleared_up_or_saved() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let id = upload(&h, "a.wav", json!({ "start": START }), WAV).json()["id"].as_str().unwrap().to_string();
    wait_done(&h, &id);
    h.stop();
    // The power went while job.json was written, and while another recording was on its way.
    std::fs::write(tmp.path().join(&id).join("job.json"), [0; 300]).unwrap();
    let half = tmp.path().join("00000000abcd-00000a");
    std::fs::create_dir(&half).unwrap();
    std::fs::write(half.join("audio.wav"), WAV).unwrap();

    let h = serve(tmp.path());
    assert!(!half.exists());
    let list = request(&h, "GET", "/api/jobs", &[], b"").json();
    assert_eq!((&list["total"], &list["jobs"][0]["id"]), (&json!(1), &json!(id)));
    let j = request(&h, "GET", &format!("/api/jobs/{id}"), &[], b"").json();
    assert!(j["outcome"]["message"].as_str().unwrap().contains("damaged"), "{j}");
    assert_eq!(request(&h, "GET", j["audio_url"].as_str().unwrap(), &[], b"").body, WAV);
    let again = request(&h, "POST", &format!("/api/jobs/{id}/rerun"), &[("Content-Type", "application/json")], json!({ "start": START }).to_string().as_bytes());
    assert_eq!(wait_done(&h, again.json()["id"].as_str().unwrap())["outcome"]["status"], "found");
    h.stop();
}

/// The last start saved the sound of a damaged recording, but had no room to write its new details.
#[test]
fn a_saved_recording_outlives_the_next_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let [kept, empty] = ["00000000abcd-00000a", "00000000abce-00000b"].map(|id| {
        std::fs::create_dir(tmp.path().join(id)).unwrap();
        id
    });
    std::fs::write(tmp.path().join(kept).join("job.json.damaged"), [0; 300]).unwrap();
    std::fs::write(tmp.path().join(kept).join("audio.wav"), WAV).unwrap();
    // Nothing is left of this one.
    std::fs::write(tmp.path().join(empty).join("job.json"), [0; 300]).unwrap();
    for _ in 0..2 {
        let h = serve(tmp.path());
        let list = request(&h, "GET", "/api/jobs", &[], b"").json();
        assert_eq!((&list["total"], &list["jobs"][0]["id"]), (&json!(1), &json!(kept)));
        assert!(!tmp.path().join(empty).exists());
        h.stop();
    }
}

/// A full disk can't be made in a test, but a folder in the place of the file can't be written over either.
#[test]
fn a_search_ends_for_the_page_even_when_nothing_can_be_saved() {
    let tmp = tempfile::tempdir().unwrap();
    let args = ServeArgs { host: "127.0.0.1".into(), port: 0, open: false, jobs: Some(tmp.path().into()), max_upload_mb: 1 };
    let h = dp_serve::start(&args, Box::new(FakeBackend { step_delay: Duration::from_millis(100) })).unwrap();
    let id = upload(&h, "a.wav", json!({ "start": START }), WAV).json()["id"].as_str().unwrap().to_string();
    // The file with that name comes and goes while the search reports its progress.
    while std::fs::create_dir(tmp.path().join(&id).join("job.json.tmp")).is_err() {}
    assert_eq!(wait_done(&h, &id)["outcome"]["status"], "found");
    let saved: Value = serde_json::from_slice(&std::fs::read(tmp.path().join(&id).join("job.json")).unwrap()).unwrap();
    assert_ne!(saved["state"], "done", "it could be saved after all, so this shows nothing");
    assert_eq!(request(&h, "DELETE", &format!("/api/jobs/{id}"), &[], b"").status, 200);
    assert_eq!(request(&h, "GET", &format!("/api/jobs/{id}"), &[], b"").status, 404);
    h.stop();
}

#[test]
fn a_second_server_on_the_same_recordings_says_where_the_first_is() {
    let tmp = tempfile::tempdir().unwrap();
    let h = serve(tmp.path());
    let args = ServeArgs { host: "127.0.0.1".into(), port: 0, open: false, jobs: Some(tmp.path().into()), max_upload_mb: 1 };
    let e = dp_serve::start(&args, Box::new(FakeBackend { step_delay: Duration::ZERO })).err().unwrap();
    assert_eq!(e.downcast_ref::<dp_serve::AlreadyRunning>().unwrap().at, Some(h.addr));
    assert!(e.to_string().contains(&format!("http://{}/", h.addr)), "{e}");
    h.stop();
    serve(tmp.path()).stop();
}
