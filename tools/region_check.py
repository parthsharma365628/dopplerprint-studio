"""How often the 90% region holds the true spot, and what mass it needs, from finished tools/bench_chance.py runs.

For each recording that `locate` answered with the right start time, the score is the posterior mass (at the shipped
temperature and floor) of all ground at least as likely as the true spot. The split-conformal quantile of those scores is
the mass to put in crates/dp-core/src/search/calibration.toml. Turning flights have their own row and are listed apart.

usage: python3 region_check.py OUT_DIR... [--clips final_results_40_cases.csv]   (needs numpy, pyproj)
"""
import argparse
import csv
import json
import math
import re
import sqlite3
import tomllib
from pathlib import Path

import numpy as np
from pyproj import Transformer

CAL = tomllib.loads((Path(__file__).resolve().parent.parent / "crates/dp-core/src/search/calibration.toml").read_text())
ALBERS = Transformer.from_crs(4326, 5070, always_xy=True)
MASSES = (0.55, 0.65, 0.7, 0.725, 0.74, 0.806)


def surface(run):
    """(ix, iy, step, density, km2) of the finest scored cells, the floor density and the unscored area."""
    c = np.array(sqlite3.connect(run / "result.gpkg").execute("select ix, iy, step_m, score from cells").fetchall())
    known = {(int(a), int(b), int(s)) for a, b, s, _ in c}
    leaf = [not any((2 * int(a) + i, 2 * int(b) + j, int(s) // 2) in known for i in (0, 1) for j in (0, 1)) for a, b, s, _ in c]
    c = c[leaf]
    km2 = (c[:, 2] / 1000) ** 2
    circle = math.pi * json.loads((run / "result.json").read_text())["area"]["radius_km"] ** 2
    region = max(circle, km2.sum())
    r = np.exp((c[:, 3] - c[:, 3].max()) / CAL["temperature"])
    floor = CAL["floor"] / region
    return c, (1 - CAL["floor"]) * r / (r * km2).sum() + floor, km2, floor, region - km2.sum()


def score(run, lat, lon):
    c, dens, km2, floor, rest = surface(run)
    x, y = ALBERS.transform(lon, lat)
    at = np.flatnonzero((c[:, 0] == np.floor(x / c[:, 2])) & (c[:, 1] == np.floor(y / c[:, 2])))
    d = dens[at[0]] if len(at) else floor
    return float((dens * km2)[dens >= d].sum() + (floor * rest if floor >= d else 0))


def areas(run):
    _, dens, km2, _, _ = surface(run)
    o = np.argsort(-dens)
    held = np.cumsum((dens * km2)[o])
    return [float(km2[o][held <= q].sum()) for q in MASSES]


def conformal(scores, level):
    k = math.ceil(level * (len(scores) + 1))
    return sorted(scores)[k - 1] if k <= len(scores) else 1.0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out", nargs="+", type=Path)
    ap.add_argument("--clips")
    a = ap.parse_args()
    where = {r["case"]: (float(r["observer_lat"]), float(r["observer_lon"])) for r in csv.DictReader(open(a.clips))} if a.clips else {}
    rows = {}
    for out in a.out:
        for run in sorted((out / "res").glob("*-right")):
            j = json.loads((run / "result.json").read_text())
            if j["status"] != "found":
                continue
            case = run.name.split("-")[0]
            if case not in where:
                s = (out / case / "s.toml").read_text()
                where[case] = tuple(float(re.search(rf"{k}_deg = (.*)", s)[1]) for k in ("lat", "lon"))
                at = where.pop(case)
            else:
                at = where[case]
            p = j["posterior"]
            kind = "turning" if p["hpd_mass"] == next(s["q_hat"][-1] for s in CAL["stratum"] if s.get("turning")) else f"{j['events_used']} passes"
            rows.setdefault(kind, []).append((score(run, *at), p["hpd_mass"], p["area_km2"], areas(run), case))
    for kind, r in sorted(rows.items()):
        s = [x[0] for x in r]
        print(f"{kind}: {len(r)} answered, true spot in the shipped region {sum(x[0] <= x[1] for x in r)}, median {np.median([x[2] for x in r]):.2f} km2")
        print("   scores", " ".join(f"{x:.3f}" for x in sorted(s)))
        print("   mass for 50/80/90%:", " ".join(f"{conformal(s, q):.3f}" for q in (0.5, 0.8, 0.9)))
        print("   median km2 at mass", ", ".join(f"{q}: {v:.2f}" for q, v in zip(MASSES, np.median([x[3] for x in r], 0))))


if __name__ == "__main__":
    main()
