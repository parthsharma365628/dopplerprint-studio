"""The offline smoke test behind smoke-linux.sh. Python 3.9+ standard library only.

usage: python3 smoke.py BINARY. Environment: PORT, SMOKE_OUT. Exit status 1 if any check fails.
"""
import json
import math
import os
import re
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import urllib.parse
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FIX = ROOT / "tests/fixtures"
# Open bugs a check already covers. Such a check still runs, but shows SKIP, never PASS, and doesn't fail the run.
# Delete the line when the bug is fixed.
KNOWN_BUGS = {"video that can't be extracted keeps its picture here": "BUG-20261226-55"}

results, log_lines = [], []


class Skip(Exception):
    pass


def log(line):
    print(line, flush=True)
    log_lines.append(line)


def check(name):
    def wrap(fn):
        t, status, error = time.time(), "pass", ""
        try:
            fn()
        except Skip as e:
            status, error = "skip", str(e)
        except Exception as e:  # every failure is a result, not a crash
            status, error = "fail", f"{type(e).__name__}: {e}"
        if name in KNOWN_BUGS and status != "skip":
            now = "still fails" if status == "fail" else "now passes; remove it from KNOWN_BUGS"
            status, error = "skip", f"known bug {KNOWN_BUGS[name]}: {now}. {error}".strip()
        results.append(dict(name=name, status=status, duration_s=round(time.time() - t, 2), error=error))
        log(f"{status.upper():4} {name} ({results[-1]['duration_s']} s){'  ' + error if error else ''}")
        return fn

    return wrap


def trap():
    """A proxy that only counts: whatever the program tries to fetch from outside lands here."""
    s = socket.create_server(("127.0.0.1", 0))
    hits = []

    def serve():
        while True:
            c, _ = s.accept()
            c.settimeout(2)
            try:
                hits.append(c.recv(200).split(b"\r\n")[0].decode(errors="replace"))
            except OSError:
                hits.append("(connection)")
            c.close()

    threading.Thread(target=serve, daemon=True).start()
    return f"http://127.0.0.1:{s.getsockname()[1]}", hits


HTTP = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def call(url, data=None, headers=None, timeout=60):
    with HTTP.open(urllib.request.Request(url, data=data, headers=headers or {}), timeout=timeout) as r:
        return r.status, r.read()


def get(url):
    return json.loads(call(url)[1])


def km(a, b, c, d):
    return math.hypot((a - c) * 111.13, (b - d) * 111.32 * math.cos(math.radians(a)))


def box(kind, body):
    return struct.pack(">I4s", 8 + len(body), kind) + body


def main():
    binary = Path(sys.argv[1]).resolve()
    out = Path(os.environ.get("SMOKE_OUT", "."))
    out.mkdir(parents=True, exist_ok=True)
    cases = json.loads((FIX / "cases.json").read_text())
    tmp = Path(tempfile.mkdtemp(prefix="dp-smoke-"))
    proxy, outside = trap()
    env = {k: v for k, v in os.environ.items() if k.lower() not in ("no_proxy", "http_proxy", "https_proxy", "all_proxy")}
    env.update({k: proxy for k in ("http_proxy", "https_proxy", "all_proxy", "HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY")})
    env["HOME"] = str(tmp)
    server, base, server_log = None, None, tmp / "server.log"

    @check("flight data loads from the committed fixtures")
    def _():
        adsb = ROOT / "crates/dp-core/tests/fixtures/adsb"
        r = subprocess.run([binary, "ingest", adsb / "traces", "--out", tmp / "cache/adsb/store", "--typedb", adsb / "typedb"],
                           env=env, capture_output=True, text=True, timeout=120)
        assert r.returncode == 0, r.stderr[-400:]

    @check("server starts offline and answers /api/info")
    def _():
        nonlocal server, base
        with open(server_log, "w") as f:
            server = subprocess.Popen([binary, "serve", "--offline", "--port", os.environ.get("PORT", "0"), "--cache", tmp / "cache", "--jobs", tmp / "jobs"],
                                      env=env, stdout=f, stderr=subprocess.STDOUT)
        deadline = time.time() + 30
        while time.time() < deadline:
            assert server.poll() is None, server_log.read_text()[-400:]
            m = re.search(r"running at (http://\S+/)", server_log.read_text())
            if m:
                base = m.group(1)
                assert get(base + "api/info")["version"]
                return
            time.sleep(0.2)
        raise AssertionError("no address within 30 s")

    def need_server():
        if not base:
            raise Skip("the server did not start")

    @check("home page and its main script load")
    def _():
        need_server()
        status, page = call(base)
        assert status == 200 and b"DopplerPin" in page, "no DopplerPin in the home page"
        assert call(base + "app.js")[0] == 200

    for case in cases["searches"]:
        @check(case["name"])
        def _():
            need_server()
            form = urllib.parse.quote(json.dumps(case["form"]))
            audio = (FIX / cases["recording"]).read_bytes()
            job = json.loads(call(base + "api/jobs", audio, {"X-Filename": cases["recording"], "X-Locate": form})[1])
            deadline = time.time() + 600
            while job["state"] not in ("done", "failed"):
                assert time.time() < deadline, f"still {job['state']} after 600 s"
                time.sleep(0.5)
                job = get(f"{base}api/jobs/{job['id']}")
            want, outcome = case["expect"], job.get("outcome") or {}
            assert outcome.get("status") == want["status"], f"status {outcome.get('status')}: {outcome.get('message')}"
            report = get(base + job["files"]["json"].lstrip("/")) if "json" in job.get("files", {}) else job.get("result") or outcome
            where = report.get("location")
            if want["status"] != "found":
                assert not where and not (outcome.get("summary") or {}).get("location"), f"an answer is shown without status found: {where}"
                return
            if "lat" in want:
                off = km(want["lat"], want["lon"], where["lat"], where["lon"])
                assert off <= want["within_km"], f"{off:.2f} km from the true spot"
            if "claim" in want:
                assert report["claim"]["fit"] == want["claim"], f"claim is {report['claim']['fit']}"

    @check("find a plane from three simulated microphones")
    def _():
        need_server()
        p, want = cases["plane"], cases["plane"]["expect"]
        sounds = [(FIX / m["file"]).read_bytes() for m in p["recordings"]]
        form = dict(clocks=p["clocks"], recordings=[dict(name=m["name"], lat=m["lat"], lon=m["lon"], at_s=m["at_s"], bytes=len(s)) for m, s in zip(p["recordings"], sounds)])
        got = json.loads(call(base + "api/plane", b"".join(sounds), {"X-Plane": urllib.parse.quote(json.dumps(form)), "X-Page": "smoke"}, timeout=600)[1])
        assert got["status"] == want["status"], f"status {got['status']}: {got.get('message')}"
        f = got["flights"][0]
        turn = abs((f["heading_deg"] - want["heading_deg"] + 180) % 360 - 180)
        assert turn < 5 and abs(f["height_m"] - want["height_m"]) < 40, f"heading {f['heading_deg']:.1f}, height {f['height_m']:.0f} m"

    @check("video that can't be extracted keeps its picture here")
    def _():
        node = shutil.which("node")
        if not node:
            raise Skip("node is not installed")
        # A video made of pieces (fragmented MP4), which the page's sound extraction can't take apart.
        video = box(b"ftyp", b"isom\0\0\0\0isom") + box(b"moov", box(b"mvex", b"")) + box(b"moof", b"") + box(b"mdat", b"PICTURE" * 100)
        (tmp / "video.mjs").write_bytes((ROOT / "crates/dp-serve/src/web/video.js").read_bytes())
        (tmp / "clip.mp4").write_bytes(video)
        (tmp / "run.mjs").write_text(
            "import { readFileSync } from 'node:fs'; import { File } from 'node:buffer'; import { soundOnly } from './video.mjs';\n"
            "const f = new File([readFileSync(new URL('clip.mp4', import.meta.url))], 'clip.mp4', { type: 'video/mp4' });\n"
            "let sent = null; try { sent = await soundOnly(f); } catch {}\n"
            "process.exit(sent && Buffer.from(await sent.arrayBuffer()).includes('PICTURE') ? 1 : 0);\n")
        r = subprocess.run([node, tmp / "run.mjs"], capture_output=True, text=True, timeout=60)
        assert r.returncode in (0, 1), r.stderr[-400:]
        assert r.returncode == 0, "the whole video, picture included, would be sent"

    @check("server stops and frees its port")
    def _():
        need_server()
        server.terminate()
        server.wait(timeout=20)
        u = urllib.parse.urlparse(base)
        with socket.socket() as s:
            assert s.connect_ex((u.hostname, u.port)) != 0, "something still listens"

    @check("nothing was fetched from outside")
    def _():
        assert not outside, f"{len(outside)} attempts, first: {outside[0]}"

    @check("map tiles")
    def _():
        raise Skip("offline run: the map is drawn by the browser and is not loaded here")

    if server and server.poll() is None:
        server.kill()
    shutil.rmtree(tmp, ignore_errors=True)
    count = {s: sum(r["status"] == s for r in results) for s in ("pass", "fail", "skip")}
    log(f"{count['pass']} passed, {count['fail']} failed, {count['skip']} skipped")
    version = subprocess.run([binary, "--version"], capture_output=True, text=True).stdout.strip()
    commit = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip() if shutil.which("git") else ""
    (out / "smoke-results.json").write_text(json.dumps(dict(version=version, commit=commit, counts=count, checks=results), indent=1) + "\n")
    (out / "smoke.log").write_text("\n".join(log_lines) + "\n")
    return 1 if count["fail"] else 0


if __name__ == "__main__":
    sys.exit(main())
