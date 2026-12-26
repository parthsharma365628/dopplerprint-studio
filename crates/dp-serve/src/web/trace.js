// How the pitch curves were found, step by step, and the place to correct them before searching again.
import { h, toast } from "./dom.js";
import { fromEngine } from "./spectrum.js";
import { clock, tint, NICE, css } from "./timeline.js";
import { metresText } from "./explain.js";

const STEPS = [
  ["Raw sound", "raw", "Time runs left to right and pitch upwards. Strong marks are loud pitches. Wind and traffic sit in here too."],
  ["Background removed", "even", "Each pitch is compared with its own usual level, so steady hum and noise fade and moving tones stand out."],
  ["Overtones stacked", "stacked", "A propeller makes a low note and a ladder of overtones that all slide together. Adding them up turns the ladder into one stronger line at the lowest note."],
  ["Lines followed", "even", "The engine follows every line that could be a falling tone. Blue shows each piece it followed."],
  ["Joined and checked", "even", "Pieces that belong together are joined. Lines that are too short, too faint or the wrong shape are turned down: those are dashed. Choose one to see why."],
  ["Flyby shape fitted", "even", "Each line left gets the curve a passing aircraft would make, in magenta. A line no straight flyby can make, like a turning plane's, is kept whole and compared with each flight's real path. The search uses these curves, so a mistake here moves the answer."],
];
const LAST = STEPS.length - 1;

const pct = (v) => `${+(v * 100).toFixed(1)}%`, sec = (v) => `${v} s`, hz = (v) => `${v} Hz`;
/** [setting, label, how it reads, what it does]. The engine sends the limits. */
const SETTINGS = [
  ["min_snr", "Faintest line to keep", String, "Lower finds quieter aircraft, and more false lines."],
  ["min_duration_s", "Shortest line to keep", sec, "Lower keeps brief passes."],
  ["max_gap_s", "Longest gap to bridge", sec, "Higher joins a line that fades out and comes back."],
  ["min_drop", "Smallest fall in pitch", pct, "Lower keeps slow or distant aircraft, and more steady hum."],
  ["max_rmse_rel", "How far a line may stray from the flyby shape", pct, "Higher keeps turning aircraft and wobbly lines."],
  ["min_path_score", "How clear a piece must be to be followed", String, "Lower follows more pieces."],
  ["max_rel_slope", "Steepest fall to follow, per second", pct, "Higher follows fast, close passes."],
  ["harmonics", "Overtones to stack", String, "More helps with propellers, fewer with pure tones."],
  ["f_min", "Lowest pitch", hz, "Raise it to ignore rumble."],
  ["f_max", "Highest pitch", hz, "Lower it to ignore hiss."],
];
/** What the lines mean at each step: [how it is drawn, what it is, shown only if]. */
const KEY = {
  3: [["piece", "A line it followed"]],
  4: [["piece", "Kept"], ["dropped", "Turned down"]],
  [LAST]: [["fit", "The curve the search uses"], ["heard", "The sound it was fitted to"], ["fit off", "Left out of the search", (v) => v.items.some((x) => !x.on)], ["draft", "Through your points", (v) => v.items.some((x) => x.key === v.picked && x.points)]],
};
const SHOWN = 5, MAX_PASSES = 8, HANDLES = 8, LEFT = 58, BOTTOM = 24;
const NS = "http://www.w3.org/2000/svg";
const svg = (tag, props = {}) => { const e = document.createElementNS(NS, tag); for (const [k, v] of Object.entries(props)) e.setAttribute(k, v); return e; };
const at = (line, t) => {
  const i = line.findIndex((p) => p[0] >= t);
  if (i <= 0) return line[i < 0 ? line.length - 1 : 0][1];
  const [a, b] = [line[i - 1], line[i]];
  return a[1] + (b[1] - a[1]) * (t - a[0]) / (b[0] - a[0] || 1);
};
/** A few evenly spaced points to hold on to. */
const handles = (line, n = HANDLES) => {
  const a = line[0][0], b = line.at(-1)[0];
  return Array.from({ length: n }, (_, i) => { const t = a + (b - a) * i / (n - 1); return [t, at(line, t)]; });
};

/** Events: "seek" (s), "search" ({settings, passes}). */
export class TraceView extends EventTarget {
  constructor(root) {
    super();
    this.root = root; this.turn = 0; this.panel = h("div", { className: "stack" });
    this.canvas = h("canvas", { "aria-hidden": "true" });
    this.svg = svg("svg", { role: "group", "aria-label": "Curves on the recording" });
    this.chart = h("div", { className: "chart" }, this.canvas, this.svg);
    const b = (text, onclick, props = {}) => h("button", { type: "button", onclick, ...props }, text);
    this.drawButton = b("Draw a curve", () => this.drawing(!this.pen), { "aria-pressed": "false" });
    this.undoButton = b("Undo", () => this.undo());
    this.pan = h("input", { type: "range", min: 0, step: 0.1, "aria-label": "Move along the recording", oninput: () => { const w = this.v.t1 - this.v.t0; this.look({ ...this.v, t0: +this.pan.value, t1: +this.pan.value + w }); } });
    this.key = h("ul", { className: "chart-key", "aria-label": "What the lines mean" });
    this.caption = h("p", { className: "caption", role: "status" });
    root.replaceChildren(
      h("div", { className: "bar-tools", role: "toolbar", "aria-label": "Curve tools" }, this.drawButton, this.undoButton,
        h("span", { className: "gap" }), b("Zoom out", () => this.zoom(1.6)), b("Zoom in", () => this.zoom(1 / 1.6)), b("Whole recording", () => this.look(this.full()))),
      this.chart, this.pan, this.key, this.caption);
    new ResizeObserver(() => this.draw()).observe(this.chart);
    this.pointer();
  }

  /** `ask` is {trace(settings), fit(settings, points, snap)} or null when nothing can be changed. */
  async open({ title, back, ask = null, trace = null, settings = null, passes = null, attempt = 1, blocked = "" }) {
    const turn = ++this.turn;
    Object.assign(this, { title, back, ask, attempt, blocked, step: LAST, items: [], past: [], picked: null, trace: null, t: 0, v: null, busy: "", steps: null, dials: null, more: null, lost: null, changing: 0 });
    this.drawing(false); this.svg.replaceChildren(); this.draw();
    this.say("Listening to the recording…");
    this.panel.replaceChildren(h("p", { className: "file" }, title), h("h1", {}, "How the curves were found"), h("p", { className: "quiet" }, "Listening to the recording…"));
    const data = trace || await ask.trace(settings);
    if (turn !== this.turn) return false;
    await this.take(data);
    if (turn !== this.turn) return false;
    if (passes) {
      const used = new Set(passes.map((p) => p.found).filter((x) => x !== undefined));
      this.items.forEach((x) => { x.on = used.has(x.id); });
      for (const p of passes) if (p.points) this.add({ points: p.points, snap: p.snap !== false, on: true });
    }
    this.look(this.full()); this.build(); this.show(LAST);
    return true;
  }
  close() { this.turn++; clearInterval(this.show_); this.show_ = null; clearTimeout(this.wait); }

  async take(data) {
    const [raw, even, stacked] = await Promise.all(["raw", "even", "stacked"].map((k) => fromEngine(data.images[k])));
    this.trace = { ...data, pics: { raw, even, stacked } };
    this.settings = { ...data.settings };
    const mine = this.items.filter((x) => x.points);
    this.items = [...data.passes.map((p) => ({ key: `f${p.id}`, id: p.id, on: p.used, data: p })), ...mine];
    mine.forEach((x) => this.fit(x));
  }

  // ---- what a search would use ----
  get edited() { return this.items.some((x) => (x.points ? x.on : x.on !== x.data.used)); }
  get tuned() { return Object.keys(this.trace.defaults).some((k) => this.settings[k] !== this.trace.defaults[k]); }
  request() {
    return {
      settings: this.tuned ? this.settings : null,
      passes: this.edited ? this.items.filter((x) => x.on).map((x) => (x.points ? { points: x.points, snap: x.snap } : { found: x.id })) : null,
    };
  }

  // ---- changes, each of which can be undone ----
  keep() { this.past.push({ trace: this.trace, settings: { ...this.settings }, picked: this.picked, items: structuredClone(this.items) }); if (this.past.length > 60) this.past.shift(); }
  undo() {
    const p = this.past.pop();
    if (!p) return;
    clearTimeout(this.wait); this.changing = 0; this.busy = "";
    Object.assign(this, p);
    this.items.filter((x) => x.points && !x.data).forEach((x) => this.fit(x));
    this.build(); this.draw(); toast("Undone");
  }
  add(x) { const it = { key: `d${++this.made || (this.made = 1)}`, id: null, on: true, snap: true, data: null, ...x }; this.items.push(it); this.fit(it); return it; }

  async fit(it) {
    const turn = this.turn, mine = it.asked = (it.asked || 0) + 1;
    it.busy = true; it.error = "";
    let got = null, error = "";
    try { got = await this.ask.fit(this.settings, it.points, it.snap); } catch (e) { error = e.message; }
    // Undo swaps the items for older copies, so look the curve up again.
    it = this.items.find((x) => x.key === it.key);
    if (turn !== this.turn || !it || mine !== it.asked) return;
    Object.assign(it, { busy: false, data: got || it.data, error });
    if (error) it.on = false; else if (it.wants) { it.on = true; it.wants = false; }
    this.list(); this.draw();
  }
  moved(it) { if (it.error) it.wants = true; clearTimeout(this.wait); this.wait = setTimeout(() => this.fit(it), 180); this.draw(); }

  adjust(it) {
    this.keep();
    if (!it.points) Object.assign(it, { was: { id: it.id, data: it.data }, points: handles(it.data.line), snap: true, on: true });
    this.fit(it); this.pick(it.key); this.show(LAST);
  }
  restore(it) { this.keep(); Object.assign(it, { id: it.was.id, data: it.was.data, points: undefined, was: undefined, error: "", on: true }); it.asked = (it.asked || 0) + 1; this.list(); this.draw(); }
  drop(it) { this.keep(); this.items = this.items.filter((x) => x !== it); this.pick(null); this.list(); }

  tune(name, value) {
    if (!this.changing) { this.keep(); this.changing = 1; }
    this.settings = { ...this.settings, [name]: value };
    clearTimeout(this.wait);
    this.wait = setTimeout(() => this.again(), 500);
  }
  async again() {
    const turn = this.turn, mine = this.changing = (this.changing || 0) + 1;
    this.busy = "Listening again with these settings…"; this.list(); this.say(this.busy);
    try {
      const data = await this.ask.trace(this.settings);
      if (turn !== this.turn || mine !== this.changing) return;
      await this.take(data);
      this.picked = this.items.some((x) => x.key === this.picked) ? this.picked : null;
      this.busy = ""; this.changing = 0;
    } catch (e) {
      if (turn !== this.turn || mine !== this.changing) return;
      this.busy = ""; this.changing = 0; this.undo(); toast(e.message); return;
    }
    this.build(); this.show(this.step);
  }

  // ---- left column ----
  build() {
    const { trace: T } = this, n = this.attempt;
    this.steps = h("ol", { className: "how-steps" }, STEPS.map(([name], i) => h("li", {}, h("button", { type: "button", onclick: () => { this.stopShow(); this.show(i); } }, name))));
    this.playSteps = h("button", { type: "button", onclick: () => (this.show_ ? this.stopShow() : this.startShow()) }, "Play the steps");
    this.listBox = h("div", { className: "stack" });
    const slider = ([name, label, read, note]) => {
      const r = T.ranges.find((x) => x.name === name);
      if (!r) return null;
      const out = h("output", {}, read(this.settings[name]));
      return h("label", { className: "dial" }, h("span", {}, label, out),
        h("input", { type: "range", min: r.min, max: r.max, step: r.step, value: this.settings[name], disabled: !this.ask, "data-setting": name, oninput: (e) => { out.textContent = read(+e.target.value); this.tune(name, +e.target.value); } }),
        h("small", {}, note));
    };
    const open = this.dials?.open, more = this.more?.open;
    this.more = h("details", { open: !!more }, h("summary", {}, "More settings"), SETTINGS.slice(SHOWN).map(slider),
      h("label", { className: "dial" }, h("span", {}, "Remove mains hum"), h("select", { disabled: !this.ask, onchange: (e) => this.tune("mains_hz", e.target.value ? +e.target.value : null) },
        [["", "Work it out"], ["50", "50 Hz"], ["60", "60 Hz"]].map(([v, t]) => new Option(t, v, false, v === String(this.settings.mains_hz ?? "")))), h("small", {}, "US power lines hum at 60 Hz.")));
    this.dials = h("details", { open: !!open }, h("summary", {}, "Change how it listens"),
      h("p", {}, "The usual settings suit most recordings. Change them if an aircraft you can hear was missed, or noise was taken for one."),
      SETTINGS.slice(0, SHOWN).map(slider), this.more,
      this.ask && h("button", { type: "button", disabled: !this.tuned, onclick: () => { this.keep(); this.settings = { ...T.defaults }; this.changing = 1; this.again(); } }, "Back to the usual settings"));
    this.panel.replaceChildren(...[
      h("p", { className: "file" }, this.title), h("h1", {}, "How the curves were found"),
      h("p", {}, "The location comes from the shape of these curves. Step through how they were found, and fix any that are wrong."),
      this.trace?.levelled && h("p", { className: "note" }, "Nothing usable was heard at first. These curves were found by listening again with wind, traffic and voices levelled out, so check them with extra care.", this.trace.faintest > this.settings.min_snr ? ` This second listen only takes curves that stand out by ${this.trace.faintest}, whatever “Faintest line to keep” says.` : ""),
      this.steps, h("p", {}, this.playSteps),
      h("section", {}, h("h2", {}, "Curves for the search"), this.listBox),
      this.ask && h("section", {},
        n > 1 && h("p", { className: "note" }, `This recording has been searched ${n} times. Each new try is another chance to match by luck, so trust an answer found after many tries less than one found first time.`),
        this.search = h("button", { type: "button", className: "primary", onclick: () => this.dispatchEvent(new CustomEvent("search", { detail: this.request() })) }, "Search again with these curves"),
        this.why = h("p", { className: "hint", role: "status" })),
      !this.ask && h("p", { className: "note" }, "This is a sample, so its curves can be looked at but not changed. Curves in your own recordings can be moved, redrawn or left out, and searched again."),
      this.dials].filter(Boolean));
    this.list(); this.mark();
  }

  list() {
    if (!this.listBox || !this.trace) return;
    const focus = document.activeElement?.closest?.("[data-act]")?.dataset.act, T = this.trace;
    const act = (key, name, text, onclick, className = "plain") => h("button", { type: "button", className, "data-act": `${name}-${key}`, onclick }, text);
    const row = (x, i) => {
      const d = x.data, name = x.points ? (x.was ? `Curve ${i + 1}, adjusted` : `Curve ${i + 1}, drawn by you`) : `Curve ${i + 1}`, on = this.picked === x.key;
      return h("li", { className: on ? "on" : "" },
        h("input", { type: "checkbox", checked: x.on, disabled: !this.ask || !!x.error, "data-act": `use-${x.key}`, "aria-label": `Use ${name} in the search`, onchange: (e) => { this.keep(); x.on = e.target.checked; this.list(); this.draw(); } }),
        h("div", {},
          act(x.key, "see", name, () => this.pick(on ? null : x.key, true), "name"),
          x.error ? h("p", { className: "error" }, x.error) : x.busy && !d ? h("p", {}, "Fitting…") : d && h("p", {},
            d.turns ? `Heard from ${clock(d.line[0][0])} to ${clock(d.line.at(-1)[0])}. This is not a straight flyby, so the whole line is compared with each flight's real path, turns included.`
              : `Closest at ${clock(d.closest_s)}. Engine note ${Math.round(d.pitch_hz)} Hz. The shape alone puts it ${metresText(d.distance_range_m[0])} to ${metresText(d.distance_range_m[1])} away.`),
          !x.error && d?.reason && h("p", { className: "why" }, d.reason),
          on && this.ask && h("p", { className: "row" },
            !x.points && act(x.key, "fix", "Adjust this curve", () => this.adjust(x), ""),
            x.points && h("label", { className: "check" }, h("input", { type: "checkbox", checked: x.snap, "data-act": `snap-${x.key}`, onchange: (e) => { this.keep(); x.snap = e.target.checked; this.explain(); this.fit(x); } }), h("span", {}, "Snap to the nearest line")),
            x.points && act(x.key, "point", "Add a point", () => this.addPoint(x)),
            x.was && act(x.key, "back", "Use the engine's curve", () => this.restore(x)),
            x.points && !x.was && act(x.key, "drop", "Remove", () => this.drop(x)))));
    };
    const on = this.items.filter((x) => x.on).length, left = T.dropped;
    this.listBox.replaceChildren(...[
      this.busy && h("p", { className: "hint", role: "status" }, this.busy),
      this.items.length ? h("ul", { className: "curves" }, this.items.map(row))
        : h("p", {}, "No aircraft was found. If you can see a line that steps down in the picture, draw a curve along it."),
      left.length > 0 && h("details", { open: !!this.lost?.open, ontoggle: (e) => { this.lost = e.target; } }, h("summary", {}, `Turned down (${T.dropped_total})`),
        h("ul", { className: "curves" }, left.map((x, i) => h("li", { className: this.picked === `x${i}` ? "on" : "" }, h("div", {},
          act(`x${i}`, "see", `Line at ${clock(x.line[0][0])}`, () => { this.show(4); this.pick(`x${i}`, true); }, "name"), h("p", {}, x.reason),
          this.ask && this.picked === `x${i}` && act(`x${i}`, "use", "Use it anyway", () => { this.keep(); const it = this.add({ points: handles(x.line) }); this.pick(it.key); this.show(LAST); }, "")))),
        T.dropped_total > left.length && h("li", {}, `And ${T.dropped_total - left.length} weaker ones.`)))].filter(Boolean));
    this.lost = this.listBox.querySelector("details");
    if (this.search) {
      const wait = this.busy || this.items.some((x) => x.on && x.busy), changed = this.edited || this.tuned;
      this.why.textContent = this.blocked || (wait ? "Waiting for the curves to be fitted." : !on ? "Choose at least one curve." : on > MAX_PASSES ? `Choose at most ${MAX_PASSES} curves.`
        : !changed ? "Nothing has been changed yet, so a new search would give the same answer." : "The time and place stay the same. The earlier result is kept.");
      this.search.disabled = !!this.blocked || !!wait || !on || on > MAX_PASSES || !changed;
    }
    this.undoButton.hidden = this.drawButton.hidden = !this.ask; this.undoButton.disabled = !this.past.length;
    if (focus) this.panel.querySelector(`[data-act="${CSS.escape(focus)}"]`)?.focus();
  }

  pick(key, look = false) {
    this.picked = key; this.list(); this.explain();
    const line = this.lineOf(key);
    if (look && line) {
      const f = line.map((p) => p[1]), a = line[0][0], b = line.at(-1)[0], m = Math.max(4, (b - a) * 0.12);
      if (this.step < 4) this.show(LAST);
      this.look({ t0: a - m, t1: b + m, lo: Math.min(...f) / 1.35, hi: Math.max(...f) * 1.35 });
    } else this.draw();
  }
  lineOf(key) { return key?.[0] === "x" ? this.trace.dropped[+key.slice(1)]?.line : this.items.find((x) => x.key === key)?.data?.line; }
  addPoint(x) {
    this.keep();
    let k = 1;
    for (let i = 2; i < x.points.length; i++) if (x.points[i][0] - x.points[i - 1][0] > x.points[k][0] - x.points[k - 1][0]) k = i;
    const [a, b] = [x.points[k - 1], x.points[k]];
    x.points.splice(k, 0, [(a[0] + b[0]) / 2, Math.sqrt(a[1] * b[1])]);
    this.fit(x); this.draw(); this.svg.querySelector(`[data-i="${k}"]`)?.focus();
  }

  // ---- steps ----
  show(i) {
    const fresh = this.step !== i || this.show_;
    this.step = i; this.mark();
    this.explain();
    this.draw(fresh);
  }
  explain() {
    const own = this.step === LAST && this.items.find((x) => x.key === this.picked && x.points);
    if (!this.pen) this.say(!own ? STEPS[this.step][2] : own.snap ? "Drag the points, or move them with the arrow keys. The curve goes to the strongest sound near them, so it may not move until you drag close to another line. To draw it exactly yourself, untick Snap to the nearest line."
      : "Drag the points, or move them with the arrow keys. The curve is used just as you draw it. Take care: a curve that misses the sound can give a wrong place that still counts as found. Tick Snap to the nearest line unless you are sure.");
  }
  mark() { this.steps?.querySelectorAll("button").forEach((b, i) => (i === this.step ? b.setAttribute("aria-current", "step") : b.removeAttribute("aria-current"))); }
  startShow() {
    this.playSteps.textContent = "Stop"; this.look(this.full()); this.show(0);
    this.show_ = setInterval(() => { if (this.step === LAST) this.stopShow(); else this.show(this.step + 1); }, 3200);
  }
  stopShow() { clearInterval(this.show_); this.show_ = null; if (this.playSteps) this.playSteps.textContent = "Play the steps"; }
  say(text) { this.caption.replaceChildren(text); }

  // ---- the picture ----
  full() { const p = this.trace.pics.even; return { t0: 0, t1: this.trace.duration_s, lo: Math.max(p.lo, 40), hi: p.hi }; }
  look(v) {
    if (!this.trace) return;
    const F = this.full(), w = Math.min(F.t1, Math.max(2, v.t1 - v.t0)), t0 = Math.max(0, Math.min(F.t1 - w, v.t0));
    const r = Math.min(Math.log(F.hi / F.lo), Math.max(0.08, Math.log(v.hi / v.lo))), lo = Math.max(F.lo, Math.min(F.hi / Math.exp(r), v.lo));
    this.v = { t0, t1: t0 + w, lo, hi: lo * Math.exp(r) };
    this.pan.max = F.t1 - w; this.pan.value = t0; this.pan.style.setProperty("visibility", w < F.t1 - 0.01 ? "visible" : "hidden");
    this.draw();
  }
  zoom(k, x, y) {
    if (!this.v) return;
    const { t0, t1, lo, hi } = this.v, [W, H] = this.size(), u = x === undefined ? 0.5 : (x - LEFT) / (W - LEFT), q = y === undefined ? 0.5 : 1 - y / (H - BOTTOM);
    const t = t0 + (t1 - t0) * u, f = lo * (hi / lo) ** q, w = (t1 - t0) * k, r = Math.log(hi / lo) * k;
    this.look({ t0: t - w * u, t1: t + w * (1 - u), lo: f * Math.exp(-r * q), hi: f * Math.exp(r * (1 - q)) });
  }
  size() { return [this.chart.clientWidth, this.chart.clientHeight]; }
  X(t) { const [W] = this.size(); return LEFT + (t - this.v.t0) / (this.v.t1 - this.v.t0) * (W - LEFT); }
  Y(f) { return (this.size()[1] - BOTTOM) * (1 - Math.log(f / this.v.lo) / Math.log(this.v.hi / this.v.lo)); }
  /** The time and pitch under a point of the chart, inside the recording. */
  spot(x, y) {
    const [W, H] = this.size(), { t0, t1, lo, hi } = this.v, F = this.full(), k = (a, b, c) => Math.max(a, Math.min(b, c));
    return [k(0, F.t1, t0 + (x - LEFT) / (W - LEFT) * (t1 - t0)), k(F.lo, F.hi * 0.999, lo * (hi / lo) ** (1 - y / (H - BOTTOM)))];
  }

  at(t) { this.t = t; if (this.v && this.head) { const x = this.X(t); this.head.setAttribute("d", x >= LEFT ? `M${x} 0V${this.size()[1] - BOTTOM}` : ""); } }

  draw(fresh = false) {
    const [W, H] = this.size(), k = devicePixelRatio || 1, cv = this.canvas;
    if (!W || !H) return;
    cv.width = Math.round(W * k); cv.height = Math.round(H * k);
    const g = cv.getContext("2d");
    g.setTransform(k, 0, 0, k, 0, 0); g.fillStyle = css("--spec-lo"); g.fillRect(0, 0, W, H);
    if (!this.v || !this.trace) return;
    const { t0, t1, lo, hi } = this.v, ht = H - BOTTOM, p = this.trace.pics[STEPS[this.step][1]];
    const S = Math.log(p.hi / p.lo), sx = (t) => (t - p.t0) / (p.t1 - p.t0) * p.w, sy = (f) => Math.log(p.hi / f) / S * p.h;
    g.save(); g.beginPath(); g.rect(LEFT, 0, W - LEFT, ht); g.clip(); g.imageSmoothingQuality = "high";
    g.drawImage(tint(p), sx(t0), sy(hi), sx(t1) - sx(t0), sy(lo) - sy(hi), LEFT, 0, W - LEFT, ht); g.restore();
    g.font = "500 13px Barlow, sans-serif"; g.fillStyle = css("--ink"); g.textBaseline = "middle"; g.textAlign = "right";
    const ticks = hi / lo < 4 ? Array.from({ length: 5 }, (_, i) => Math.round(lo * (hi / lo) ** ((i + 0.5) / 5))) : [50, 100, 200, 400, 800];
    for (const f of ticks) if (this.Y(f) > 9 && this.Y(f) < ht - 6) g.fillText(`${f} Hz`, LEFT - 7, this.Y(f));
    const step = NICE.find((n) => (t1 - t0) / n <= Math.max(3, W / 95)) || 7200;
    g.textAlign = "center";
    for (let t = Math.ceil(t0 / step) * step; t <= t1; t += step) if (this.X(t) < W - 16 && this.X(t) > LEFT + 12) g.fillText(clock(t), this.X(t), ht + BOTTOM / 2 + 1);
    this.lines(fresh);
  }

  legend() {
    this.key.replaceChildren(...(KEY[this.step] || []).filter(([, , when]) => !when || when(this)).map(([cls, text]) => {
      const s = svg("svg", { viewBox: "0 0 30 10", "aria-hidden": "true" }); s.append(svg("path", { d: "M0 5H30", class: cls }));
      return h("li", {}, s, text);
    }));
  }

  lines(fresh) {
    this.legend();
    const held = document.activeElement?.closest?.(".grab")?.dataset, [W, H] = this.size(), T = this.trace, s = this.svg, last = this.step === LAST;
    s.setAttribute("viewBox", `0 0 ${W} ${H}`); s.classList.toggle("fresh", fresh);
    const clip = svg("clipPath", { id: "inside" }); clip.append(svg("rect", { x: LEFT, y: 0, width: Math.max(0, W - LEFT), height: Math.max(0, H - BOTTOM) }));
    const g = svg("g", { "clip-path": "url(#inside)" }), path = (l) => `M${l.map(([t, f]) => `${this.X(t).toFixed(1)} ${this.Y(f).toFixed(1)}`).join("L")}`;
    const line = (l, cls, key) => {
      if (!l || l.length < 2) return;
      const on = key && key === this.picked ? " on" : "";
      if (cls !== "heard") g.append(svg("path", { d: path(l), class: `under${on}`, pathLength: 1 }));
      g.append(svg("path", { d: path(l), class: cls + on, ...(cls === "dropped" ? {} : { pathLength: 1 }) }));
      if (key) g.append(svg("path", { d: path(l), class: "hit", "data-pick": key }));
    };
    if (this.step === 3) T.pieces.forEach((p) => line(p.line, "piece"));
    if (this.step === 4) { T.dropped.forEach((p, i) => line(p.line, "dropped", `x${i}`)); T.passes.forEach((p) => line(p.line, "piece")); }
    if (last) for (const x of this.items) if (x.data && !x.error) { line(x.data.turns ? x.data.line : x.data.fit, x.on ? "fit" : "fit off", x.key); line(x.data.line, "heard"); }
    const own = last && this.items.find((x) => x.key === this.picked && x.points);
    if (own) {
      g.append(svg("path", { d: path(own.points), class: "draft" }));
      own.points.forEach(([t, f], i) => {
        const c = svg("circle", { cx: this.X(t), cy: this.Y(f), r: 7, class: "grab", tabindex: 0, role: "button", "data-i": i, "data-key": own.key,
          "aria-label": `Point ${i + 1} of ${own.points.length}: ${clock(t)}, ${Math.round(f)} Hz. Arrow keys move it, Delete removes it.` });
        g.append(c);
      });
    }
    if (this.pen?.length > 1) g.append(svg("path", { d: path(this.pen), class: "draft" }));
    this.head = svg("path", { class: "head" });
    s.replaceChildren(clip, g, this.head); this.at(this.t);
    if (held) s.querySelector(`.grab[data-i="${held.i}"]`)?.focus();
  }

  // ---- mouse, touch and keys ----
  drawing(on) {
    this.pen = on ? [] : null; this.drawButton.setAttribute("aria-pressed", on); this.chart.classList.toggle("pen", on);
    if (!on) { if (this.trace) this.explain(); return; }
    this.stopShow(); this.show(LAST);
    this.caption.replaceChildren("Drag along the line you see, from where it starts to where it ends. Any overtone will do. ", h("button", { type: "button", onclick: () => this.starter() }, "Place a curve to move instead"));
  }
  /** A flyby shape in the middle of the view, for people who don't drag. */
  starter() {
    const { t0, t1, lo, hi } = this.v, w = t1 - t0, mid = Math.sqrt(lo * hi);
    this.commit(Array.from({ length: HANDLES }, (_, i) => { const u = i / (HANDLES - 1); return [t0 + w * (0.25 + 0.5 * u), mid * (1 - 0.07 * Math.tanh((u - 0.5) * 6))]; }));
    this.svg.querySelector(".grab")?.focus();
  }
  commit(points) { this.drawing(false); this.keep(); const it = this.add({ points }); this.pick(it.key); }

  pointer() {
    const s = this.svg, where = (e) => { const b = s.getBoundingClientRect(); return [e.clientX - b.left, e.clientY - b.top]; };
    let hold = null;
    s.addEventListener("pointerdown", (e) => {
      if (!this.v || e.button) return;
      const [x, y] = where(e), grab = e.target.closest(".grab");
      s.setPointerCapture(e.pointerId);
      if (this.pen) { hold = { pen: true }; this.pen = [this.spot(x, y)]; }
      else if (grab) { this.keep(); hold = { it: this.items.find((i) => i.key === this.picked), i: +grab.dataset.i }; grab.focus(); }
      else hold = { x, y, v: this.v, key: e.target.dataset?.pick, still: true };
    });
    s.addEventListener("pointermove", (e) => {
      if (!hold) return;
      const [x, y] = where(e);
      if (hold.pen) { const p = this.spot(x, y); if (p[0] > this.pen.at(-1)[0] + 0.05) { this.pen.push(p); this.lines(); } }
      else if (hold.it) this.move(hold.it, hold.i, this.spot(x, y));
      else if (!hold.still || Math.hypot(x - hold.x, y - hold.y) > 5) {
        hold.still = false;
        const [W, H] = this.size(), v = hold.v, dt = (x - hold.x) / (W - LEFT) * (v.t1 - v.t0), k = Math.exp((y - hold.y) / (H - BOTTOM) * Math.log(v.hi / v.lo));
        this.look({ t0: v.t0 - dt, t1: v.t1 - dt, lo: v.lo * k, hi: v.hi * k });
      }
    });
    const end = (e) => {
      const was = hold; hold = null;
      if (!was) return;
      if (was.pen) {
        const l = this.pen;
        if (l.length < 2 || l.at(-1)[0] - l[0][0] < 3) { this.pen = []; this.lines(); toast("Draw a longer curve, left to right, over at least 3 seconds"); return; }
        this.commit(handles(l));
      } else if (was.still && e.type === "pointerup") {
        if (was.key) this.pick(was.key); else if (was.x > LEFT) this.dispatchEvent(new CustomEvent("seek", { detail: this.spot(was.x, was.y)[0] }));
      }
    };
    s.addEventListener("pointerup", end); s.addEventListener("pointercancel", end);
    this.chart.addEventListener("wheel", (e) => { if (!this.v) return; e.preventDefault(); const [x, y] = where(e); this.zoom(Math.exp(Math.max(-60, Math.min(60, e.deltaY)) / 240), x, y); }, { passive: false });
    s.addEventListener("keydown", (e) => {
      const grab = e.target.closest(".grab"), it = grab && this.items.find((i) => i.key === this.picked), d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
      if (!it) return;
      const i = +grab.dataset.i, by = e.shiftKey ? 12 : 2;
      if (d) { e.preventDefault(); if (!e.repeat) this.keep(); this.move(it, i, this.spot(this.X(it.points[i][0]) + d[0] * by, this.Y(it.points[i][1]) + d[1] * by)); }
      if ((e.key === "Delete" || e.key === "Backspace") && it.points.length > 3) { e.preventDefault(); this.keep(); it.points.splice(i, 1); this.moved(it); this.svg.querySelector(`[data-i="${Math.min(i, it.points.length - 1)}"]`)?.focus(); }
    });
  }
  /** Points stay in time order, so the curve can't double back. */
  move(it, i, [t, f]) {
    const P = it.points, a = i ? P[i - 1][0] + 0.1 : 0, b = i < P.length - 1 ? P[i + 1][0] - 0.1 : this.trace.duration_s;
    P[i] = [Math.max(a, Math.min(b, t)), f];
    this.moved(it);
  }
}
