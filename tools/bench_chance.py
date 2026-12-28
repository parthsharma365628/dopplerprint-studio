"""Measure wrong answers: synthetic sound of real logged flights, searched with the right and a wrong start time.

Each case takes one propeller aircraft or helicopter pass from an ingested ADS-B day, puts a microphone near its
track, renders the sound (`dopplerprint sim`) and runs `locate` against the whole real day. The wrong-time run
claims a start 100-200 min off, so any location it returns is false. The `slip` arm claims one 15-80 s off, as a
recorder with a wrong clock would. Traffic is real, sound is not: this tests
the chance check, not detection in real noise. `--clips` searches real phone recordings instead.

`--rises 0.06` keeps flights heard to climb in pitch again (turning back), `--turning` those that change heading;
`--jitter`, `--step` and `--wind` make the engine note wander, change once and the air move.

usage: python3 bench_chance.py BIN CACHE DATE OUT_DIR [--n 30] [--jobs 2] [--seed 1]   (needs numpy, pyarrow)
Prints a summary and writes OUT_DIR/results.jsonl. Finished runs are reused, and only by the same program, data and settings:
anything else needs an OUT_DIR of its own.
"""
import argparse
import csv
import datetime as dt
import hashlib
import json
import math
import random
import struct
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
import pyarrow.compute as pc
import pyarrow.parquet as pq

ROOT = Path(__file__).resolve().parent.parent
DUR = 120.0
# name -> (start tolerance s, search radius km)
SETUPS = {"rough": (120, 10), "tight": (10, 4)}


def geoid():
    b = (ROOT / "assets/geoid/egm2008_conus_2p5.bin").read_bytes()
    s, w, step, nr, nc, scale, off = struct.unpack_from("<dddIIff", b, 8)
    g = np.frombuffer(b, "<u2", nr * nc, 8 + struct.calcsize("<dddIIff")).reshape(nr, nc) * scale + off

    def at(lat, lon):
        r, c = (lat - s) / step, (lon - w) / step
        i, j = int(r), int(c)
        a, b_ = r - i, c - j
        return float((g[i, j] * (1 - b_) + g[i, j + 1] * b_) * (1 - a) + (g[i + 1, j] * (1 - b_) + g[i + 1, j + 1] * b_) * a)

    return at


def pick(day_dir, day0, n, seed, turning=0.0, rises=0.0):
    """n passes: low, moving, densely logged, 15-23 h UTC (daytime in the US)."""
    rng = random.Random(seed)
    segs = []
    for h in range(15, 23):
        t = pq.read_table(next((day_dir / f"segments/hour={h:02d}").glob("*.parquet")))
        m = pc.and_(pc.is_in(t["engine"], pc.cast(np.array([0, 1, 3]), t["engine"].type)), pc.less(t["alt_max_m"], 1200))
        m = pc.and_(m, pc.and_(pc.greater(t["alt_min_m"], 200), pc.less_equal(t["alt_source"], 1)))
        m = pc.and_(m, pc.and_(pc.greater(t["lat_min_e6"], 25_000_000), pc.less(t["lat_max_e6"], 49_000_000)))
        m = pc.and_(m, pc.and_(pc.greater(t["lon_min_e6"], -124_500_000), pc.less(t["lon_max_e6"], -67_000_000)))
        segs += t.filter(m).select(["icao", "track_no", "t0_ms"]).to_pylist()
    segs.sort(key=lambda s: (s["icao"], s["track_no"], s["t0_ms"]))
    rng.shuffle(segs)
    und, out, seen = geoid(), [], set()
    for s in segs:
        if len(out) == n:
            break
        if s["icao"] in seen or s["icao"] >> 24:
            continue
        f = day_dir / f"points/part-{s['icao'] >> 16:03}.parquet"
        p = pq.read_table(f, filters=[("icao", "=", s["icao"]), ("track_no", "=", s["track_no"])]).to_pydict()
        t = np.array(p["t_ms"]) / 1000.0
        mid = s["t0_ms"] / 1000.0 + 30.0
        k = (t > mid - DUR) & (t < mid + DUR)
        if k.sum() < 20 or t[0] > mid - 80 or t[-1] < mid + 80 or np.diff(t[k]).max() > 12:
            continue
        lat, lon, alt = (np.array(p[c])[k] / q for c, q in (("lat_e6", 1e6), ("lon_e6", 1e6), ("alt_dm", 10.0)))
        tk = t[k]
        i = int(np.argmin(abs(tk - mid)))
        ve, vn = p["ve_cms"][int(np.flatnonzero(k)[i])] / 100, p["vn_cms"][int(np.flatnonzero(k)[i])] / 100
        v = math.hypot(ve, vn)
        if not 35 < v < 110:
            continue
        if turning:
            hd = np.unwrap(np.arctan2(np.array(p["ve_cms"])[k], np.array(p["vn_cms"])[k]))
            w = (t[k] > mid - DUR / 2) & (t[k] < mid + DUR / 2)
            if w.sum() < 10 or math.degrees(np.ptp(hd[w])) < turning:
                continue
        off = rng.choice([-1, 1]) * rng.uniform(300, 1200)
        mlon = 111_320 * math.cos(math.radians(lat[i]))
        o = (float(lat[i]) + off * ve / v / 111_132, float(lon[i]) - off * vn / v / mlon)
        h = und(*o)
        start = mid - DUR / 2 + rng.uniform(-10, 10)
        if rises:
            q = np.stack([(lon - o[1]) * mlon, (lat - o[0]) * 111_132, alt - h])
            g = np.arange(start, start + DUR, 1.0)
            r = np.linalg.norm([np.interp(g, tk, x) for x in q], axis=0)
            f = -np.gradient(np.convolve(np.pad(r, 2, "edge"), np.ones(5) / 5, "valid")) / 343
            if (f - np.minimum.accumulate(f)).max() < rises:
                continue
        pts = [[round(float(a) - start, 3), round(float(y - o[1]) * mlon, 2), round(float(x - o[0]) * 111_132, 2), round(float(z) - h, 2)]
               for a, x, y, z in zip(tk, lat, lon, alt)]
        seen.add(s["icao"])
        ang, d = rng.uniform(0, 2 * math.pi), rng.uniform(0, 1)
        sign = 1 if start - day0 < 19 * 3600 else -1
        out.append(dict(id=f"c{len(out):03}", icao=s["icao"], lat=o[0], lon=o[1], h=h, start=start, pts=pts, ang=ang, d=d,
                        wrong_s=sign * rng.uniform(100, 200) * 60, f0=rng.uniform(75, 140), snr=rng.uniform(14, 24),
                        c=rng.uniform(337, 349), amp=0.5, seed=rng.randrange(1 << 30)))
    return out


def clips(path, date, seed):
    """Real phone clips of DATE from zenodo.org/records/24075029 (its CSV beside the unzipped raw_flight_data/)."""
    rng, out = random.Random(seed), []
    for r in csv.DictReader(open(path)):
        if not r["audio_start_utc"].startswith(date):
            continue
        wav = next(Path(path).parent.rglob(r["audio_file"]))
        start = dt.datetime.fromisoformat(r["audio_start_utc"].replace("Z", "+00:00"))
        sign = 1 if start.hour < 19 else -1  # stay inside the ingested day
        out.append(dict(id=r["case"], wav=wav, lat=float(r["observer_lat"]), lon=float(r["observer_lon"]), ang=rng.uniform(0, 2 * math.pi),
                        start=start.timestamp(), d=rng.uniform(0, 1),
                        wrong_s=sign * rng.uniform(100, 200) * 60, reg=r["case"].split("_")[0]))
    return out


def same_as_before(out, a):
    """Stops when OUT_DIR holds runs made with something else, which would be taken for new measurements."""
    sha = lambda p: hashlib.sha256(Path(p).read_bytes()).hexdigest()
    day = Path(a.cache) / f"adsb/store/date={a.date}"
    now = {k: v for k, v in vars(a).items() if k not in ("bin", "cache", "out", "clips", "n", "jobs", "setups", "arms")}
    now.update(program=sha(a.bin), script=sha(__file__), clips=a.clips and sha(a.clips), cache=str(Path(a.cache).resolve()),
               flights=hashlib.sha256(repr(sorted((str(p.relative_to(day)), p.stat().st_size, p.stat().st_mtime_ns) for p in day.rglob("*") if p.is_file())).encode()).hexdigest())
    f = out / "settings.json"
    # Runs, or the sound for them.
    made = any(out.glob("*-*-*.json")) or any(out.glob("*/audio.wav"))
    old = json.loads(f.read_text()) if made and f.exists() else None
    if old is None and made:
        sys.exit(f"{out} holds runs that don't say what they were made with. Use another OUT_DIR.")
    if old is not None and old != now:
        sys.exit(f"{out} holds runs made with another {', '.join(sorted(k for k in now.keys() | old.keys() if now.get(k) != old.get(k)))}. Use another OUT_DIR.")
    f.write_text(json.dumps(now, indent=1))


def scenario(c):
    return f"""seed = {c['seed']}
sample_rate = 4000
duration_s = {DUR}
start_unix = {c['start']}
[observer]
lat_deg = {c['lat']}
lon_deg = {c['lon']}
h_ell_m = {c['h']}
mic_height_m = 1.5
[atmosphere]
c = {c['c']}
wind_enu = {c['wind']}
[ground]
reflection = 0.6
[noise]
snr_db = {c['snr']}
red_db = 12.0
red_corner_hz = 60.0
[device]
highpass_hz = 40.0
[[aircraft]]
id = "truth"
engine = "Piston"
amplitude = {c['amp']}
[aircraft.source]
f0 = {c['f0']}
harmonics = [1.0, 0.6, 0.4]
jitter_frac = {c['jitter']}\n{c['step']}
[aircraft.waypoints]
points = {c['pts']}
"""


def slip(c):
    rng = random.Random(c["id"] + "slip")
    return rng.choice([-1, 1]) * rng.uniform(15, 80)


def km(a, b, c, d):
    return math.hypot((a - c) * 111.13, (b - d) * 111.32 * math.cos(math.radians(a)))


def main():
    global DUR
    ap = argparse.ArgumentParser()
    for x in ("bin", "cache", "date", "out"):
        ap.add_argument(x)
    ap.add_argument("--clips", help="final_results_40_cases.csv of the Livermore phone recordings, instead of synthetic sound")
    ap.add_argument("--setups", default="tight,rough")
    ap.add_argument("--arms", default="right,wrong", help="also slip")
    ap.add_argument("--dur", type=float, default=DUR, help="seconds of synthetic sound")
    ap.add_argument("--turning", type=float, default=0.0, help="keep only flights turning at least this many degrees while recorded")
    ap.add_argument("--jitter", type=float, default=0.001, help="RMS wander of the engine note, as a share of it")
    ap.add_argument("--step", type=float, default=0.0, help="one change of the engine note up or down by this share")
    ap.add_argument("--wind", type=float, default=0.0, help="strongest wind (m/s), which the search is not told")
    ap.add_argument("--rises", type=float, default=0.0, help="keep only flights whose heard pitch climbs again by at least this share")
    ap.add_argument("--engine", default="standard", help="locate --engine")
    ap.add_argument("--weather", action="store_true", help="use the weather files in CACHE instead of still air")
    ap.add_argument("--n", type=int, default=30)
    ap.add_argument("--jobs", type=int, default=2)
    ap.add_argument("--seed", type=int, default=1)
    a = ap.parse_args()
    DUR = a.dur
    setups, arms = a.setups.split(","), a.arms.split(",")
    out, day0 = Path(a.out), dt.datetime.fromisoformat(a.date + "T00:00:00+00:00").timestamp()
    out.mkdir(parents=True, exist_ok=True)
    same_as_before(out, a)
    cases = clips(a.clips, a.date, a.seed)[:a.n] if a.clips else pick(Path(a.cache) / f"adsb/store/date={a.date}", day0, a.n, a.seed, a.turning, a.rises)
    for c in cases:
        c["jitter"] = a.jitter
        q = random.Random(c["id"] + str(a.seed))
        w, b = a.wind * q.random(), q.uniform(0, 2 * math.pi)
        c["wind"] = [round(w * math.sin(b), 2), round(w * math.cos(b), 2), 0.0]
        step = a.step * q.choice([-1, 1])
        c["step"] = f"step_frac = {step}\nstep_time_s = {DUR * 0.4}\nstep_ramp_s = 2.0" if a.step else ""

    def sim(c):
        d = out / c["id"]
        c.setdefault("wav", d / "audio.wav")
        if not a.clips and not (d / "audio.wav").exists():
            d.mkdir(exist_ok=True)
            (d / "s.toml").write_text(scenario(c))
            subprocess.run([a.bin, "sim", d / "s.toml", "--out", d], check=True, capture_output=True)

    def run(job):
        c, setup, arm = job
        tol, rad = SETUPS[setup]
        f = out / f"{c['id']}-{setup}-{arm}.json"
        if not f.exists():
            # The centre is up to half the radius away; the clock is off by up to half the tolerance.
            la = c["lat"] + 0.5 * rad * c["d"] * math.cos(c["ang"]) / 111.13
            lo = c["lon"] + 0.5 * rad * c["d"] * math.sin(c["ang"]) / (111.32 * math.cos(math.radians(la)))
            t = c["start"] + 0.5 * tol * math.sin(c["ang"]) + {"wrong": c["wrong_s"], "slip": slip(c)}.get(arm, 0)
            iso = dt.datetime.fromtimestamp(round(t), dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
            r = subprocess.run([a.bin, "locate", c["wav"], "--start", iso, "--start-tolerance", f"{tol}s",
                                "--near", f"{la:.5f},{lo:.5f},{rad}", "--cache", a.cache, "--offline", *([] if a.weather else ["--no-weather"]), "--json", "--engine", a.engine,
                                "--quiet", "--out", out / "res" / f.stem], capture_output=True, text=True)
            if r.returncode not in (0, 3):
                raise SystemExit(f"{f.stem}: exit {r.returncode}: {r.stderr[-400:]}")
            f.write_text(r.stdout)
        j = json.loads(f.read_text())
        spot = j["location"] or j["rejected"]
        dec = j["decoy"]
        row = dict(case=c["id"], setup=setup, arm=arm, status=j["status"], codes=[x["code"] for x in j["reasons"]], runtime_s=j["runtime_s"],
                   err_km=spot and km(c["lat"], c["lon"], spot["lat"], spot["lon"]), p=dec and dec["p_chance"], n=dec and dec["compared"])
        k = j.get("clock_check") or {}
        row.update(corrected=k.get("corrected"), pinned=k.get("pinned"), moves_m=k.get("moves_m"),
                   start_err_s=j["clock"] and j["clock"]["start_unix"] - c["start"])
        # The rule before this check: found unless one of the first two decoys (- and + the first shift) did as well.
        first = max(900.0, 2 * tol + DUR + 600.0)
        row["flights"] = sorted({m.get("registration") or m.get("icao") or "?" for m in j["aircraft"]}) if spot else []
        row["old_n"] = sum(abs(abs(d) - first) < 1 for d in dec["shifts_s"]) if dec else None
        gate = j["status"] == "found" or bool({"chance_match", "unchecked"} & set(row["codes"]))
        old2 = [s for d, s in zip(dec["shifts_s"], dec["scores"]) if abs(abs(d) - first) < 1 and s is not None] if dec else []
        row["old_found"] = gate and all(s < spot["score"] for s in old2)
        return row

    with ThreadPoolExecutor(a.jobs) as ex:
        list(ex.map(sim, cases))
        rows = list(ex.map(run, [(c, s, m) for c in cases for s in setups for m in arms]))
    (out / "results.jsonl").write_text("".join(json.dumps(r) + "\n" for r in rows))
    print(f"old answers where a first decoy was skipped as too quiet, so the old rule is not certain: {sum(r['old_n'] is not None and r['old_n'] < 2 and r['old_found'] for r in rows)}")
    print("setup  time   n | old: answers  <=1km | new: answers  <=1km  don't-know codes")
    for s in setups:
        for m in arms:
            q = [r for r in rows if r["setup"] == s and r["arm"] == m]
            good = lambda k: sum(k(r) and m != "wrong" and r["err_km"] <= 1 for r in q)
            old, new = (lambda r: r["old_found"]), (lambda r: r["status"] == "found")
            codes = {}
            for r in q:
                for c in r["codes"]:
                    codes[c] = codes.get(c, 0) + 1
            print(f"{s:6} {m:6}{len(q):3} | {sum(map(old, q)):12} {good(old):6} | {sum(map(new, q)):12} {good(new):6}  {codes}")
    print(f"median locate time {np.median([r['runtime_s'] for r in rows]):.1f} s, max {max(r['runtime_s'] for r in rows):.1f} s")


if __name__ == "__main__":
    main()
