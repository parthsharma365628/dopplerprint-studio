// "Several recordings": files or a whole folder, each checked for a plane and a start time, then searched one after another. Each is a search of its own.
import { h, save, toast } from "./dom.js";
import * as api from "./api.js";
import { startField } from "./start.js";
import { fillZones, toIso, isoAt, dayFirst } from "./when.js";
import { checked, guessStart, wallIso, clockAt } from "./look.js";
import { placed } from "./place.js";
import { covered } from "./map.js";
import { statusOf, spotOf } from "./library.js";
import { STATUS, coordText, metresText, sentence } from "./explain.js";
import { soundFiles } from "./files.js";

/** Most rows in the table. */
const MOST = 100;
const KEY = "dopplerprint-several";
const kept = () => { try { const v = JSON.parse(localStorage.getItem(KEY)); return Array.isArray(v) ? v.filter((x) => typeof x === "string") : []; } catch { return []; } };
const keep = (ids) => { try { localStorage.setItem(KEY, JSON.stringify(ids)); } catch { /* private window: the table lasts until the page closes */ } };
const nth = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** What the first check says, in a few words, and whether a search is worth it. */
function short({ verdict, passes_s, why }) {
  if (verdict === "usable") return [`Yes, at ${new Intl.ListFormat("en").format(passes_s.map(clockAt))}`, true];
  return [verdict === "nothing" && why ? `Probably not. ${why}` : "Probably not", false];
}

/** A cell for a spreadsheet. One that starts like a formula gets an apostrophe, so that a file's name can't run as one. */
const cell = (v) => `"${String(typeof v === "string" && /^[=+\-@\t\r]/.test(v) ? `'${v}` : v ?? "").replaceAll('"', '""')}"`;

export class Several {
  constructor() {
    Object.assign(this, { rows: [], n: 0, engine: null, checking: false, sending: false, halt: false, ready: false, left: "" });
    const opt = (rows, sel) => rows.map(([v, t]) => new Option(t, v, v === sel, v === sel)), fresh = () => this.draw();
    const pick = (props) => h("input", { type: "file", multiple: true, className: "sr", onchange: (e) => { const f = [...e.target.files]; e.target.value = ""; this.add(f); }, ...props });
    this.near = h("input", { id: "several-near", autocomplete: "off", placeholder: "Livermore, CA, or 37.69, -121.81", oninput: fresh });
    this.radius = h("select", { id: "several-radius" }, opt([["2", ""], ["5", ""], ["", ""], ["25", ""], ["50", ""]], ""));
    this.tz = h("select", { id: "several-tz", onchange: () => this.rezone() });
    fillZones(this.tz);
    this.tol = h("select", { id: "several-tol", onchange: fresh }, opt([["10", "10 seconds"], ["30", "30 seconds"], ["60", "1 minute"], ["120", "2 minutes"], ["300", "5 minutes"], ["900", "15 minutes"], ["3600", "1 hour"]], "120"));
    this.say = h("p", { id: "several-say", role: "status" });
    this.go = h("button", { type: "button", id: "several-go", className: "primary", onclick: () => this.send() });
    this.stop = h("button", { type: "button", id: "several-stop", onclick: () => this.rest() }, "Don't search the rest");
    this.table = h("button", { type: "button", id: "several-csv", onclick: () => this.csv() }, "Save the table");
    this.clear = h("button", { type: "button", id: "several-clear", className: "plain", onclick: () => { this.rows = this.rows.filter((r) => r.state !== "done"); this.note(); this.list(); } }, "Clear finished ones");
    this.body = h("tbody");
    this.sheet = h("div", { className: "several-table" }, h("table", {}, h("thead", {}, h("tr", {}, ["Recording", "Plane heard?", "Start", "Place", "Result"].map((t) => h("th", { scope: "col" }, t)))), this.body));
    const folder = pick({ id: "several-folder", webkitdirectory: true });
    this.form = h("div", { className: "several-form" },
      h("div", {}, h("label", { className: "drop", htmlFor: "several-files" }, h("strong", {}, "Drop recordings or a folder here, or choose files"), h("span", {}, "WAV, MP3, FLAC, OGG or M4A")), pick({ id: "several-files", accept: "audio/*,.wav,.mp3,.flac,.ogg,.oga,.opus,.m4a,.aac,.mp4,.mov,.webm,.caf,.aif,.aiff" }),
        h("p", {}, h("button", { type: "button", onclick: () => folder.click() }, "Choose a folder"), folder)),
      h("fieldset", {}, h("legend", {}, "For every recording"),
        h("label", {}, "Place or coordinates", this.near), h("label", {}, "Search within", this.radius), h("label", {}, "Time zone where they were recorded", this.tz), h("label", {}, "Give or take", this.tol),
        h("p", { className: "hint" }, "A place filled in for one recording in the table counts instead of this one.")));
    this.none = h("p", { className: "note", hidden: true }, "This page has no engine behind it, so it can't locate recordings.");
    this.el = h("div", { className: "sheet several" }, h("h1", {}, "Several recordings"),
      h("p", {}, "Add recordings from any place and day. Each is checked for a usable plane, then they are searched one after another. Every recording gets a result of its own."),
      this.none, this.form, this.sheet, this.say, h("p", { className: "row" }, this.go, this.stop, this.table, this.clear),
      h("p", { className: "hint" }, "The recordings stay on this computer. Each new place or day downloads flight data, 0.1 to 0.6 GB for most places. Every recording is judged alone, so in a long list it is likelier that one of the answers is wrong. Only locate recordings that are yours or that you have permission to use."));
    addEventListener("beforeunload", (e) => { if (this.sending) e.preventDefault(); });
  }

  /** Called each time the page is opened. `stale()` is whether it was left again. */
  async mounted(engine, stale) {
    this.engine = engine; this.none.hidden = !!engine; this.form.hidden = !engine;
    if (!this.ready) { this.ready = true; if (engine) for (const id of kept()) this.rows.push(this.row({ id, state: "queued", name: "" })); }
    this.units(); this.list();
    while (!stale() && engine) {
      if (this.rows.some((r) => r.id && r.state !== "done")) await this.follow();
      await sleep(this.rows.some((r) => r.id && r.state !== "done") ? 2500 : 500);
    }
  }

  /** The distances in the units chosen in Settings. The values stay kilometres. */
  units() { for (const o of this.radius.options) o.textContent = o.value ? metresText(+o.value * 1000) : `${metresText(10000)}, the usual choice`; }

  /** One line of the table. It is built once, so that typing in it isn't disturbed. */
  row({ file = null, name, id = null, state }) {
    const r = { key: ++this.n, file, name, id, state, job: null, meta: null, put: null, wrong: "", now: "", on: true, stop: new AbortController() };
    const said = () => this.draw();
    r.tick = h("input", { type: "checkbox", checked: true, "aria-label": `Search ${name}`, onchange: (e) => { r.on = e.target.checked; said(); } });
    r.title = h("span", { className: "name" }, name); r.heard = h("span", { role: "status" });
    r.start = startField(said, `-${r.key}`, name); r.from = h("small", {});
    r.near = h("input", { autocomplete: "off", "aria-label": `Place of ${name}, if not the one above`, oninput: said }); r.where = h("small", {});
    r.out = h("div", { className: "out" });
    r.drop = h("button", { type: "button", className: "plain", "aria-label": `Take ${name} off the list`, onclick: () => { r.stop.abort(); r.gone = true; this.rows = this.rows.filter((x) => x !== r); this.note(); this.list(); } }, "Remove");
    const td = (label, ...kids) => h("td", { "data-label": label }, h("div", {}, kids));
    r.el = h("tr", {}, h("th", { scope: "row" }, h("div", {}, r.tick, r.title)), td("Plane heard?", r.heard), td("Start", r.start, r.from), td("Place", r.near, r.where), td("Result", r.out, r.drop));
    return r;
  }

  add(files) {
    if (!this.engine) return;
    const { sounds, others } = soundFiles(files), room = Math.max(0, MOST - this.rows.length);
    const known = (f) => this.rows.some(({ file: x }) => x && x.name === f.name && x.size === f.size && x.lastModified === f.lastModified);
    const news = sounds.filter((f) => !known(f)), big = news.filter((f) => f.size > this.engine.max_upload_bytes), fit = news.filter((f) => !big.includes(f));
    for (const f of fit.slice(0, room)) this.rows.push(this.row({ file: f, name: f.name, state: "checking" }));
    this.left = [others && `${nth(others, "file")} left out because ${others === 1 ? "it isn't" : "they aren't"} sound.`, sounds.length > news.length && `${nth(sounds.length - news.length, "file")} already in the table.`,
      big.length && `Too big to send: ${big.map((f) => f.name).join(", ")}.`, fit.length > room && `The table holds ${MOST} recordings, so ${fit.length - room} didn't fit.`].filter(Boolean).join(" ");
    this.list(); this.check();
  }

  /** Listens to the new files one at a time, as the engine does. */
  async check() {
    if (this.checking) return;
    this.checking = true;
    for (let r; (r = this.rows.find((x) => x.state === "checking"));) {
      r.now = "Checking…"; this.draw();
      const a = await checked(r.file, { signal: r.stop.signal, page: "several", waiting: () => { r.now = "Waiting for other recordings to be checked…"; this.draw(); } });
      if (r.gone) continue;
      r.state = "ready"; r.now = "";
      if (a?.heard) { const [text, good] = short(a.heard); r.verdict = text; r.on = good; } else { r.verdict = `Couldn't be checked. ${a?.error || "The engine didn't answer."}`; r.on = !a?.error; }
      r.tick.checked = r.on; r.none = !a?.saved && !a?.error;
      if (a?.saved) { r.meta = { ...a.saved, ms: a.saved.wall ? Date.parse(`${a.saved.wall}Z`) : a.saved.t * 1000, length: a.heard?.duration_s ?? null }; if (!r.start.value && !r.start.typing) this.fill(r); }
      this.draw();
    }
    this.checking = false;
  }

  /** Puts the metadata's time into a row, as the form for one recording does. */
  fill(r) {
    const g = guessStart(r.meta), tz = this.tz.value;
    r.start.value = r.meta.wall ? wallIso(g.ms) : isoAt(g.ms, tz).slice(0, 19);
    r.put = { value: r.start.value, ms: r.meta.wall ? null : g.ms, need: g.need };
  }
  /** A known moment shows differently in another zone and doesn't move. A time someone typed, or one without a zone, stays as it is. */
  rezone() { for (const r of this.rows) if (r.file && r.state === "ready" && r.put?.ms && r.start.value === r.put.value) this.fill(r); this.draw(); }

  /** The form a row is sent with. */
  values(r) {
    const own = r.put && r.start.value === r.put.value, tol = +this.tol.value;
    return { start: own && r.put.ms ? isoAt(r.put.ms, this.tz.value) : toIso(r.start.value, this.tz.value), tolerance_s: own ? Math.max(tol, r.put.need) : tol,
      near: r.near.value.trim() || this.near.value.trim() || null, radius_km: this.radius.value ? +this.radius.value : null };
  }
  /** What keeps a row from being searched: [about the start, about the place]. */
  missing(r) {
    const near = r.near.value.trim() || this.near.value.trim(), p = placed(near);
    return [r.start.problem(false) || (!r.start.value ? "Fill in when it started." : ""), !near ? "Fill in a place, here or above." : p && !covered(p.at) ? "Outside the 48 connected US states." : ""];
  }
  sendable() { return this.rows.filter((r) => r.on && r.state === "ready" && !this.missing(r).some(Boolean)); }

  async send() {
    if (this.sending) return;
    this.sending = true; this.halt = false; this.left = "";
    // What the form says now counts for all of them, whatever is changed while they are sent.
    const todo = this.sendable().map((r) => [r, this.values(r)]);
    for (const [r] of todo) { r.state = "waiting"; r.wrong = ""; }
    this.draw();
    for (const [r, form] of todo) {
      if (this.halt) { r.state = "ready"; continue; }
      r.state = "sending"; this.draw();
      try {
        const job = await api.upload(r.file, form, (k) => { r.now = `Copying, ${Math.round(k * 100)}%`; this.draw(); });
        Object.assign(r, { id: job.id, job, state: job.state, now: "" }); this.note();
      } catch (e) {
        Object.assign(r, { state: "ready", now: "", wrong: e.message });
        // No engine or no disk space: the others would fail the same way.
        if (!e.status || e.status === 507) { this.halt = true; this.left = `${e.message} The rest weren't sent.`; }
      }
      this.draw();
    }
    this.sending = false; this.draw();
  }

  /** Takes back what hasn't begun. The search under way goes on. */
  async rest() {
    this.halt = true; this.stop.disabled = true;
    try {
      // One that is being sent right now is in the queue a moment later.
      while (this.sending) await sleep(100);
      await this.follow();
      for (const r of this.rows.filter((x) => x.state === "queued").reverse()) {
        try { await api.remove(r.id); } catch (e) { if (e.status !== 404) throw e; }
        // After a reload the file itself isn't at hand any more, only the copy that was just deleted.
        if (r.file) Object.assign(r, { id: null, job: null, state: "ready" }); else this.rows = this.rows.filter((x) => x !== r);
      }
    } catch (e) { toast(e.message); }
    this.stop.disabled = false; this.note(); this.list();
  }

  /** Asks how the searches are doing. */
  async follow() {
    let list; try { list = (await api.jobs()).jobs; this.lost = ""; } catch (e) { this.lost = e.message; this.draw(); return; }
    // Taken back while an answer was on its way, a row has no id any more or another one.
    for (const [r, id] of this.rows.filter((x) => x.id && x.state !== "done").map((x) => [x, x.id])) {
      if (r.id !== id) continue;
      let j = list.find((x) => x.id === id);
      if (!j || j.state === "running") {
        try { j = await api.getJob(id); } catch (e) { if (e.status === 404 && r.id === id) { r.id = null; this.rows = this.rows.filter((x) => x !== r); this.list(); } continue; }
      }
      if (r.id !== id) continue;
      Object.assign(r, { job: j, state: j.state, now: j.state === "running" ? sentence(j.events?.at(-1)?.message || "Starting") : "" });
      if (!r.name) { r.name = j.file_name; r.drop.setAttribute("aria-label", `Take ${r.name} off the list`); }
    }
    this.note(); this.draw();
  }
  note() { keep(this.rows.filter((r) => r.id).map((r) => r.id)); }

  list() { this.body.replaceChildren(...this.rows.map((r) => r.el)); this.draw(); }

  draw() {
    for (const r of this.rows) this.line(r);
    const n = this.rows.length, count = (f) => this.rows.filter(f).length, todo = this.sendable().length, checking = count((r) => r.state === "checking"), lacking = count((r) => r.on && r.state === "ready") - todo;
    const going = count((r) => ["queued", "running", "waiting", "sending"].includes(r.state)), done = this.rows.filter((r) => r.state === "done"), found = done.filter((r) => statusOf(r.job) === "found").length;
    this.sheet.hidden = !n; this.go.hidden = !this.engine || (!todo && going > 0); this.go.disabled = !todo || this.sending;
    this.go.textContent = todo ? `Search ${nth(todo, "recording")}` : "Search";
    this.stop.hidden = !this.rows.some((r) => r.state === "queued" || r.state === "waiting"); this.table.hidden = this.clear.hidden = !done.length;
    const text = [this.lost, this.left, checking && `Checking ${nth(checking, "recording")}.`, lacking && `${nth(lacking, "recording")} still ${lacking === 1 ? "needs" : "need"} a start time or a place.`,
      this.sending && "Keep this page open until all are copied to the engine.", (going > 0 || done.length > 0) && `${done.length} of ${going + done.length} searched, ${found} located.`,
      going > 0 && !this.sending && "You can close this page. The searches carry on, and the results are also under My recordings."].filter(Boolean).join(" ");
    if (this.say.textContent !== text) this.say.textContent = text;
  }

  line(r) {
    const open = r.state === "ready" || r.state === "checking", put = (el, t) => { if (el.textContent !== t) el.textContent = t; };
    r.tick.hidden = !open; r.start.hidden = r.near.hidden = !open; r.drop.hidden = !(open || r.state === "done");
    put(r.heard, r.state === "checking" ? r.now || "Waiting to be checked" : r.verdict || "");
    if (open) {
      const [start, place] = r.state === "ready" ? this.missing(r) : ["", ""], own = r.put && r.start.value === r.put.value, form = this.values(r);
      if (r.title.firstElementChild || r.title.textContent !== r.name) r.title.textContent = r.name;
      r.shown = null; put(r.from, start && !r.start.typing ? `${r.none && !r.start.value ? "Not in the file. " : ""}${start}` : own ? `From the metadata, give or take ${form.tolerance_s < 60 ? nth(form.tolerance_s, "second") : nth(Math.round(form.tolerance_s / 60), "minute")}` : "");
      r.from.className = start && r.on && !r.start.typing ? "error" : "";
      r.near.placeholder = this.near.value.trim() || "Place"; put(r.where, r.on ? place : ""); r.where.className = "error";
      r.out.replaceChildren(...(r.wrong ? [h("span", { className: "error" }, r.wrong)] : []));
      return;
    }
    const f = r.job?.form;
    put(r.from, f?.start ? dayFirst(f.start) : ""); put(r.where, f?.near || ""); r.from.className = r.where.className = "";
    // Written again only when it changes, so that a link keeps the focus.
    const state = JSON.stringify([r.state, r.now, r.name, r.job?.outcome]); if (r.shown === state) return;
    r.shown = state;
    if (r.id && r.name) r.title.replaceChildren(h("a", { href: `#job-${r.id}` }, r.name)); else put(r.title, r.name);
    const s = r.job ? statusOf(r.job) : "queued", at = r.job && spotOf(r.job), sum = r.job?.outcome?.summary, planes = [...new Set((sum?.aircraft || []).map((a) => a.label).filter(Boolean))];
    r.out.replaceChildren(h("em", { className: `tag ${s}` }, r.state === "sending" ? "Copying" : STATUS[s] || s, at && sum.confidence ? `, ${sum.confidence} confidence` : ""),
      ...(at ? [h("a", { href: `#job-${r.id}` }, coordText(at[1], at[0]))] : []), ...(at && planes.length ? [h("small", {}, `Heard ${planes.join(", ")}`)] : []), ...(r.now ? [h("small", {}, r.now)] : []),
      ...(r.state === "done" && !at ? [h("a", { href: `#job-${r.id}` }, s === "needs_input" ? "Fill in the details" : "See why")] : []));
  }

  /** The finished rows for a spreadsheet. Only a located recording gets coordinates. */
  csv() {
    const rows = this.rows.filter((r) => r.state === "done").map(({ job: j }) => {
      const at = spotOf(j), sum = j.outcome?.summary;
      return [j.file_name, STATUS[statusOf(j)] || statusOf(j), at ? at[1] : "", at ? at[0] : "", (at && sum.confidence) || "", at ? [...new Set((sum.aircraft || []).map((a) => a.label).filter(Boolean))].join(" ") : "", j.form.start || "", j.form.near || "", j.outcome?.message || ""];
    });
    save("recordings.csv", `\ufeff${[["Recording", "Result", "Latitude", "Longitude", "Confidence", "Aircraft", "Start given", "Place given", "Message"], ...rows].map((r) => r.map(cell).join(",")).join("\r\n")}\r\n`, "text/csv;charset=utf-8");
  }
}
