// What is told about a file as soon as it is chosen: whether a plane that can place it is heard, and the start time in its metadata.
import { h } from "./dom.js";
import { look } from "./api.js";
import { stamp, isoAt } from "./when.js";
import { ANY_TIME } from "./scope.js";
import { NOISY } from "./explain.js";

const pad = (n) => String(n).padStart(2, "0");
export const clockAt = (t) => `${Math.floor(t / 60)}:${pad(Math.floor(t % 60))}`;
export const wallIso = (ms) => new Date(ms).toISOString().slice(0, 19);
/** Seconds a clock may be out when nothing better is known, the form's usual "give or take". */
const USUAL = 120;
/** Seconds to wait before asking again while the engine checks as many recordings as it can. */
const BUSY_S = [1, 2, 4, 8, 15];
/** Answers of the engine itself, which say what is wrong. */
const SAID = [400, 413, 415, 422, 500, 503, 507];

/** What the engine says about a file, asked again while it is busy with others: the answer, {error} with what is wrong, or null without an engine. */
export async function checked(file, { signal, page, waiting }) {
  for (const wait of [...BUSY_S, null]) {
    let r; try { r = await look(file, signal, page); } catch (e) { r = SAID.includes(e.status) ? { error: e.message, busy: e.status === 503 } : null; }
    if (!r?.busy || !wait || signal.aborted) return r;
    waiting();
    await new Promise((done) => { setTimeout(done, wait * 1000); signal.addEventListener("abort", done, { once: true }); });
    if (signal.aborted) return null;
  }
}

/** The start a metadata time stands for, and the seconds of "give or take" that needs. Devices write when a recording started or when it stopped, so unless `which` or the device says, the middle is taken with room for both. */
export function guessStart({ ms, length, is_start }, which = is_start ? "start" : null) {
  const back = which === "start" ? 0 : which === "end" ? length : (length || 0) / 2;
  return { ms: Math.round(ms / 1000 - back) * 1000, need: which ? USUAL : length ? Math.ceil((length / 2 + USUAL - 3) / 60) * 60 : 900 };
}

/** The verdict in words: [lead, rest]. */
export function verdict({ verdict: v, passes_s: p, noisy, why }) {
  if (v === "usable") return ["This recording looks usable.", `Something that sounds like a propeller plane or helicopter goes by at ${new Intl.ListFormat("en").format(p.map(clockAt))}. ${p.length > 1 ? "" : "With only one, fill in a rough place below: a search of the whole country needs two. "}${noisy ? `${NOISY} ` : ""}This is a quick check, not a promise of an answer.`];
  if (v === "doubtful") return ["This recording probably won't work.", "Some sounds fall in pitch, but not the way a propeller plane or helicopter does as it goes by. You can still try."];
  return ["This recording probably won't work.", `${why} You can still try.`];
}

export class Look {
  /** `form()` is the element holding the fields, `change()` is called after the fields were filled in. */
  constructor(form, change) {
    Object.assign(this, { form, change, file: null, meta: null, none: false, put: null, known: null, lasting: null, asking: null });
    this.heard = h("p", { id: "heard", className: "note", role: "status", hidden: true });
    this.time = h("div", { id: "from-file", className: "note", role: "status", hidden: true });
  }
  $(id) { return this.form().querySelector(`#${id}`); }

  /** Forgets the last file, and takes back a time that came from it and wasn't changed. */
  clear() {
    this.asking?.abort(); this.asking = null;
    if (this.put && this.kept()) { this.$("start").value = ""; if (this.$("tol").value === this.put.tol) this.$("tol").value = this.put.before; }
    Object.assign(this, { file: null, meta: null, none: false, put: null, known: null, lasting: null, shown: "" });
    this.heard.hidden = this.time.hidden = true;
  }

  /** `current()` is whether the file is still the one to be sent, `recorded()` whether it was made on this page, with a start time from the clock. */
  async check(file, current, recorded) {
    this.clear(); this.file = file;
    this.heard.hidden = false; this.heard.replaceChildren("Checking whether a usable plane can be heard…");
    // Without an engine behind the page there is nothing to say.
    const r = await checked(file, { signal: (this.asking = new AbortController()).signal, waiting: () => { if (this.file === file && current()) this.heard.replaceChildren("Waiting for other recordings to be checked…"); } });
    if (this.file !== file || !current()) return;
    this.heard.hidden = !r?.heard && !r?.error;
    if (r?.heard) { const [lead, rest] = verdict(r.heard); this.heard.replaceChildren(h("strong", {}, lead), ` ${rest}`); }
    else if (r?.error) this.heard.replaceChildren(h("strong", {}, "This recording couldn't be checked."), ` ${r.error}`);
    if (!r || recorded()) return;
    this.none = !r.saved && !r.error; this.meta = r.saved && { ...r.saved, ms: r.saved.wall ? Date.parse(`${r.saved.wall}Z`) : r.saved.t * 1000, length: r.heard?.duration_s ?? this.lasting };
    const untouched = !this.$("day").value && !this.$("clock").value && this.$("days").value === "1" && +this.$("tol").value !== ANY_TIME;
    if (this.meta && untouched) this.fill(); else this.change();
  }

  /** Puts the metadata's time into the fields, as the device wrote it or as the person says (`which`). */
  fill(which = this.meta.is_start ? "start" : null) {
    const { wall } = this.meta, { ms: start, need } = guessStart(this.meta, which), tol = this.$("tol"), before = this.put?.before ?? tol.value;
    if (wall) { this.$("start").value = wallIso(start); this.known = null; } else this.moment(start);
    const wide = Math.max(need, +before);
    if (![...tol.options].some((o) => +o.value === wide)) tol.insertBefore(new Option(`${wide / 60} minutes`, wide), [...tol.options].find((o) => +o.value > wide) || null);
    tol.value = String(wide);
    this.put = { start: this.$("start").value, tz: wall ? null : this.$("tz").value, before, tol: tol.value, which };
    this.change();
  }
  /** The moment is known, so another time zone shows it differently and doesn't move it. */
  rezone() {
    if (!this.put?.tz || this.$("start").value !== this.put.start) return;
    this.moment(this.known.ms);
    Object.assign(this.put, { start: this.known.start, tz: this.known.tz });
  }
  /** Puts a known moment into the start fields, in the zone chosen there. */
  moment(ms) {
    const tz = this.$("tz").value;
    this.$("start").value = isoAt(ms, tz).slice(0, 19);
    this.known = { ms, tz, start: this.$("start").value };
  }
  /** The start to send while a known moment stands in the fields, else null. */
  iso() { const k = this.known; return k && this.$("start").value === k.start && this.$("tz").value === k.tz ? isoAt(k.ms, k.tz) : null; }
  /** The length the browser found, for when the engine couldn't say. */
  lasts(seconds) {
    this.lasting = seconds;
    if (!this.meta || this.meta.length) return;
    this.meta.length = seconds; this.shown = "";
    if (this.put && !this.put.which && this.kept()) this.fill(); else this.refresh();
  }
  /** Whether the time filled in is still there. Choosing a zone for a time that had none doesn't change it. */
  kept() { return this.$("start").value === this.put.start && (this.put.tz === null || this.$("tz").value === this.put.tz); }

  /** Says where the time comes from. Called whenever a field changes. */
  refresh() {
    this.time.hidden = !this.meta; if (!this.meta) return;
    const kept = !!this.put && this.kept(), state = `${kept} ${this.put?.which}`; if (state === this.shown) return;
    this.shown = state;
    const { wall, ms, length } = this.meta, day = wall && wallIso(ms), said = wall ? `${day.slice(8, 10)}/${day.slice(5, 7)}/${day.slice(2, 4)}, ${day.slice(11)}` : `${stamp(ms)}:${pad(new Date(ms).getSeconds())} your time`;
    const press = (id, text, which) => h("button", { type: "button", id, onclick: () => this.fill(which) }, text);
    if (!kept) { this.time.replaceChildren(h("p", {}, `The audio's metadata says ${said}. `, press("use-file-time", "Use that time"))); return; }
    this.time.replaceChildren(h("p", {}, h("strong", {}, "Filled in from the audio's metadata."), " You can change it.", wall ? " The metadata has no time zone, so check the one below." : ""),
      this.put.which ? "" : h("p", {}, `It says ${said}. That can be when the recording started or when it stopped, ${length ? "so the middle is filled in and “Give or take” covers both." : "and the length of this file isn't known. If it stopped then, set the start earlier by its length."} A file that was edited or converted may carry the time of that instead.`),
      this.put.which && this.meta.is_start ? "" : h("p", { className: "row" }, press("file-start", "It started then", "start"), length ? press("file-end", "It stopped then", "end") : ""));
  }
}
