// "Locate a recording": file, time, place. The same form answers a needs-details result.
import { h, $ } from "./dom.js";
import { fillZones, fromIso, utcText, stamp, dayFirst } from "./when.js";
import { startField } from "./start.js";
import { covered } from "./map.js";
import { metresText } from "./explain.js";
import { placed } from "./place.js";
import { phone } from "./phone.js";
import { recorder } from "./record.js";
import { sendLog } from "./api.js";
import { coming } from "./coming.js";
import { Scope, ANY_TIME } from "./scope.js";
import { Look } from "./look.js";
import { isVideo, soundOnly } from "./video.js";

const size = (b) => (b >= 999.95e6 ? `${(b / 1e9).toFixed(1)} GB` : b > 999e3 ? `${(b / 1e6).toFixed(1)} MB` : `${Math.ceil(b / 1e3)} kB`);

/** The circle a search covers, `{center, km}`, by the engine's rules (`area` and `around` in dp-core). Null for a name, or when the engine will turn the place down. */
export function searched({ near, claim, radius_km }) {
  const p = placed(near || claim);
  if (!p || !covered(p.at) || (!near && p.km !== null && !(p.km > 0 && p.km <= 600))) return null;
  const km = radius_km || (near ? p.km ?? 10 : Math.min(50, Math.max(p.km ?? 0, 10)));
  return km > 0 && km <= 50 ? { center: p.at, km } : null;
}

export class LocateForm extends EventTarget {
  constructor() {
    super();
    Object.assign(this, { file: null, reuse: null, fresh: true, maxUpload: Infinity, logs: [] });
    const opt = (rows, sel) => rows.map(([v, t]) => new Option(t, v, v === sel, v === sel));
    const change = () => { this.hints(); this.area(); };
    this.scope = new Scope(() => this.values(), change);
    this.phone = phone();
    this.look = new Look(() => this.el, () => { this.saved(this.length); if (this.el.isConnected) this.hints(); });
    this.el = h("form", { noValidate: true, onsubmit: (e) => { e.preventDefault(); this.submit(); } },
      h("h1", {}, "Locate a recording"),
      h("p", {}, "You need a clip with a propeller plane or helicopter passing by, and a rough idea of when and where it was made. Coverage is the 48 connected US states for now."),
      h("p", { id: "to-several" }, h("a", { href: "#several" }, "Have several recordings? Search them one after another")),
      h("fieldset", { id: "f-file" }, h("legend", {}, "Your recording"),
        h("label", { className: "drop", htmlFor: "file" }, h("strong", { id: "file-name" }, "Drop a file here, or choose one"), h("span", { id: "file-note" }, "WAV, MP3, FLAC, OGG or M4A, or a video from a phone")),
        h("input", { id: "file", type: "file", multiple: true, className: "sr", accept: "audio/*,video/*,.wav,.mp3,.flac,.ogg,.oga,.opus,.m4a,.aac,.mp4,.mov,.m4v,.3gp,.webm,.mkv,.caf,.aif,.aiff", onchange: (e) => { const f = [...e.target.files]; if (f.length > 1) { e.target.value = ""; this.dispatchEvent(new CustomEvent("several", { detail: f })); } else this.choose(f[0]); } }),
        h("div", { id: "with-picture", className: "note", role: "alert", hidden: true }), this.look.heard,
        recorder((r) => this.recorded(r)), this.phone.el,
        // Looking goes on while another page is open, when the form isn't in the document.
        coming(() => this.el.querySelector("#near").value.trim() || null, () => this.making(this.fresh)),
        h("label", { className: "check", id: "spot-row", hidden: true }, h("input", { type: "checkbox", id: "spot-on", onchange: (e) => this.remember(e.target.checked) }), h("span", {}, "Remember where I am, to check the answer", h("small", { id: "spot-note" }, "Kept in this browser only. The search doesn't get it."))),
        h("div", { id: "part-row", hidden: true }, h("label", { className: "check" }, h("input", { type: "checkbox", id: "part-on", onchange: (e) => this.part(e.target.checked ? "ask" : null) }), h("span", {}, "Use only part of it", h("small", { id: "part-note" }, "To leave out long stretches with no plane, or with other loud sounds."))),
          h("p", { className: "row", id: "part-set", hidden: true }, ["Start", "End"].map((t, i) => h("button", { type: "button", onclick: () => this.dispatchEvent(new CustomEvent("partedge", { detail: i })) }, `${t} at the playhead`)))),
        h("label", { className: "check", id: "keep-row", hidden: true }, h("input", { type: "checkbox", id: "keep-curves", checked: true }), h("span", {}, "Keep my curves and settings", h("small", {}, "Untick to let the engine find the curves again."))),
        h("label", { className: "check", id: "also-row", hidden: true }, h("input", { type: "checkbox", id: "keep-also", checked: true }), h("span", {}, "Search it together with the other recordings again", h("small", { id: "also-names" })))),
      h("fieldset", { id: "f-start" }, h("legend", {}, "When did it start?"),
        startField(change),
        this.look.time,
        h("label", {}, "Time zone where it was recorded", h("select", { id: "tz", onchange: () => { this.look.rezone(); change(); } })),
        this.scope.date,
        h("label", {}, "Give or take", h("select", { id: "tol", onchange: change }, opt([["10", "10 seconds"], ["30", "30 seconds"], ["60", "1 minute"], ["120", "2 minutes"], ["300", "5 minutes"], ["900", "15 minutes"], ["3600", "1 hour"], ["10800", "3 hours"], [String(ANY_TIME), "Any time of day"]], "120"))),
        h("p", { id: "saved-time", hidden: true }),
        h("p", { className: "hint", id: "start-hint" }), this.scope.el),
      h("fieldset", { id: "f-near" }, h("legend", {}, "Roughly where?"),
        h("label", {}, "Place or coordinates", h("input", { id: "near", autocomplete: "off", placeholder: "Livermore, CA, or 37.69, -121.81", oninput: change, onblur: change })),
        h("p", { className: "row" },
          h("button", { type: "button", id: "pick", onclick: () => this.dispatchEvent(new Event("pickarea")) }, "Click it on the map"),
          h("button", { type: "button", id: "here", onclick: () => this.here() }, "Use my location")),
        h("label", {}, "Search within", h("select", { id: "radius", onchange: change }, opt([["2", "2 km"], ["5", "5 km"], ["", "10 km, the usual choice"], ["25", "25 km"], ["50", "50 km"]], ""))),
        h("p", { className: "hint", id: "near-hint" })),
      h("div", { id: "more" }, h("h2", {}, "More options"),
      h("details", { id: "f-claim" }, h("summary", {}, "Check a claimed place", h("small", {}, "Does it fit where someone says it was made?")),
        h("label", {}, "Claimed place or coordinates", h("input", { id: "claim", autocomplete: "off", placeholder: "Livermore, CA, or 37.69, -121.81", oninput: change, onblur: change })),
        h("p", { className: "hint", id: "claim-hint" })),
      h("details", { id: "f-more" }, h("summary", {}, "Flight data", h("small", {}, "Where flights come from, or a log of your own")),
        h("label", {}, "Flight data", h("select", { id: "flights", onchange: change }, opt([["", "Automatic, the usual choice"], ["area", "Only flights near the place"], ["day", "Every flight that day"]], ""))),
        h("p", { className: "hint", id: "flights-hint" }),
        h("label", {}, "Your own flight log", h("input", { id: "log", type: "file", multiple: true, accept: ".gpx,.kml,.csv,.json,.gz", onchange: (e) => this.addLogs([...e.target.files]) })),
        h("ul", { id: "logs", className: "logs" }),
        h("p", { className: "hint", id: "log-hint", role: "status" })),
      h("details", { id: "f-engine" }, h("summary", {}, "Engine", h("small", {}, "Two ways to match sound to flights")),
        h("label", {}, "Engine", h("select", { id: "method", onchange: change }, opt([["", "Standard, the usual choice"], ["geodoppler", "Geodoppler method"]], ""))),
        h("p", { className: "hint", id: "method-hint" }))),
      h("div", { id: "send" }, h("p", { id: "form-error", className: "error", role: "alert" }),
      h("p", { className: "row" }, h("button", { id: "submit", className: "primary" }, "Locate"), h("progress", { id: "upload", max: 1, value: 0, hidden: true, "aria-label": "Upload" }))),
      h("p", { className: "hint" }, "The recording stays on this computer. It downloads the public flight data the search needs and keeps it. Only locate recordings that are yours or that you have permission to use."));
    this.ready = false;
  }

  /** The distances in the units chosen in Settings. The values stay kilometres. */
  units() {
    if (!this.el.isConnected) return;
    for (const o of $("radius").options) o.textContent = o.value ? metresText(+o.value * 1000) : `${metresText(10000)}, the usual choice`;
  }
  mounted() {
    if (!this.ready) { fillZones($("tz")); this.zone = $("tz").value; this.ready = true; }
    this.units(); this.hints();
  }

  values() {
    const num = (v) => (v === "" ? null : Number(v)), tol = num($("tol").value), near = $("near").value.trim() || null, claim = $("claim").value.trim() || null;
    return { start: (tol !== ANY_TIME && this.look.iso()) || this.scope.start(tol === ANY_TIME ? $("start").day : $("start").value, $("tz").value, tol), tolerance_s: tol, ...this.scope.fields(), near, ...(claim ? { claim } : {}), radius_km: num($("radius").value), flights: ((near || claim) && $("flights").value) || null, engine: $("method").value || null, ...(this.logs.length ? { logs: this.logs.map(({ id, name }) => ({ id, name })) } : {}), ...(this.carry && $("keep-curves").checked ? this.carry : {}), ...(this.also?.length && $("keep-also").checked ? { also: this.also } : {}) };
  }
  center() { return placed($("near").value)?.at || null; }
  setCenter([lng, lat]) { $("near").value = `${lat.toFixed(4)}, ${lng.toFixed(4)}`; this.hints(); this.area(); }
  area() { this.dispatchEvent(new CustomEvent("area", { detail: searched(this.values()) || { center: null, km: 10 } })); }

  hints() {
    this.look.refresh();
    const v = this.values(), c = this.center(), some = v.near || v.claim, said = placed(v.claim), wide = this.scope.days > 1 || v.tolerance_s === ANY_TIME;
    $("start-hint").textContent = this.cut && !v.start ? "Needed when you use only part of the recording: the time saved in the file doesn't go with the part." : v.start && this.scope.text($("start").value || $("start").day, $("tz").value, v.tolerance_s) || (v.start ? `That is ${utcText(v.start)}. Check the time zone: an hour out is the most common reason for no answer.`
      : `${this.look.none ? "This file's metadata has no start time, so fill it in." : "Leave empty to use the time saved in the file, if it has one."} A rough time is fine with a wider “give or take”.`);
    if (!v.start && wide) $("start-hint").textContent = v.tolerance_s === ANY_TIME ? "Fill in the first date it could have been." : "Fill in the first date it could have been, and a rough time of day.";
    $("clock").disabled = v.tolerance_s === ANY_TIME;
    const slip = $("start").problem(v.tolerance_s === ANY_TIME);
    if (slip && !$("start").typing) $("start-hint").textContent = slip;
    $("start-hint").classList.toggle("error", !!slip && !$("start").typing);
    const out = c && !covered(c);
    $("near-hint").textContent = out ? "That point is outside the covered area, so there is no flight match to be made there."
      : v.near ? "The true spot must be inside this distance. Smaller is faster and less likely to match by luck."
        : said && !covered(said.at) ? "The claimed place is outside the covered area, so fill in where to search instead."
        : v.claim ? `Leave empty to search the ${metresText(1000 * (searched(v)?.km || v.radius_km || 10))} around the claimed place.`
        : wide ? "Leave empty to search the whole country, day by day. That takes hours and tens of GB, so give a rough place if you can."
        : "Leave empty to search the whole country. That takes 15 to 20 minutes and needs two separate aircraft in the clip.";
    const pick = some ? $("flights").value : "day";
    $("flights-hint").textContent = !some ? "A search of the whole country needs every flight that day, about 3.5 GB the first time."
      : pick === "day" ? "About 3.5 GB once, then every search of that day is ready. Worth it for several recordings from one day."
        : "0.1 to 0.6 GB for most places, more near big cities. If that day is already on this computer, nothing is downloaded.";
    const other = $("method").value === "geodoppler";
    $("method-hint").textContent = !other ? "To double-check an answer, search again with the other engine and see if it picks the same spot."
      : some ? "A separate way to match the sound to flights. It gives a spot but no 90% area."
        : "This engine needs a place to search near. Fill in “Roughly where?” or choose the standard engine.";
    $("method-hint").classList.toggle("error", other && !some);
    $("claim-hint").textContent = other && v.claim ? "Only the standard engine gives the 90% area a claim is compared with. With this one the answer is always “can't tell”."
      : `Says whether the sound fits that place at the start time above, doesn't fit it, or can't tell. “Doesn't fit” needs a good match elsewhere, so search at least ${metresText(25000)} around to give one a chance. The usual answer to a false claim is still “can't tell”.`;
    $("near-hint").classList.toggle("error", !!out);
    const lost = this.logs.length > 0 && !some;
    $("log-hint").textContent = this.badLog || (lost ? "Your own flight log needs a place to search near. Fill in “Roughly where?”."
      : "For a flight the public data misses. GPX, KML, a CSV from a tracking site, or a readsb trace, with times and heights. It stays on this computer.");
    $("log-hint").classList.toggle("error", !!this.badLog || lost);
    this.scope.refresh();
  }

  /** One lot at a time, or two chosen together could pass the limit. */
  addLogs(files) { const lot = [...files]; return this.adding = (this.adding || Promise.resolve()).then(() => this.takeLogs(lot)); }
  async takeLogs(files) {
    this.badLog = "";
    for (const f of files) {
      if (this.logs.length >= 5) { this.badLog = "At most 5 flight logs can be searched at once."; break; }
      try { this.logs.push(await sendLog(f)); } catch (e) { this.badLog = `${f.name}: ${e.message}`; }
    }
    if (this.el.isConnected) { $("log").value = ""; this.listLogs(); this.hints(); }
  }
  listLogs() {
    const at = (t) => utcText(new Date(t * 1000).toISOString()).slice(0, 14);
    $("logs").replaceChildren(...this.logs.map((l) => h("li", {}, h("span", {}, l.holds ? `${l.holds.aircraft}, ${at(l.holds.from)} to ${at(l.holds.to).slice(9)} UTC, ${l.holds.positions.toLocaleString()} positions` : l.name), " ",
      h("button", { type: "button", "aria-label": `Leave out ${l.name}`, onclick: () => { this.logs = this.logs.filter((x) => x !== l); this.badLog = ""; this.listLogs(); this.hints(); } }, "Remove"))));
  }

  choose(f) {
    this.error(""); this.taking = null; this.ask(null);
    if (!f) return;
    if (!f.sound) {
      // A sound file is looked into as well: a video can be called anything.
      const said = isVideo(f);
      // Until its sound is out, the last recording must not be searched under this one's name.
      this.file = null; this.reuse = null; this.look.clear(); this.show(f.name, said ? "Taking the sound out of the video…" : "Reading the file…"); const mine = this.taking = {};
      const here = (then) => {
        if (this.taking !== mine) return;
        if (!this.el.isConnected) { addEventListener("hashchange", () => setTimeout(() => here(then)), { once: true }); return; } // another page is open
        then();
      };
      const take = (s) => { s.sound = true; this.choose(s); };
      soundOnly(f).then((s) => here(() => { take(s); if (this.file === s && s !== f) this.show(s.name, `${size(s.size)} of sound from a video of ${size(f.size)}. The picture isn't sent or kept`); }), (e) => here(() => {
        console.warn("video:", e.message);
        if (e.silent) { this.show(f.name, "Not used"); this.error("This video has no sound, so there is nothing to search."); return; }
        this.show(f.name, "Not used yet"); this.ask(() => { take(f); if (this.file === f) this.show(f.name, `${size(f.size)}, a whole video with its picture`); });
      }));
      return;
    }
    if (f.size > this.maxUpload) {
      // The recording chosen before must not be searched instead.
      this.file = null; this.reuse = null; this.look.clear(); this.offer(false); this.keep(null); $("saved-time").hidden = true; this.show(f.name, "Not used"); this.dispatchEvent(new CustomEvent("file", { detail: null }));
      this.error(`That file is ${size(f.size)} and the limit is ${size(this.maxUpload)}. A file this big can't be cut here. Cut out the part with aircraft in an audio editor, then choose that.`); return; }
    this.scope.tight = false; // that was about another recording
    this.file = f; this.making(true); this.keep(null); this.offer(false); this.whole = false; $("spot-row").hidden = true; $("spot-on").checked = false; this.spot = null; this.show(f.name, size(f.size));
    this.saved(0);
    this.dispatchEvent(new CustomEvent("file", { detail: f }));
    this.look.check(f, () => this.file === f, () => this.whole);
  }
  /** A video whose picture can't be left out is used only when the person says so. `use` is called then; null takes the question away. */
  ask(use) {
    const el = $("with-picture"); el.hidden = !use;
    el.replaceChildren(...(use ? [h("p", {}, h("strong", {}, "The sound couldn't be taken out of this video. "), "To use it, the whole video has to be kept with your recordings on the computer that runs DopplerPin: its picture too, and the place, if the video has that in it. Or save only its sound with another app and choose that."),
      h("p", {}, h("button", { type: "button", id: "use-whole", onclick: use }, "Use the whole video"))] : []));
  }
  /** A recording made here: its start is known to about a second. */
  recorded({ file, start }) {
    file.sound = true;
    const fill = () => { this.choose(file); if (this.file !== file) return; this.whole = true; this.starts(start); $("tol").value = "10"; $("spot-row").hidden = !navigator.geolocation; this.hints(); };
    if (this.el.isConnected) { fill(); return; }
    addEventListener("hashchange", () => setTimeout(fill), { once: true }); location.hash = "new";
  }
  remember(on) {
    this.spot = null; const say = (t) => { $("spot-note").textContent = t; };
    if (!on) { say("Kept in this browser only. The search doesn't get it."); return; }
    say("Finding where you are…");
    navigator.geolocation.getCurrentPosition(({ coords: c }) => { if (!$("spot-on").checked) return; this.spot = [c.longitude, c.latitude]; say(`Known to about ${metresText(c.accuracy)}. Kept in this browser only. The search doesn't get it.`); },
      () => { $("spot-on").checked = false; say("Your location isn't available."); }, { enableHighAccuracy: true, timeout: 20000 });
  }
  /** Puts a moment into the start fields, in this computer's time zone. */
  starts(d) {
    $("tz").value = this.zone; this.look.moment(Math.floor(d / 1000) * 1000); this.hints();
  }
  /** Phones save a recording when it stops, so its file time less its length is a fair guess at the start. Copying a file can change it. `seconds` is null when the length isn't known. */
  saved(seconds) {
    const el = this.look.$("saved-time"), t = this.file?.lastModified;
    this.length = seconds; if (seconds) this.look.lasts(seconds);
    // The metadata is the better source: copying a file doesn't change it.
    el.hidden = !t || seconds === 0 || this.whole || !!this.look.meta;
    if (el.hidden) return;
    const when = stamp(t), fresh = Date.now() - t < 120e3;
    if (!seconds) { el.replaceChildren(`The file was saved ${when} your time. If that is when the recording stopped, it started earlier by its length.`); return; }
    const start = new Date(t - seconds * 1000), pad = (n) => String(n).padStart(2, "0");
    el.replaceChildren(`${fresh ? "The file was saved just now. If you have only just stopped recording, it" : `The file was saved ${when} your time, so it may have`} started ${pad(Math.floor(seconds / 60))}:${pad(Math.floor(seconds % 60))} before that. `,
      h("button", { type: "button", id: "use-saved", onclick: () => this.starts(start) }, "Use that time"));
  }
  /** Whether a part can be chosen: only for a new file that this browser could decode. */
  offer(on) { $("part-row").hidden = !on; $("part-on").checked = false; this.cut = null; $("part-set").hidden = true; $("part-note").textContent = "To leave out long stretches with no plane, or with other loud sounds."; }
  /** `p` is [from, to] in seconds, null for all of it, or "ask" to have the page mark a first guess on the recording. */
  part(p) {
    $("part-set").hidden = !p;
    if (p === null) this.offer(true);
    if (p === "ask" || p === null) { this.cut = null; this.dispatchEvent(new CustomEvent("part", { detail: p === "ask" })); }
    if (Array.isArray(p)) { this.cut = p; const s = (t) => `${Math.floor(t / 60)}:${String(Math.floor(t % 60)).padStart(2, "0")}`; $("part-note").textContent = `${s(p[0])} to ${s(p[1])}. Drag the magenta edges on the picture of the sound, or play to a spot and use the buttons. Keep each plane from when you first hear it until it is gone: cutting into a pass can put the answer on the wrong side of its path. The start time stays that of the whole recording.`; }
    this.hints();
  }
  show(name, note) { $("file-name").textContent = name; $("file-note").textContent = `${note}. Choose again to change it.`; }

  here() {
    if (!navigator.geolocation) { this.error("This browser can't share its location. Type a place instead."); return; }
    navigator.geolocation.getCurrentPosition((p) => this.setCenter([p.coords.longitude, p.coords.latitude]),
      () => this.error("Your location isn't available. Type a place instead."), { timeout: 15000 });
  }

  /** Back to an empty file box once its recording has been handed over. The form must be on the page. */
  forget() {
    this.taking = null; this.ask(null); this.look.clear(); this.company([]); this.reuse = null; this.making(true); this.logs = []; this.badLog = ""; this.listLogs(); this.offer(false); this.keep(null); $("file").value = ""; $("saved-time").hidden = true;
    $("file-name").textContent = "Drop a file here, or choose one"; $("file-note").textContent = "WAV, MP3, FLAC, OGG or M4A, or a video from a phone";
  }

  /** Recording is offered for a new search only. A recording being made, or a look out for planes, stays in sight. */
  making(on) {
    this.fresh = on;
    const at = (id) => this.el.querySelector(id);
    at("#rec-row").hidden = !on && at("#rec").textContent === "Record here";
    at("#coming-row").hidden = !on && at("#coming").textContent === "Is a plane coming?";
  }

  /** Hand-made curves belong to one recording and go along when it is searched again. */
  keep(carry) { this.carry = carry; $("keep-row").hidden = !carry; $("keep-curves").checked = true; }

  /** The other recordings this one was searched together with. */
  company(also) { this.also = also; $("also-row").hidden = !also.length; $("keep-also").checked = true; $("also-names").textContent = also.map((a) => a.name).join(", "); }

  fill(job) {
    const f = job.form;
    this.taking = null; this.ask(null); this.look.clear(); this.company(f.also || []); this.file = null; this.reuse = job.id; this.making(false); this.offer(false); $("saved-time").hidden = true;
    this.show(job.file_name, "Already uploaded");
    this.keep(f.settings || f.passes ? { settings: f.settings, passes: f.passes } : null);
    $("start").value = ""; $("tz").value = this.zone;
    if (f.start) fromIso(f.start, $("start"), $("tz"));
    const add = (id, v, t) => { const s = $(id); if (v != null && ![...s.options].some((o) => o.value === String(v))) s.append(new Option(t, v)); s.value = v ?? ""; };
    add("tol", f.tolerance_s ?? 120, `${f.tolerance_s} seconds`);
    this.scope.fill(f, job.outcome?.message);
    add("radius", f.radius_km, metresText(f.radius_km * 1000));
    $("flights").value = f.flights === "auto" ? "" : f.flights || "";
    $("method").value = f.engine === "standard" ? "" : f.engine || "";
    this.logs = f.logs || []; this.badLog = ""; this.listLogs();
    if (this.logs.length) $("f-more").open = true;
    if ($("method").value) $("f-engine").open = true;
    $("near").value = f.near || ""; $("claim").value = f.claim || ""; $("f-claim").open = !!f.claim;
    this.need(job.outcome?.needs || []);
    this.hints(); this.area();
  }
  /** Sets the engine and shows where that is chosen. */
  use(name) { $("method").value = name === "standard" ? "" : name; if (name !== "standard") $("keep-also").checked = false; $("f-engine").open = true; this.hints(); $("submit").focus(); }
  need(fields) {
    if (fields.includes("claim")) $("f-claim").open = true;
    for (const k of ["start", "near", "claim"]) $(`f-${k}`).classList.toggle("need", fields.includes(k));
    if (fields[0]) $(fields[0])?.focus();
  }
  error(t) { $("form-error").textContent = dayFirst(t); }
  busy(text) { $("submit").disabled = !!text; $("submit").textContent = text || "Locate"; $("upload").hidden = !text || !this.file; }

  submit() {
    this.error("");
    if (!this.file && !this.reuse) { this.error("Choose a recording first."); $("file").focus(); return; }
    const slip = $("start").problem(this.values().tolerance_s === ANY_TIME);
    if (slip) { this.error(slip); $("start").focus(); return; }
    if (this.cut && !this.values().start) { this.error("Give the start time of the whole recording to use only part of it."); $("start").focus(); return; }
    if (!this.values().start && (this.scope.days > 1 || this.values().tolerance_s === ANY_TIME)) { this.error("Give the first date it could have been."); $("start").focus(); return; }
    if (this.scope.unseen()) { this.error("Look at what this search takes, under “When did it start?”. Then press Locate again to start it."); this.scope.refresh(true); return; }
    if (this.scope.blocked()) { this.error(this.scope.blocked()); (this.values().start ? $("disk") : $("start")).focus(); return; }
    const c = this.center();
    if (c && !covered(c)) { this.error("Pick a place inside the 48 connected US states."); $("near").focus(); return; }
    this.dispatchEvent(new CustomEvent("locate", { detail: { file: this.file, reuse: this.reuse, cut: this.cut, spot: this.file && this.spot, form: this.values() } }));
  }
}
