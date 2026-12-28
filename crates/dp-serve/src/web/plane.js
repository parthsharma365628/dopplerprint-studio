// "Find a plane": the path of an aircraft from two or three recordings made at known places, without flight data. The engine
// works it out (dp-core `app/plane.rs`); this is the form, what it says about the answer, and how it works.
import { h } from "./dom.js";
import { findPlane } from "./api.js";
import { placed } from "./place.js";
import { isVideo, soundOnly } from "./video.js";
import { straightPass } from "./flight.js";
import { clockAt } from "./look.js";
import { coordText, compass, heightText, metresText, speedText } from "./explain.js";

const NS = "http://www.w3.org/2000/svg", COUNT = 3;
const s = (tag, attrs, text) => { const e = document.createElementNS(NS, tag); for (const k in attrs) e.setAttribute(k, attrs[k]); if (text) e.textContent = text; return e; };

/** Seconds from "12.4", "1:02.4" or "1:01:02.4"; NaN for anything else. */
export function seconds(text) {
  const m = /^(?:(?:(\d{1,2}):)?(\d{1,3}):)?(\d+(?:[.,]\d+)?)$/.exec((text || "").trim());
  if (!m || (m[2] !== undefined && parseFloat(m[3]) >= 60) || (m[1] !== undefined && +m[2] >= 60)) return NaN;
  return 3600 * (m[1] || 0) + 60 * (m[2] || 0) + parseFloat(m[3].replace(",", "."));
}
/** Seconds since midnight from "14:03:22.5"; NaN when the seconds are missing, because they matter here. */
export const timeOfDay = (text) => (/^\s*\d{1,2}:\d\d:\d\d([.,]\d+)?\s*$/.test(text || "") && +text.split(":")[0] < 24 ? seconds(text) : NaN);

/** Said wherever a path is shown or offered. */
export const untested = () => h("div", { className: "note", id: "plane-untested" }, h("strong", {}, "Not thoroughly tested yet. "),
  "This has only been tried on simulated planes, never on real recordings. Treat what it says as an experiment.");

/** Three microphones, and when each hears the pitch fall. */
function drawing() {
  const mics = [[56, 74, -7, 420], [150, 24, 0, 900], [250, 78, 8, 560]], X = (t) => 170 + t * 5.2, svg = s("svg", { viewBox: "0 0 340 232", role: "img", class: "plane-drawing", "aria-label": "A plane flies past three microphones. Each hears the pitch fall at a different moment, and more suddenly the nearer it is." });
  svg.append(s("line", { x1: 8, y1: 58, x2: 318, y2: 44, class: "way" }), s("path", { d: "M330 43l-13-6 1 14z", class: "tip" }));
  mics.forEach(([x, y, t0, d], i) => {
    svg.append(s("circle", { cx: x, cy: y, r: 5, class: `mic m${i}` }), s("text", { x: x + 10, y: y + 5 }, `Mic ${i + 1}`));
    svg.append(s("path", { class: `heard m${i}`, d: straightPass(65, d, 90).filter(([t]) => Math.abs(t + t0) < 30).map(([t, f], k) => `${k ? "L" : "M"}${X(t + t0).toFixed(1)} ${(172 - (f - 1) * 180).toFixed(1)}`).join("") }));
  });
  svg.append(s("text", { x: 8, y: 116 }, "Pitch"), s("text", { x: 332, y: 226, "text-anchor": "end" }, "Time"));
  return svg;
}

const how = () => h("section", { id: "plane-how" }, h("h2", {}, "How it works"),
  h("p", {}, "The Locate page uses a plane's logged path to find a microphone. This is the reverse: you say where the microphones were, and it finds the plane. It uses only the sound, so it needs no flight log and works in any country."),
  drawing(),
  h("p", {}, "A plane's engine note falls as it goes by. How far it falls gives the speed. How suddenly it falls gives the distance. When it falls at each microphone gives the direction. Only one straight flight fits all three."),
  h("h2", {}, "How to record"),
  h("ol", { className: "guide-steps" },
    [["Start together", "Put the phones side by side, start recording on all of them, and clap once, loudly. The clap lines the recordings up."],
      ["Spread out", "Leave them recording and walk 0.5 to 2 km apart, not in a line. Save each spot in a maps app: 15 metres off already makes the result clearly worse."],
      ["Catch a plane", "Wait for a propeller plane or helicopter that flies straight past. Hold still while it comes and goes, then stop recording."]].map(([a, b]) => h("li", {}, h("strong", {}, a), h("span", {}, b)))),
  h("h2", {}, "What to expect"),
  h("ul", { className: "plain" },
    h("li", {}, "Three microphones can give one path. Two always leave a mirror image: the plane could have passed on either side of them."),
    h("li", {}, "The height is left out when the plane passed too far to the side to tell."),
    h("li", {}, "It assumes one plane at a steady speed on a straight line. Turning planes and jets don't work."),
    h("li", {}, "Clocks are the weak point. Phones can be off by a second, which is why a clap beats start times."),
    h("li", {}, "The ground is taken as level between the microphones.")));

export class PlaneForm extends EventTarget {
  constructor() {
    super();
    this.answer = null; this.asking = null;
    this.mics = Array.from({ length: COUNT }, (_, i) => this.mic(i));
    const way = (value, title, text) => h("label", { className: "check" }, h("input", { type: "radio", name: "plane-clocks", id: `plane-${value}`, value, checked: value === "clap", onchange: () => this.lined() }), h("span", {}, title, h("small", {}, text)));
    this.say = h("p", { id: "plane-error", className: "error", role: "alert" });
    this.go = h("button", { type: "submit", id: "plane-go", className: "primary" }, "Find the plane");
    this.halt = h("button", { type: "button", id: "plane-stop", hidden: true, onclick: () => this.asking?.abort() }, "Stop");
    this.form = h("form", { noValidate: true, onsubmit: (e) => { e.preventDefault(); this.send(); } },
      h("fieldset", { id: "plane-line-up" }, h("legend", {}, "How are the recordings lined up?"),
        way("clap", "By a clap (best)", "All of them hold the same clap, made with the phones side by side."),
        way("times", "By their start times", "You know when each one started, to the second or better. Needs three recordings.")),
      this.mics.map((m) => m.el), this.say, h("p", { className: "row" }, this.go, this.halt));
    this.none = h("p", { className: "note", hidden: true }, "This page has no engine behind it, so it can't work out a path. The example works.");
    this.el = h("div", { id: "plane", className: "stack" }, h("h1", {}, "Find a plane with 2 or 3 microphones"),
      h("p", {}, "Record the same plane from two or three known places, and get its path, speed and height from the sound alone."),
      untested(), h("p", {}, h("a", { className: "button", href: "#plane-example" }, "See a simulated example")), this.none, this.form,
      h("p", { className: "hint" }, "The recordings are worked on by this computer and not kept. Only use recordings that are yours or that you have permission to use."), how());
    this.lined();
  }

  mic(i) {
    const n = i + 1, m = { i, file: null, at: null }, id = (x) => `plane-${x}-${n}`;
    m.pick = h("input", { type: "file", id: id("file"), className: "sr", accept: "audio/*,video/*,.wav,.mp3,.flac,.ogg,.oga,.opus,.m4a,.aac,.mp4,.mov,.webm,.caf,.aif,.aiff,.rf64", onchange: (e) => { const f = e.target.files[0]; e.target.value = ""; if (f) this.choose(m, f); } });
    m.name = h("strong", {}, "Choose a recording"); m.audio = h("audio", { controls: true, preload: "metadata", hidden: true, "aria-label": `Recording ${n}` });
    m.clear = h("button", { type: "button", className: "plain", hidden: true, onclick: () => this.choose(m, null) }, "Take it out");
    m.place = h("input", { id: id("place"), autocomplete: "off", inputMode: "text", placeholder: "40.42460, -83.21200", oninput: () => this.moved(m) });
    m.when = h("input", { id: id("when"), autocomplete: "off", oninput: () => this.say.replaceChildren() }); m.label = h("span", {});
    m.here = h("button", { type: "button", id: id("here"), onclick: () => { m.when.value = m.clap = clockText(m.audio.currentTime); this.say.replaceChildren(); } }, "The clap is where the player is");
    m.el = h("fieldset", { className: "plane-mic" }, h("legend", {}, `Recording ${n}${i === 2 ? " (optional, but much better)" : ""}`),
      m.pick, h("label", { className: "drop", htmlFor: m.pick.id }, m.name), m.audio, m.clear,
      h("label", {}, "Where the microphone was", m.place), h("p", {}, h("button", { type: "button", id: id("map"), onclick: () => { this.picking = m; this.dispatchEvent(new Event("pickplace")); } }, "Pick it on the map")),
      h("label", {}, m.label, m.when), m.here);
    return m;
  }
  get clocks() { return this.form.querySelector("[name=plane-clocks]:checked").value; }
  lined() {
    const clap = this.clocks === "clap";
    for (const m of this.mics) { m.label.textContent = clap ? "When the clap is heard in it, within a second" : "When it started, on a 24-hour clock"; m.when.placeholder = clap ? "0:04" : "14:03:22.5"; m.here.hidden = !clap || !m.file; m.when.value = clap ? m.clap || "" : m.time || ""; }
    this.say.replaceChildren();
    if (!this.kept) { this.kept = true; for (const m of this.mics) m.when.addEventListener("input", () => { m[this.clocks === "clap" ? "clap" : "time"] = m.when.value; }); }
  }
  /** Puts a file, or none, in a row. Of a video only the sound is taken, and without that it isn't used. */
  async choose(m, file) {
    const mine = m.taking = {};
    if (!file) { this.take(m, file); return; }
    this.take(m, null); m.name.textContent = isVideo(file) ? "Taking the sound out of the video…" : "Reading the file…"; m.busy = true;
    let sound = null, why = "";
    try { sound = await soundOnly(file); } catch (e) { console.warn("video:", e.message); why = e.silent ? `${file.name} has no sound.` : `The sound couldn't be taken out of ${file.name}. Save only its sound with another app, and choose that.`; }
    if (m.taking === mine) { this.take(m, sound); this.say.textContent = why; }
  }
  take(m, file) {
    m.busy = false;
    // Another recording was made at another time, and maybe at another place.
    if (m.file) { m.clap = m.time = m.when.value = m.place.value = ""; m.at = null; this.dispatchEvent(new Event("places")); }
    if (m.audio.src) URL.revokeObjectURL(m.audio.src);
    m.file = file; m.name.textContent = file ? file.name : "Choose a recording"; m.clear.hidden = m.audio.hidden = !file; m.here.hidden = !file || this.clocks !== "clap";
    if (file) m.audio.src = URL.createObjectURL(file); else m.audio.removeAttribute("src");
    this.say.replaceChildren();
  }
  /** Files dropped on the page fill the empty rows. */
  add(files) { for (const f of files) { const m = this.mics.find((x) => !x.file && !x.busy); if (!m) break; this.choose(m, f); } }
  moved(m) { m.at = placed(m.place.value)?.at || null; this.say.replaceChildren(); this.dispatchEvent(new Event("places")); }
  put(at, m = this.picking) { if (!m) return; m.place.value = coordText(at[1], at[0]); this.moved(m); }

  /** What is sent, or the first thing that is missing as {wrong, el}. */
  values() {
    const clap = this.clocks === "clap", used = this.mics.filter((m) => m.file);
    if (this.mics.some((m) => m.busy)) return { wrong: "A recording is still being read. Try again in a moment.", el: this.go };
    if (used.length < 2) return { wrong: "Add at least two recordings.", el: this.mics.find((m) => !m.file).pick };
    if (!clap && used.length < 3) return { wrong: "Start times need three recordings. With two, a small clock error looks like another flight. Add a third, or line them up by a clap.", el: this.mics.find((m) => !m.file).pick };
    const recordings = [];
    for (const m of used) {
      const at_s = (clap ? seconds : timeOfDay)(m.when.value);
      if (!m.at) return { wrong: `Fill in where recording ${m.i + 1} was made, as latitude and longitude.`, el: m.place };
      if (Number.isNaN(at_s)) return { wrong: clap ? `Say when the clap is heard in recording ${m.i + 1}, such as 0:04.` : `Fill in when recording ${m.i + 1} started, with seconds, such as 14:03:22.5.`, el: m.when };
      recordings.push({ name: m.file.name, lat: m.at[1], lon: m.at[0], at_s, bytes: m.file.size });
    }
    if (this.most && used.some((m) => m.file.size > this.most)) return { wrong: "One of the recordings is too big. Cut it down to the few minutes with the plane.", el: used.find((m) => m.file.size > this.most).pick };
    if (this.most && used.reduce((n, m) => n + m.file.size, 0) > this.most) return { wrong: "These recordings are too big together. Cut each down to the few minutes with the plane.", el: used.reduce((a, m) => (m.file.size > a.file.size ? m : a)).pick };
    return { clocks: this.clocks, recordings, files: used.map((m) => m.file), numbers: used.map((m) => m.i + 1) };
  }
  async send() {
    if (this.asking || !this.engine) return; // Enter sends a form too
    const v = this.values();
    if (v.wrong) { this.say.textContent = v.wrong; v.el.focus(); return; }
    this.say.replaceChildren(); this.asking = new AbortController(); this.go.disabled = true; this.go.textContent = "Listening…"; this.halt.hidden = false;
    try {
      const result = await findPlane(v, this.asking.signal);
      this.answer = { result, blob: v.files[0], title: v.recordings[0].name, numbers: v.numbers };
      this.dispatchEvent(new Event("found"));
    } catch (e) { this.say.textContent = this.asking.signal.aborted ? "" : e.message; }
    this.asking = null; this.go.disabled = false; this.go.textContent = "Find the plane"; this.halt.hidden = true;
  }
  mounted(engine) { this.engine = engine; this.none.hidden = !!engine; this.go.disabled = !engine || !!this.asking; this.most = engine?.max_upload_bytes; }
}
// Rounded first, so that 59.96 s doesn't become 0:60.0.
const clockText = (s) => { const t = Math.round(s * 10) / 10, m = Math.floor(t / 60 + 1e-9); return `${m}:${Math.max(0, t - 60 * m).toFixed(1).padStart(4, "0")}`; };

/** The answer in words. `which` is the flight on show and `choose(i)` shows another. */
export function planePanel({ result: r, example, numbers }, which, choose) {
  const f = r.flights[which], again = h("p", {}, h("a", { className: "button", href: "#plane" }, example ? "Try your own recordings" : "Change the recordings"));
  if (r.status !== "found" && r.status !== "several") return [h("h1", {}, "Can't tell where the plane was"), h("p", { className: "lead" }, r.message), untested(), again];
  const one = r.status === "found", pm = (text) => h("small", {}, ` give or take ${text}`), row = (k, ...v) => [h("dt", {}, k), h("dd", {}, v)];
  return [example && h("p", { className: "file" }, "A simulated plane and three simulated recordings"),
    h("h1", {}, one ? `A plane flying ${compass(f.heading_deg, true)}` : `${r.flights.length} flights fit, and it can't tell which`),
    h("p", { className: "lead" }, r.message), untested(),
    r.check && h("p", { id: "plane-check" }, r.check),
    !one && h("div", { className: "seg", role: "group", "aria-label": "Possible flights" }, r.flights.map((_, i) => h("button", { type: "button", id: `plane-flight-${i}`, "aria-pressed": String(i === which), onclick: () => choose(i) }, `Flight ${i + 1}`))),
    h("dl", { id: "plane-values" },
      row("Speed", speedText(f.speed_mps), pm(speedText(f.speed_pm))),
      row("Direction", `${compass(f.heading_deg, true)}, ${String(Math.round(f.heading_deg) % 360).padStart(3, "0")}°`, pm(`${Math.max(1, Math.round(f.heading_pm))}°`)),
      row("Height", f.height_m === null ? "Can't tell. It passed too far to the side." : [heightText(f.height_m), " above the microphones", pm(heightText(f.height_pm))]),
      row("Place", "The dashed outline on the map", pm(metresText(f.reach_m)))),
    h("section", {}, h("h2", {}, "How near it came"), h("dl", {}, r.recordings.map((m, i) => row(`Mic ${numbers?.[i] ?? i + 1}`, f.height_m === null ? "Can't tell without the height" : `${metresText(f.nearest[i].distance_m)} away`, h("small", {}, ` ${m.name}, heard passing at ${clockAt(m.closest_s)}${m.passes > 1 ? `, one of ${m.passes} passes in it` : ""}`))))),
    r.clocks === "clap" && h("p", { className: "hint" }, `Lined up by the loudest short sound near the times you gave: ${new Intl.ListFormat("en").format(r.recordings.map((m) => clockText(m.clap_s)))}. If that wasn't the clap, the result is wrong.`),
    h("p", { className: "hint" }, "“Give or take” should hold the true value 9 times in 10. That was checked on simulated planes only. The path is drawn for the part that was heard."),
    example && h("p", { className: "hint" }, `The true answer: ${speedText(example.speed_mps)}, heading ${String(example.heading_deg).padStart(3, "0")}°, ${heightText(example.height_m)} up. The path came out within ${heightText(Math.max(5, Math.ceil(example.off_m / 5) * 5))} of the true one.`),
    again];
}
