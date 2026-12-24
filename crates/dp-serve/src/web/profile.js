// Height and distance of the plane through the recording, on the same time axis as the spectrogram.
import { clock, css, NICE, LEFT, BOTTOM } from "./timeline.js";
import { heightText, metresText, axis } from "./explain.js";

const LANES = [["height", "Height above ground", "--blue", heightText], ["range", "Distance from the spot", "--magenta", metresText]];

export class Profile extends EventTarget {
  constructor(canvas) {
    super();
    Object.assign(this, { canvas, rows: [], dur: 0, t: 0, hover: null });
    new ResizeObserver(() => this.draw()).observe(canvas);
    const at = (e) => Math.max(0, Math.min(this.dur, (e.offsetX - LEFT) / (canvas.clientWidth - LEFT) * this.dur)), seek = (e) => this.dispatchEvent(new CustomEvent("seek", { detail: at(e) }));
    canvas.addEventListener("pointerdown", (e) => { if (!this.dur) return; canvas.setPointerCapture(e.pointerId); this.drag = true; seek(e); });
    canvas.addEventListener("pointermove", (e) => { if (this.drag) seek(e); this.hover = this.dur ? at(e) : null; this.draw(); });
    canvas.addEventListener("pointerup", () => { this.drag = false; });
    canvas.addEventListener("pointerleave", () => { this.hover = null; this.draw(); });
  }
  /** `rows` are [{t, height, range} | {t}] in time order. */
  load(rows, dur) { this.rows = rows; this.dur = dur; this.draw(); }
  at(t) { this.t = t; if (!this.canvas.hidden) this.draw(); }
  near(t) { return this.rows[Math.max(0, Math.min(this.rows.length - 1, Math.round(t / (this.dur || 1) * (this.rows.length - 1))))]; }

  draw() {
    const cv = this.canvas, W = cv.clientWidth, H = cv.clientHeight, k = devicePixelRatio || 1;
    if (!W || !H) return;
    if (cv.width !== Math.round(W * k) || cv.height !== Math.round(H * k)) { cv.width = Math.round(W * k); cv.height = Math.round(H * k); }
    const g = cv.getContext("2d"), X = (t) => LEFT + t / (this.dur || 1) * (W - LEFT), ink = css("--ink"), muted = css("--muted"), panel = css("--panel");
    g.setTransform(k, 0, 0, k, 0, 0); g.fillStyle = panel; g.fillRect(0, 0, W, H); g.textBaseline = "middle"; g.font = "500 13px Barlow, sans-serif";
    const known = this.rows.filter((r) => r.height !== undefined);
    if (!known.length) { g.fillStyle = muted; g.textAlign = "center"; g.fillText("No matched flight to plot. Open a located recording to see its height and distance.", W / 2, H / 2, W - 20); return; }
    const h = (H - BOTTOM) / 2, at = this.near(this.hover ?? this.t);
    LANES.forEach(([key, name, color, text], i) => {
      const top = i * h, { max, step } = axis(Math.max(...known.map((r) => r[key])), key === "height"), Y = (v) => top + h - 1 - Math.max(0, v) / max * (h - 24);
      g.strokeStyle = css("--line"); g.lineWidth = 1; g.fillStyle = muted; g.textAlign = "right";
      for (let v = 0; v <= max + 1e-6; v += step) { g.beginPath(); g.moveTo(LEFT, Y(v)); g.lineTo(W, Y(v)); g.stroke(); if (v > 0) g.fillText(text(v), LEFT - 6, Y(v), LEFT - 8); }
      let run = [];
      const flush = () => {
        if (run.length > 1) {
          g.beginPath(); run.forEach((r, j) => (j ? g.lineTo(X(r.t), Y(r[key])) : g.moveTo(X(r.t), Y(r[key]))));
          g.strokeStyle = css(color); g.lineWidth = 2.4; g.lineJoin = "round"; g.stroke();
          g.lineTo(X(run.at(-1).t), Y(0)); g.lineTo(X(run[0].t), Y(0)); g.globalAlpha = 0.12; g.fillStyle = css(color); g.fill(); g.globalAlpha = 1;
        }
        run = [];
      };
      for (const r of this.rows) if (r[key] === undefined) flush(); else run.push(r);
      flush();
      if (at?.[key] !== undefined) { g.beginPath(); g.arc(X(at.t), Y(at[key]), 4.5, 0, 7); g.fillStyle = css(color); g.fill(); g.strokeStyle = panel; g.lineWidth = 2; g.stroke(); }
      const label = `${key === "height" && known[0].sea ? "Height above sea level" : name}${at?.[key] !== undefined ? `: ${text(at[key])}` : ""}`;
      g.textAlign = "left"; g.font = "600 13px Barlow, sans-serif"; g.fillStyle = panel; g.fillRect(LEFT + 4, top + 2, g.measureText(label).width + 12, 18); g.fillStyle = ink; g.fillText(label, LEFT + 10, top + 12); g.font = "500 13px Barlow, sans-serif";
    });
    const step = NICE.find((n) => this.dur / n <= Math.max(3, W / 95)) || 7200;
    g.textAlign = "center"; g.fillStyle = ink;
    for (let t = 0; t <= this.dur; t += step) if (X(t) < W - 16) g.fillText(clock(t), X(t), H - BOTTOM / 2 + 1);
    g.fillRect(X(this.t) - 1, 0, 2, H - BOTTOM);
    if (this.hover !== null) { g.globalAlpha = 0.4; g.fillRect(X(this.hover), 0, 1, H - BOTTOM); g.globalAlpha = 1; }
  }
}
