// The recording as a picture you can scrub: spectrogram, heard and fitted pitch curves, and the playhead.

export const clock = (s) => `${Math.floor(Math.max(0, s) / 60)}:${String(Math.floor(Math.max(0, s) % 60)).padStart(2, "0")}`;
export const NICE = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 1800, 3600];
export const LEFT = 58, BOTTOM = 22;
export const css = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));

/** A spectrogram in the page's colours, kept until the theme changes. */
export function tint(spec) {
  const key = css("--spec-lo") + css("--spec-hi");
  if (spec.tint?.key === key) return spec.tint.img;
  const { gray, w, h } = spec, a = rgb(css("--spec-lo")), b = rgb(css("--spec-hi"));
  const img = new OffscreenCanvas(w, h), g = img.getContext("2d"), d = g.createImageData(w, h);
  for (let i = 0; i < gray.length; i++) {
    const k = Math.max(0, gray[i] / 255 - 0.12) / 0.88;
    for (let c = 0; c < 3; c++) d.data[i * 4 + c] = a[c] + (b[c] - a[c]) * k;
    d.data[i * 4 + 3] = 255;
  }
  g.putImageData(d, 0, 0);
  spec.tint = { key, img };
  return img;
}

export class Timeline extends EventTarget {
  constructor(canvas, slider) {
    super();
    Object.assign(this, { canvas, slider, spec: null, events: [], extra: null, t: 0, dur: 0, zoom: false, hover: null });
    new ResizeObserver(() => this.draw()).observe(canvas);
    const at = (e) => this.timeAt(e.offsetX);
    canvas.addEventListener("pointerdown", (e) => { if (!this.dur) return; canvas.setPointerCapture(e.pointerId); this.drag = true; this.seek(at(e)); });
    canvas.addEventListener("pointermove", (e) => { if (this.drag) this.seek(at(e)); this.hover = [e.offsetX, e.offsetY]; this.draw(); });
    canvas.addEventListener("pointerup", () => { this.drag = false; });
    canvas.addEventListener("pointerleave", () => { this.hover = null; this.draw(); });
    slider.addEventListener("input", () => this.seek(+slider.value));
  }

  load({ spec = null, events = [], duration = 0 }) {
    Object.assign(this, { spec, events, extra: null, dur: duration || spec?.t1 || 0, t: 0 });
    this.slider.max = this.dur; this.slider.disabled = !this.dur;
    this.at(0);
  }

  range() {
    const s = this.spec, lo = Math.max(s?.lo ?? 40, 40), hi = s?.hi ?? 1000;
    if (!this.zoom || !this.events.length) return [lo, hi];
    const f = this.events.flatMap((e) => (e.curve?.ridge || []).map((p) => p[1]));
    return f.length ? [Math.max(lo, Math.min(...f) * 0.86), Math.min(hi, Math.max(...f) * 1.16)] : [lo, hi];
  }

  size() { return [this.canvas.clientWidth, this.canvas.clientHeight]; }
  timeAt(x) { return Math.max(0, Math.min(this.dur, (x - LEFT) / (this.size()[0] - LEFT) * this.dur)); }
  seek(t) { this.dispatchEvent(new CustomEvent("seek", { detail: t })); }
  at(t) {
    this.t = t; this.slider.value = t;
    this.slider.setAttribute("aria-valuetext", `${clock(t)} of ${clock(this.dur)}`);
    this.draw();
  }

  draw() {
    const [W, H] = this.size(), k = devicePixelRatio || 1, cv = this.canvas;
    if (!W || !H) return;
    if (cv.width !== Math.round(W * k) || cv.height !== Math.round(H * k)) { cv.width = Math.round(W * k); cv.height = Math.round(H * k); }
    const g = cv.getContext("2d");
    g.setTransform(k, 0, 0, k, 0, 0);
    g.fillStyle = css("--spec-lo"); g.fillRect(0, 0, W, H);
    const [lo, hi] = this.range(), h = H - BOTTOM, L = Math.log(hi / lo);
    const X = (t) => LEFT + t / (this.dur || 1) * (W - LEFT), Y = (f) => h * (1 - Math.log(f / lo) / L);
    if (this.spec) {
      const s = this.spec, S = Math.log(s.hi / s.lo), top = Math.log(s.hi / hi) / S * s.h, bot = Math.log(s.hi / lo) / S * s.h;
      g.imageSmoothingQuality = "high";
      g.drawImage(tint(s), 0, top, s.w, bot - top, X(s.t0), 0, X(s.t1) - X(s.t0), h);
    }
    const line = (pts, color, width, dash = []) => {
      g.beginPath(); g.strokeStyle = color; g.lineWidth = width; g.setLineDash(dash); g.lineJoin = "round";
      pts.forEach(([t, f], i) => (i ? g.lineTo(X(t), Y(f)) : g.moveTo(X(t), Y(f)))); g.stroke(); g.setLineDash([]);
    };
    g.save(); g.beginPath(); g.rect(LEFT, 0, W - LEFT, h); g.clip();
    for (const e of this.events) if (e.curve) {
      line(e.curve.fit, css("--panel"), 5); line(e.curve.fit, css(e.matched ? "--magenta" : "--muted"), 2.4);
    }
    if (this.extra) { line(this.extra, css("--panel"), 5); line(this.extra, css("--blue"), 2.4, [6, 4]); }
    g.restore();
    g.font = "500 13px Barlow, sans-serif"; g.fillStyle = css("--ink"); g.textBaseline = "middle"; g.textAlign = "right";
    const ticks = this.zoom && hi / lo < 3 ? Array.from({ length: 4 }, (_, i) => Math.round(lo * (hi / lo) ** ((i + 0.5) / 4))) : [50, 100, 200, 400, 800];
    for (const f of ticks) if (f > lo && f < hi && Y(f) > 9 && Y(f) < h - 6) g.fillText(`${f} Hz`, LEFT - 7, Y(f));
    if (this.dur) {
      const step = NICE.find((n) => this.dur / n <= Math.max(3, W / 95)) || 7200;
      g.textAlign = "center";
      for (let t = 0; t <= this.dur; t += step) if (X(t) < W - 16) g.fillText(clock(t), X(t), h + BOTTOM / 2 + 1);
      g.fillStyle = css("--ink"); g.fillRect(X(this.t) - 1, 0, 2, h);
      g.beginPath(); g.moveTo(X(this.t) - 6, 0); g.lineTo(X(this.t) + 6, 0); g.lineTo(X(this.t), 8); g.fill();
    }
    if (this.hover && this.dur && this.hover[0] > LEFT && this.hover[1] < h) {
      const [x, y] = this.hover, text = `${clock(this.timeAt(x))}, ${Math.round(lo * Math.exp(L * (1 - y / h)))} Hz`;
      const tw = g.measureText(text).width + 14, bx = Math.min(W - tw - 4, x + 12), by = Math.max(4, y - 28);
      g.fillStyle = css("--ink"); g.fillRect(bx, by, tw, 22);
      g.fillStyle = css("--panel"); g.textAlign = "left"; g.fillText(text, bx + 7, by + 12);
    }
  }
}
