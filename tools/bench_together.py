"""Measure `locate --also`: right, wrong and withheld answers of recordings from one spot, together and alone.

Groups of --k recordings are drawn at random from the 37 phone clips of zenodo.org/records/24075029 that were made at one
spot on several days (its CSV beside the unzipped raw_flight_data/), or, with --sim, rendered from flights that really went by one
random place on one day. Arms:

  right  every start time as recorded, off by up to half the tolerance
  one    the last recording claims a start 100-200 min off: is it left out, and is the answer still right?
  wrong  all of them do, so any answer is a mistake
  alone  the first recording by itself

usage: python3 bench_together.py BIN CACHE OUT_DIR (--clips CSV | --sim DATE) [--k 3] [--groups 10] [--setup rough] [--arms right,one,wrong,alone]
Needs the days in CACHE. Finished runs are reused.
"""
import argparse
import datetime as dt
import json
import math
import random
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import bench_chance as bc

DAYS = ("2026-05-12", "2026-05-13", "2026-05-14", "2026-05-16", "2026-05-17")
SPOT = (37.663202, -121.781868)


def iso(t):
    return dt.datetime.fromtimestamp(round(t), dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def clip_groups(csv, k, n, seed):
    clips = [c for d in DAYS for c in bc.clips(csv, d, 1) if bc.km(c["lat"], c["lon"], *SPOT) < 0.05]
    rng = random.Random(seed)
    return [rng.sample(clips, k) for _ in range(n)]


def sim_groups(a, k, n, seed):
    """Places where k flights went by at least 5 minutes apart, with the sound of each."""
    day0 = dt.datetime.fromisoformat(a.sim + "T00:00:00+00:00").timestamp()
    groups = bc.pick_spots(Path(a.cache) / f"adsb/store/date={a.sim}", day0, k, n, seed)
    for g in groups:
        for c in g:
            c.update(jitter=0.001, wind=[0.0, 0.0, 0.0], step="")
            d = Path(a.out) / c["id"]
            c["wav"] = d / "audio.wav"
            if not c["wav"].exists():
                d.mkdir(parents=True, exist_ok=True)
                (d / "s.toml").write_text(bc.scenario(c))
                subprocess.run([a.bin, "sim", d / "s.toml", "--out", d], check=True, capture_output=True)
    return groups


def main():
    ap = argparse.ArgumentParser()
    for x in ("bin", "cache", "out"):
        ap.add_argument(x)
    ap.add_argument("--clips")
    ap.add_argument("--sim")
    ap.add_argument("--k", type=int, default=3)
    ap.add_argument("--groups", type=int, default=10)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--setup", default="rough")
    ap.add_argument("--arms", default="right,one,wrong,alone")
    ap.add_argument("--jobs", type=int, default=2)
    a = ap.parse_args()
    out = Path(a.out)
    (out / "runs").mkdir(parents=True, exist_ok=True)
    tol, rad = bc.SETUPS[a.setup]
    groups = clip_groups(a.clips, a.k, a.groups, a.seed) if a.clips else sim_groups(a, a.k, a.groups, a.seed)

    def run(job):
        n, arm = job
        g = groups[n]
        rng = random.Random(f"{a.seed}-{n}-{a.setup}")
        ang, d = rng.uniform(0, 2 * math.pi), rng.uniform(0, 0.5) * rad
        la = g[0]["lat"] + d * math.cos(ang) / 111.13
        lo = g[0]["lon"] + d * math.sin(ang) / (111.32 * math.cos(math.radians(la)))
        starts = []
        for i, c in enumerate(g):
            off = 0.5 * tol * rng.uniform(-1, 1)
            wrong = arm == "wrong" or arm == "one" and i == len(g) - 1
            starts.append(iso(c["start"] + off + (c["wrong_s"] if wrong else 0)))
        f = out / "runs" / f"{'clips' if a.clips else 'sim'}-{a.setup}-k{a.k}-s{a.seed}-{n:02}-{arm}.json"
        if not f.exists():
            cmd = [a.bin, "locate", g[0]["wav"], "--start", starts[0], "--start-tolerance", f"{tol}s", "--near", f"{la:.5f},{lo:.5f},{rad}",
                   "--cache", a.cache, "--yes", "--no-weather", "--json", "--quiet", "--out", out / "res" / f.stem]
            if arm != "alone":
                for c, s in zip(g[1:], starts[1:]):
                    cmd += ["--also", f"{c['wav']}@{s}"]
            r = subprocess.run(cmd, capture_output=True, text=True)
            if r.returncode not in (0, 3):
                raise SystemExit(f"{f.stem}: exit {r.returncode}: {r.stderr[-400:]}")
            f.write_text(r.stdout)
        j = json.loads(f.read_text())
        spot = j["location"] or j["rejected"]
        ans = (j["posterior"] or {}).get("answer") if j["location"] else None
        spot = ans or spot
        post = j["posterior"]
        parts = j.get("recordings", [])
        return dict(n=n, arm=arm, status=j["status"], codes=[x["code"] for x in j["reasons"]], s=j["runtime_s"],
                    km=spot and bc.km(g[0]["lat"], g[0]["lon"], spot["lat"], spot["lon"]), conf=(j["confidence"] or {}).get("level"),
                    roles=[p["role"] for p in parts], gains=[round(p["gain"], 1) for p in parts], ids=[c["id"] for c in g],
                    side=post and post["side_resolved"], area=post and post["area_km2"], inside=inside(out / "res" / f.stem / "result.geojson", g[0]))

    def inside(path, c):
        """Whether the 90% region covers the true spot."""
        try:
            fs = json.loads(path.read_text())["features"]
        except FileNotFoundError:
            return None
        for f in fs:
            if f["properties"].get("in_cr90"):
                r = f["geometry"]["coordinates"][0]
                t = [(r[i - 1][0] - c["lon"]) * (r[i][1] - c["lat"]) - (r[i - 1][1] - c["lat"]) * (r[i][0] - c["lon"]) for i in range(1, len(r))]
                if all(x >= 0 for x in t) or all(x <= 0 for x in t):
                    return True
        return False

    arms = a.arms.split(",")
    with ThreadPoolExecutor(a.jobs) as ex:
        rows = list(ex.map(run, [(n, m) for n in range(len(groups)) for m in arms]))
    with open(out / "together.jsonl", "a") as f:
        f.writelines(json.dumps(dict(r, k=a.k, setup=a.setup, seed=a.seed, src="clips" if a.clips else "sim")) + "\n" for r in rows)
    for r in rows:
        print(r["n"], f"{r['arm']:6}{r['status']:13}", f"{r['km']:6.2f} km" if r["km"] is not None else "        -", r["conf"], r["roles"], r["gains"], "side", r["side"],
              "in90", r["inside"], r["codes"], f"{r['s']:.0f} s")
    for m in arms:
        q = [r for r in rows if r["arm"] == m]
        f = [r for r in q if r["status"] == "found"]
        near = lambda x: sum(r["km"] <= x for r in f) if m != "wrong" else 0
        inn = sum(bool(r["inside"]) for r in f)
        print(f"{m:6} n {len(q)}: answered {len(f)}, within 0.3 km {near(0.3)}, within 1 km {near(1)}, true spot in the 90% area {inn}, median {sorted(r['s'] for r in q)[len(q) // 2]:.0f} s")


if __name__ == "__main__":
    main()
