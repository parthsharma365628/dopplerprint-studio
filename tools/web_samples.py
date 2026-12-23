"""Shrinks `cargo run --release -p dp-cli --example web_samples -- <in>` output into the site's bundled samples.

usage: web_samples.py <in> [<overture dir>]    (needs ffmpeg)
"""

import json
import subprocess
import sys
from pathlib import Path

OUT = Path(__file__).parent.parent / "crates/dp-serve/src/web/samples"
SAMPLES = ("two-passes", "one-pass", "wrong-hour")


def rounded(v, nd=6):
    if isinstance(v, float):
        return round(v, nd)
    if isinstance(v, list):
        return [rounded(x, nd) for x in v]
    return {k: rounded(x, nd) for k, x in v.items()} if isinstance(v, dict) else v


def dump(path, value):
    path.write_text(json.dumps(value, separators=(",", ":")))


def samples(src):
    for name in SAMPLES:
        d, out = src / name, {}
        for key, file in (("result", "result.json"), ("geojson", "result.geojson"), ("spectrogram", "spectrogram.json"), ("truth", "truth.json")):
            out[key] = rounded(json.loads((d / file).read_text())) if (d / file).exists() else None
        out["result"]["files"] = []
        out["result"]["audio"] = "recording.wav"
        dump(OUT / f"{name}.json", out)
        if name != "wrong-hour":  # same recording as one-pass
            subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", d / "recording.wav", "-b:a", "24k", OUT / f"{name}.mp3"], check=True)


KINDS = {
    "motorway": "road1", "trunk": "road1", "primary": "road2", "secondary": "road2", "tertiary": "road3",
    "residential": "road4", "unclassified": "road4", "living_street": "road4", "standard_gauge": "rail",
}  # fmt: skip


def basemap(src):
    feats = []

    def add(name, kind_of):
        for f in json.loads((src / f"{name}.json").read_text())["features"]:
            p = f["properties"]
            if kind := kind_of(p):
                props = {"k": kind} | ({"name": p["name"]} if kind in ("city", "village", "road1", "road2") and p.get("name") else {})
                feats.append({"type": "Feature", "properties": props, "geometry": rounded(f["geometry"], 5)})

    add("cover", lambda p: "wood" if p["class"] in ("forest", "wood", "scrub") else None)
    add("landuse", lambda p: "urban" if p["class"] in ("residential", "commercial", "industrial", "retail") else "park" if p["class"] in ("park", "golf_course") else None)
    add("water", lambda p: "stream" if p["class"] in ("stream", "ditch") else "river" if p["class"] == "river" else None if p["class"] == "swimming_pool" else "water")
    add("roads", lambda p: "rail" if p["sub"] == "rail" else KINDS.get(p["class"]))
    add("places", lambda p: "city" if p["class"] == "city" else "village" if p["class"] in ("village", "hamlet") else None)
    dump(OUT / "basemap.json", {"type": "FeatureCollection", "features": feats})


if __name__ == "__main__":
    OUT.mkdir(exist_ok=True)
    samples(Path(sys.argv[1]))
    if len(sys.argv) > 2:
        basemap(Path(sys.argv[2]))
