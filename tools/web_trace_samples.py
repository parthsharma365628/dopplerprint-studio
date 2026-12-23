"""Shrinks saved `POST /api/jobs/{id}/trace` answers into the site's bundled examples.

    python tools/web_trace_samples.py one-pass=answer.json two-passes=answer.json
"""

import base64
import io
import json
import sys
from pathlib import Path

from PIL import Image

OUT = Path(__file__).parent.parent / "crates/dp-serve/src/web/samples"
WIDTH, HEIGHT = 900, 300


def rounded(x):
    if isinstance(x, float):
        return float(f"{x:.6g}")
    if isinstance(x, list):
        return [rounded(v) for v in x]
    return {k: rounded(v) for k, v in x.items()} if isinstance(x, dict) else x


for arg in sys.argv[1:]:
    name, src = arg.split("=", 1)
    d = json.loads(Path(src).read_text())
    for im in d["images"].values():
        pic = Image.open(io.BytesIO(base64.b64decode(im["png_b64"]))).convert("L").resize((WIDTH, HEIGHT), Image.LANCZOS)
        buf = io.BytesIO()
        pic.point(lambda v: v // 8 * 8 + 4).save(buf, "PNG", optimize=True)
        im["png_b64"] = base64.b64encode(buf.getvalue()).decode()
    out = OUT / f"{name}-trace.json"
    out.write_text(json.dumps(rounded(d), separators=(",", ":")))
    print(out.name, out.stat().st_size)
