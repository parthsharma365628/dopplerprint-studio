"""Measure how many plane tones are still found when real noise is mixed into real phone recordings.

Takes the 40 phone clips of zenodo.org/records/24075029, whose pitch over time is published with them, adds wind
(ESC-50), street traffic, a park and cafeteria voices (DEMAND, zenodo.org/records/1227121) at several levels and
runs `dopplerprint discover` with each settings file. Levels are dB above the clip's own sound, plane included,
within 50-1000 Hz.

A tone is right when it follows the published pitch, or a fixed multiple of it, within 0.6 % through a fall of at
least 3 %. "wrong" counts usable tones that don't. Noise alone is searched too: any usable tone there is wrong.
Even-numbered clips are `dev`, for choosing settings; odd ones are `test`, and use other parts of the noise.

usage: python3 bench_noise.py BIN DATA OUT --arms base= NAME=params.json ... [--split dev]
DATA holds raw_flight_data/ (the clips), ESC-50-master/, and STRAFFIC/, NPARK/, PCAFETER/ with ch01.wav.
An arm `NAME=@gate` or `NAME=@moving` cleans the sound with noisereduce first instead, and
`NAME=!BIN` uses another build.
Needs numpy, scipy, soundfile. Finished runs are reused, unless the build, the settings file or the sounds changed.
"""
import argparse
import csv
import hashlib
import json
import os
import subprocess
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime
from pathlib import Path

import numpy as np
import soundfile as sf
from scipy.signal import butter, resample_poly, sosfiltfilt

SR = 8000
MIN_PASS_P, MAX_D_RATIO = 0.5, 1000.0  # `usable` in events/passlike.rs


def load(path):
    x, sr = sf.read(path, dtype="float32", always_2d=True)
    g = np.gcd(sr, SR)
    return resample_poly(x.mean(1), SR // g, sr // g)


def band_rms(x):
    y = sosfiltfilt(butter(4, [50, 1000], "bandpass", fs=SR, output="sos"), x)
    return float(np.sqrt(np.mean(y**2)))


def key(*parts):
    """Short and different for different contents: files by what is in them, anything else as it is written."""
    h = hashlib.sha256()
    for p in parts:
        h.update((hashlib.sha256(p.read_bytes()).hexdigest() if isinstance(p, Path) else repr(p)).encode())
    return h.hexdigest()[:10]


def noises(data):
    out = {k: load(next(data.rglob(f"{d}/ch01.wav"))) for k, d in (("traffic", "STRAFFIC"), ("park", "NPARK"), ("voices", "PCAFETER"))}
    esc = next(data.rglob("esc50.csv"))
    fade, wind = SR // 4, np.zeros(0, "float32")
    ramp = np.linspace(0, 1, fade, dtype="float32")
    for r in csv.DictReader(open(esc)):
        if r["category"] == "wind":
            y = load(esc.parent.parent / "audio" / r["filename"])
            y = y / max(band_rms(y), 1e-6)
            if len(wind):
                wind[-fade:] = wind[-fade:] * (1 - ramp) + y[:fade] * ramp
                y = y[fade:]
            wind = np.concatenate([wind, y])
    out["wind"] = wind
    return out


def cases(data):
    out = []
    for f in sorted(data.rglob("frequency_vs_time_used.csv")):
        wav = next(f.parent.glob("*.wav"))
        t0 = datetime.strptime(wav.stem.split("_")[-1], "%Y-%m-%dT%H-%M-%S.%fZ")
        rows = list(csv.DictReader(open(f)))
        t = np.array([(datetime.strptime(r["time_utc"], "%Y-%m-%dT%H:%M:%S.%fZ") - t0).total_seconds() for r in rows])
        k = np.argsort(t)
        out.append((f.parent.name, wav, t[k], np.array([float(r["frequency_hz"]) for r in rows])[k]))
    return out


def cleaned(x, how):
    """Noise reduction before the search, by noisereduce (MIT licence)."""
    import noisereduce as nr

    y = nr.reduce_noise(y=x, sr=SR, stationary=how == "@gate", n_fft=2048, prop_decrease=0.9, time_mask_smooth_ms=128, freq_mask_smooth_hz=20)
    return 0.5 * y / max(np.abs(y).max(), 1e-9)


def judge(ev, t, f):
    """Whether an event follows the published pitch."""
    et, ef = np.array(ev["ridge"]["t"]), np.array(ev["ridge"]["f_hz"])
    k = (et >= t[0]) & (et <= t[-1])
    if k.sum() < 8 or k.mean() < 0.4:
        return False
    # The published points scatter by about 1 %, so compare with their running median.
    n = max(3, len(t) // 25) | 1
    sm = np.median(np.lib.stride_tricks.sliding_window_view(np.pad(f, n // 2, "edge"), n), axis=1)
    ref = np.interp(et[k], t, sm)
    r = ef[k] / ref
    return bool(np.median(np.abs(r / np.median(r) - 1)) < 0.006 and ref.max() / ref.min() > 1.03)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("bin")
    ap.add_argument("data", type=Path)
    ap.add_argument("out", type=Path)
    ap.add_argument("--arms", nargs="+", default=["base="])
    ap.add_argument("--split", default="dev", choices=["dev", "test", "all"])
    ap.add_argument("--levels", default="0,6,12")
    ap.add_argument("--jobs", type=int, default=4)
    a = ap.parse_args()
    (a.out / "wav").mkdir(parents=True, exist_ok=True)
    cs = [(i, *c) for i, c in enumerate(cases(a.data)) if a.split == "all" or (i % 2 == 0) == (a.split == "dev")]
    mixes = [("clean", 0)] + [(n, int(l)) for n in ("wind", "traffic", "park", "voices") for l in a.levels.split(",")]
    jobs = []
    ns = None
    noise = key(*[next(a.data.rglob(f"{d}/ch01.wav")) for d in ("STRAFFIC", "NPARK", "PCAFETER")], *sorted(next(a.data.rglob("esc50.csv")).parent.parent.glob("audio/*.wav")))
    for i, name, wav, t, f in cs:
        x, same = None, key(wav, noise)
        for n, l in mixes + [(n, None) for n in ("wind", "traffic", "park", "voices")]:
            p = a.out / "wav" / f"{name}-{n}-{'alone' if l is None else l}-{same}.wav"
            jobs.append((name, n, l, p, t, f))
            if p.exists():
                continue
            ns = ns or noises(a.data)
            if x is None:
                x = load(wav)
            y = x
            if n != "clean":
                z = ns[n]
                half = len(z) // 2  # dev clips use the first half of each noise, test clips the second
                s = (i % 2) * half + (i * 7919 * 13) % max(1, half - len(x))
                z = z[s : s + len(x)]
                z = np.pad(z, (0, len(x) - len(z)), "wrap")
                z = z / band_rms(z)
                y = z if l is None else x + z * band_rms(x) * 10 ** (l / 20)
            sf.write(p, 0.5 * y / np.abs(y).max(), SR, "PCM_16")

    def run(j):
        (arm, params), (name, n, l, p, t, f) = j
        o = a.out / arm / f"{p.stem}-{builds[arm]}.json"
        if not o.exists():
            o.parent.mkdir(exist_ok=True)
            src = p
            if params.startswith("@"):
                src = a.out / arm / p.name
                sf.write(src, cleaned(sf.read(p, dtype="float32")[0], params), SR, "PCM_16")
            binary = params[1:] if params.startswith("!") else a.bin
            cmd = [binary, "discover", str(src), "--out", str(o)] + (["--params", params] if params[:1] not in ("", "@", "!") else [])
            subprocess.run(cmd, check=True, capture_output=True, env=os.environ | {"RAYON_NUM_THREADS": "1"})
            if src != p:
                src.unlink()
        ev = json.loads(o.read_text())
        ev = ev if isinstance(ev, list) else ev["events"]
        ok = [e for e in ev if e.get("pass_p", 0) >= MIN_PASS_P and e["fit"]["d_range"][1] <= MAX_D_RATIO * max(e["fit"]["d_range"][0], 1e-9)]
        right = [e for e in ok if l is not None and judge(e, t, f)]
        return arm, n, l, name, bool(right), len(ok) - len(right)

    arms = [tuple(x.split("=", 1)) for x in a.arms]
    builds = {arm: key(Path(v[1:] if v.startswith("!") else a.bin), Path(v) if v[:1] not in ("", "@", "!") else v) for arm, v in arms}
    with ThreadPoolExecutor(a.jobs) as ex:
        rows = list(ex.map(run, [(arm, j) for arm in arms for j in jobs]))
    (a.out / f"rows-{a.split}.json").write_text(json.dumps(rows))
    keys = [(n, l) for n, l in mixes] + [(n, None) for n in ("wind", "traffic", "park", "voices")]
    print(f"{len(cs)} clips ({a.split}). Clips with the plane's tone / wrong usable tones")
    print(f"{'':14}" + "".join(f"{arm:>13}" for arm, _ in arms))
    tot = {arm: [0, 0, 0] for arm, _ in arms}
    for n, l in keys:
        line = f"{n:8}{'alone' if l is None else f'+{l}':6}"
        for arm, _ in arms:
            q = [r for r in rows if (r[0], r[1], r[2]) == (arm, n, l)]
            g, w = sum(r[4] for r in q), sum(r[5] for r in q)
            tot[arm][0] += g * (n != "clean")
            tot[arm][2 if l is None else 1] += w * (n != "clean")
            line += f"{g:8}/{w:<4}"
        print(line)
    print("all noisy     " + "".join(f"{v[0]:8}/{v[1]:<4}" for v in tot.values()), " noise alone:", {k: v[2] for k, v in tot.items()})


if __name__ == "__main__":
    main()
