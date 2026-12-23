import { $, h, toast } from "./dom.js";
import * as api from "./api.js";
import { ChartMap, heatCells } from "./map.js";
import { Flight, distance, predict } from "./flight.js";
import { Timeline, clock } from "./timeline.js";
import { Player } from "./player.js";
import { fromEngine, fromFile } from "./spectrum.js";
import { LocateForm } from "./form.js";
import { resultPanel, answer, guess } from "./result.js";
import { howPage } from "./how.js";
import { TraceView } from "./trace.js";
import { STATUS, STAGES, metresText, sentence } from "./explain.js";

const SAMPLES = [
  { id: "two-passes", title: "Two legs of one flight", note: "The plane curves around the spot, so only one place fits.", audio: "two-passes" },
  { id: "one-pass", title: "One straight pass", note: "The sound fits two mirror-image spots. See how that looks.", audio: "one-pass" },
  { id: "wrong-hour", title: "The wrong start time", note: "Same sound, clock half an hour out. The right answer is “can't tell”.", audio: "one-pass" },
];
const still = matchMedia("(prefers-reduced-motion: reduce)");
const phone = matchMedia("(max-width: 820px)");

const map = new ChartMap($("map"));
const timeline = new Timeline($("spectrum"), $("scrub"));
const player = new Player();
const form = new LocateForm();
const tracer = new TraceView($("trace"));
let engine = null;      // /api/info, or null when the page has no engine behind it
let cur = null;         // what is on the map: {result, geojson, flights, mic, ground, ...}
let route = 0;          // bumps on every navigation; stale async work compares and stops
let tool = null, test = null, measured = [], window_ = 25, pass = -1;

// ---- playback ----
timeline.addEventListener("seek", (e) => player.seek(e.detail));
/** Ordinary playback: the home page's silent, fast loop is only for show. */
const normal = () => { player.loop = false; setSpeed(1); player.setSilent(false); };
$("play").onclick = () => { if (player.loop && !player.playing) normal(); player.toggle(); };
$("mute").onclick = () => player.setSilent(!player.silent);
$("speed").onchange = (e) => player.setSpeed(+e.target.value);
$("zoom").onclick = () => { timeline.zoom = !timeline.zoom; $("zoom").setAttribute("aria-pressed", timeline.zoom); timeline.draw(); };
const setSpeed = (x) => { player.setSpeed(x); $("speed").value = String(x); };

player.addEventListener("state", () => {
  $("play-icon").setAttribute("d", player.playing ? "M6 4h4v16H6zM14 4h4v16h-4z" : "M7 4v16l13-8z");
  $("play").setAttribute("aria-label", player.playing ? "Pause" : "Play"); $("play").disabled = !player.dur; $("zoom").hidden = !timeline.events.length;
  $("mute").hidden = !player.has; $("mute").textContent = player.silent ? "Sound off" : "Sound on"; $("mute").setAttribute("aria-pressed", player.silent);
});
let drawn = 0;
player.addEventListener("tick", () => {
  $("time").textContent = `${clock(player.t)} / ${clock(player.dur)}`;
  if (player.playing && performance.now() - drawn < 30) return;
  drawn = performance.now();
  timeline.at(player.t); tracer.at(player.t);
  flyNow();
});

/** The flight matched to a pass; the one being heard at t is that of the nearest pass. */
const flightOf = (e) => cur.flights.find((f) => f.p.id === e.flight_id);
function flightAt(t) {
  const near = cur.events.filter((e) => e.matched && flightOf(e)?.at(cur.start + t)).sort((a, b) => Math.abs(a.t_cpa_s - t) - Math.abs(b.t_cpa_s - t));
  return near.length ? flightOf(near[0]) : cur.flights.find((f) => f.at(cur.start + t));
}

function flyNow() {
  const at = test || cur?.mic;
  if (!at || !cur?.start) { $("live").textContent = ""; return; }
  const t = cur.start + player.t, flight = flightAt(player.t);
  const s = map.fly(flight, t, at, cur.ground);
  $("live").textContent = !s ? "" : `Plane ${metresText(s.range)} away${s.delay === null ? "" : `, heard ${s.delay.toFixed(1)} s late`}${s.shift ? `, pitch ${Math.abs((s.shift - 1) * 100).toFixed(0)}% ${s.shift >= 1 ? "high" : "low"}` : ""}.`;
}

// ---- showing one result ----
const DECODE_MAX = 80e6; // bytes; decoding a bigger file could exhaust the page's memory
async function show(data) {
  previews++;
  const { result: r, geojson } = data, feats = geojson?.features || [];
  map.clear(); test = null; measured = []; pass = -1; closeTool();
  const at = answer(r), best = feats.find((f) => f.properties.kind === "candidate" && f.properties.rank === 1);
  const ids = new Set((best?.properties.flight_ids || []).filter(Boolean));
  const tracks = feats.filter((f) => f.properties.kind === "track");
  const hit = (f) => !!at && ids.has(f.properties.id);
  const events = feats.filter((f) => f.properties.kind === "event").map((f, i) => ({ ...f.properties, matched: !!at && !!best?.properties.flight_ids[i] }));
  cur = { ...data, mic: at, start: at ? r.clock?.start_unix : null, ground: geojson?.run?.ground_h_ell_m ?? 0, events, flights: tracks.filter(hit).map((f) => new Flight(f)).filter((f) => f.usable) };
  if (data.truth) cur.distance = (p) => distance(p, [data.truth.lon, data.truth.lat]);
  map.set({ showCoverage: false, picking: false, heat: true });
  map.put("tracks", tracks.map((f) => ({ ...f, properties: { hit: hit(f), id: f.properties.id } })));
  if (at) { heat(); map.put("region", regions()); }
  if (r?.area) map.area([r.area.lon, r.area.lat], r.area.radius_km * 1000);
  if (data.truth) map.pin("truth", "truth", [data.truth.lon, data.truth.lat], { label: "True microphone" });
  (at ? r.posterior?.modes?.slice(1) || [] : []).filter((m) => m.probability > 0.03).forEach((m, i) =>
    map.pin(`alt${i}`, "alt", [m.lon, m.lat], { label: m.mirror ? "Mirror spot" : "Also possible" }));
  if (at) map.pin("best", "best", at);
  $("legend").hidden = !at;
  frame();
  let spec = null;
  try { spec = data.spec || (data.spectrogram ? await fromEngine(data.spectrogram) : data.blob && data.blob.size <= DECODE_MAX ? await fromFile(data.blob) : null); } catch (e) { console.warn("spectrogram:", e); }
  if (cur?.id !== data.id) return;
  const dur = r?.duration_s || spec?.t1 || 0;
  timeline.load({ spec, events, duration: dur });
  player.load(data.blob || null, dur);
}
const regions = () => (cur.geojson?.features || []).filter((f) => f.properties.kind === "region" && f.properties.region !== "ellipse");
function heat() { map.put("heat", cur?.geojson ? heatCells(cur.geojson, window_, pass) : []); }

/** Keeps the map's subject clear of the panel. */
function frame() {
  if (!cur) return;
  const pts = [], a = cur.result?.area;
  if (cur.mic) {
    pts.push(cur.mic, ...(cur.result.posterior?.modes || []).filter((m) => m.probability > 0.03).map((m) => [m.lon, m.lat]));
    if (cur.truth) pts.push([cur.truth.lon, cur.truth.lat]);
    for (const f of cur.flights) for (let t = 0; t <= cur.result.duration_s; t += 5) { const p = f.at(cur.start + t); if (p) pts.push([p[0], p[1]]); }
  } else if (a) {
    const d = a.radius_km / 111;
    pts.push([a.lon - d * 1.3, a.lat - d], [a.lon + d * 1.3, a.lat + d]);
  }
  if (pts.length) map.fit(pts, phone.matches ? 40 : { top: 80, bottom: 40, left: 50, right: 50 });
}

function considered(open) {
  const g = guess(cur.result);
  if (g) map.pin("guess", "guess", open ? [g.lon, g.lat] : null, { label: "Turned down" });
  if (cur.geojson) { if (open) { heat(); map.put("region", regions()); } else { map.put("heat", []); map.put("region", []); } $("legend").hidden = !open; }
}

const panel = (...kids) => { $("panel").replaceChildren(...kids.flat(Infinity).filter(Boolean)); $("panel").scrollTop = 0; };
const actions = (job) => ({
  seek: (t) => { player.loop = false; player.setSilent(false); player.seek(t - 6); player.play(); },
  go: (p) => map.map.easeTo({ center: p, zoom: Math.max(14, map.map.getZoom()) }),
  considered,
  again: () => { location.hash = `again-${job.id}`; },
  remove: () => confirmRemove(job),
});

function confirmRemove(job) {
  const d = h("dialog", { onclose: () => d.remove() }, h("h2", {}, "Delete this recording?"), h("p", {}, `“${job.file_name}” and its results will be removed from this computer. This can't be undone.`),
    h("p", { className: "row" }, h("button", { type: "button", className: "danger", onclick: async () => {
      try { await api.remove(job.id); d.close(); toast("Recording deleted"); if (location.hash === "#recordings") go(); else location.hash = "recordings"; }
      catch (e) { d.close(); toast(e.message); }
    } }, "Delete"), h("button", { type: "button", onclick: () => d.close() }, "Keep it")));
  document.body.append(d); d.showModal();
}

// ---- views ----
async function sampleData(id) {
  const s = SAMPLES.find((x) => x.id === id);
  const [data, blob] = await Promise.all([api.loadSample(id), api.audioBlob(`samples/${s.audio}.mp3`).catch(() => null)]);
  return { ...data, blob, id, title: `Example: ${s.title.toLowerCase()}` };
}
const examples = () => h("ul", { className: "list" }, SAMPLES.map((s) => h("li", {}, h("a", { href: `#example-${s.id}` }, h("strong", {}, s.title), h("span", {}, s.note)))));
const madeOf = () => h("p", { className: "hint" }, "Examples use a real logged flight over Marion, Ohio. The engine sound was simulated for a known spot, then located by the real engine.");

async function home(mine) {
  panel(h("h1", {}, "Find where a recording was made from the planes you can hear in it"),
    h("p", {}, "A passing plane's engine note falls in a way that depends on where you stand. Compare that with public flight logs and the recording gives away its spot."),
    h("p", { className: "row" }, h("a", { className: "button primary", href: "#new" }, "Locate a recording"), h("a", { href: "#how" }, "How it works")),
    h("section", {}, h("h2", {}, "Explore an example"), examples(), madeOf()));
  const data = await sampleData("two-passes");
  if (mine !== route) return;
  await show(data);
  if (mine !== route || still.matches) return;
  player.setSilent(true); player.loop = true; setSpeed(4); player.seek(150); player.play();
}

async function example(id, mine) {
  if (!SAMPLES.some((s) => s.id === id)) { location.hash = "home"; return; }
  const data = await sampleData(id);
  if (mine !== route) return;
  const ready = show(data);
  panel(resultPanel(cur, actions()), h("section", {}, h("h2", {}, "Other examples"), examples(), madeOf()));
  await ready;
}

function newForm(mine, job) {
  map.clear(); cur = null; $("legend").hidden = true; closeTool();
  timeline.load({}); player.load(null, 0);
  map.set({ showCoverage: true, picking: false });
  panel(form.el, !engine && h("p", { className: "note" }, "This page has no engine behind it, so it can show your recording but not locate it. Build it from the project's repository, run ", h("code", {}, "dopplerprint serve --open"), " and use the page that opens."));
  form.mounted();
  if (!job && form.reuse && !form.file) form.forget();
  if (job) { form.fill(job); api.audioBlob(job.audio_url).then((b) => mine === route && preview(b, mine)).catch(() => {}); }
  else if (form.file) preview(form.file, mine);
  else if (!form.reuse) form.need([]);
  form.area();
  if (!form.file && !form.reuse) $("live").textContent = "Choose a recording to see its sound here.";
  if (!form.center()) map.fit([[-124, 25], [-67, 49]], 30, 6);
}

let previews = 0;       // the newest preview wins, and a finished result beats any preview
async function preview(blob, mine = route) {
  const me = ++previews, stale = () => mine !== route || me !== previews;
  $("live").textContent = "Drawing the sound…";
  try {
    const spec = blob.size > DECODE_MAX ? null : await fromFile(blob, (k) => { if (!stale()) $("live").textContent = `Drawing the sound, ${Math.round(k * 100)}%`; });
    if (stale()) return;
    timeline.load({ spec, duration: spec?.t1 || 0 }); player.load(blob, spec?.t1 || 0);
    $("live").textContent = spec ? "Lines that step down from left to right are aircraft going by." : "Too long to preview here. It can still be located.";
  } catch {
    if (!stale()) $("live").textContent = "This browser can't preview that format. The engine may still read it.";
  }
}

form.addEventListener("file", (e) => preview(e.detail));
form.addEventListener("pickarea", () => { map.set({ picking: true }); toast("Click the map where the recording was made"); if (phone.matches) $("stage").scrollIntoView(); });
form.addEventListener("area", ({ detail: { center, km } }) => {
  if (!form.el.isConnected) return;
  map.area(center, km * 1000);
  if (center) map.fit([[center[0] - km / 85, center[1] - km / 111], [center[0] + km / 85, center[1] + km / 111]], 50, 13);
});
form.addEventListener("locate", async ({ detail: { file, reuse, form: f } }) => {
  if (!engine) { form.error("There is no engine behind this page. See the note below."); return; }
  form.busy(file ? "Uploading…" : "Starting…");
  try {
    const job = file ? await api.upload(file, f, (k) => { $("upload").value = k; }) : await api.rerun(reuse, f);
    form.file = null; form.reuse = job.id;
    location.hash = `job-${job.id}`;
  } catch (e) { form.error(e.message); }
  finally { form.busy(""); }
});

function progressPanel(job) {
  const last = job.events.at(-1), at = STAGES.findIndex(([k]) => k === job.events.findLast((e) => STAGES.some(([s]) => s === e.stage))?.stage);
  const seen = new Set(job.events.map((e) => e.stage));
  const skipped = (k, i) => i < at && !seen.has(k);
  return [h("p", { className: "file" }, job.file_name),
    h("h1", {}, job.state === "queued" ? "Waiting its turn" : "Working on it"),
    h("p", { role: "status" }, job.state === "queued" ? (job.ahead ? `${job.ahead} other recording${job.ahead > 1 ? "s are" : " is"} first.` : "Starting now.") : sentence(last?.message || "Starting")),
    h("progress", { max: 1, "aria-label": "Progress", ...(last?.fraction != null ? { value: last.fraction } : {}) }),
    h("ol", { className: "steps" }, STAGES.map(([k, name, text], i) => (skipped(k, i) || (k === "nationwide" && job.form.near) ? null
      : h("li", { className: i < at ? "done" : i === at ? "now" : "" }, h("strong", {}, name), h("span", {}, text))))),
    h("p", { className: "hint" }, "You can leave this page. The search carries on, and the result will be under My recordings.")];
}

async function openJob(id, mine) {
  let wait = 700, drawnArea = false;
  for (;;) {
    let job;
    try { job = await api.getJob(id); }
    catch (e) {
      if (mine !== route) return;
      if (e.status === 404) { panel(h("h1", {}, "That recording isn't here any more"), h("p", {}, h("a", { href: "#recordings" }, "See your recordings"))); return; }
      toast(e.message); await new Promise((r) => setTimeout(r, 3000)); if (mine !== route) return; continue;
    }
    if (mine !== route) return;
    if (job.state === "done") { finish(job, mine); return; }
    if (!drawnArea) {
      drawnArea = true; map.clear(); cur = null; $("legend").hidden = true; timeline.load({}); player.load(null, 0); map.set({ showCoverage: false });
      form.el.isConnected || panel(); api.audioBlob(job.audio_url).then((b) => mine === route && !cur && preview(b, mine)).catch(() => {});
      const c = /^\s*(-?[\d.]+)\s*,\s*(-?[\d.]+)/.exec(job.form.near || "");
      if (c) { const km = job.form.radius_km || 10; map.area([+c[2], +c[1]], km * 1000); map.fit([[+c[2] - km / 85, +c[1] - km / 111], [+c[2] + km / 85, +c[1] + km / 111]], 50, 13); }
    }
    panel(progressPanel(job));
    await new Promise((r) => setTimeout(r, wait)); wait = Math.min(wait * 1.2, 2500);
    if (mine !== route) return;
  }
}

async function finish(job, mine) {
  if (job.outcome.status === "needs_input") {
    newForm(mine, job);
    form.el.before(h("p", { className: "note", role: "status" }, job.outcome.message),
      h("p", {}, "The curves need none of this. ", h("a", { href: `#trace-${job.id}` }, "See and fix the curves")));
    return;
  }
  const [data, blob] = await Promise.all([api.loadResult(job), api.audioBlob(job.audio_url).catch(() => null)]);
  if (mine !== route) return;
  const ready = show({ ...data, blob, job, id: job.id, title: job.file_name });
  panel(data.missing.length > 0 && h("p", { className: "note", role: "status" }, `Some of this result couldn't be read: ${data.missing.join(", ")}. Run it again to rebuild ${data.missing.length > 1 ? "them" : "it"}.`), resultPanel(cur, actions(job)));
  await ready;
}

/** The curve viewer, for a finished recording or a bundled example. */
async function curves(id, mine) {
  map.clear(); cur = null; closeTool(); $("legend").hidden = true; timeline.load({}); player.load(null, 0);
  const sample = /^example-(.+)$/.exec(id)?.[1], s = SAMPLES.find((x) => x.id === sample);
  if (sample && !s) { location.hash = "home"; return; }
  let sound, open;
  if (s) {
    sound = `samples/${s.audio}.mp3`;
    open = { title: `Example: ${s.title.toLowerCase()}`, back: `#example-${s.id}`, trace: await api.loadSample(`${s.audio}-trace`) };
  } else {
    const job = await api.getJob(id);
    if (mine !== route) return;
    if (job.state !== "done") { location.hash = `job-${id}`; return; }
    sound = job.audio_url; tracedJob = job;
    open = { title: job.file_name, back: `#job-${id}`, attempt: job.attempt, settings: job.form.settings || null, passes: job.form.passes || null,
      blocked: job.outcome.status !== "needs_input" ? "" : job.outcome.needs?.length ? "This recording still needs a time or place. Add those first." : job.outcome.message,
      ask: { trace: (x) => api.trace(id, x), fit: (x, points, snap) => api.fitCurve(id, x, points, snap) } };
  }
  if (mine !== route) return;
  panel(tracer.panel);
  const blob = api.audioBlob(sound).catch(() => null);
  if (!(await tracer.open(open))) return;
  const b = await blob;
  if (mine === route) player.load(b, tracer.trace.duration_s);
}
let tracedJob = null;
tracer.addEventListener("seek", (e) => player.seek(e.detail));
tracer.addEventListener("search", async ({ detail }) => {
  const { start, tolerance_s, near, radius_km } = tracedJob.form;
  try { location.hash = `job-${(await api.rerun(tracedJob.id, { start, tolerance_s, near, radius_km, ...detail })).id}`; }
  catch (e) { toast(e.message); }
});

async function recordings(mine) {
  if (!engine) { panel(h("h1", {}, "My recordings"), h("p", {}, "Recordings you locate are kept on your own computer. This page has no engine behind it, so there is nothing to list."), h("h2", {}, "Examples"), examples()); return; }
  const jobs = await api.jobs();
  if (mine !== route) return;
  panel(h("h1", {}, "My recordings"), jobs.length
    ? h("ul", { className: "list jobs" }, jobs.map((j) => {
      const s = j.outcome?.status || j.state;
      return h("li", {}, h("a", { href: `#job-${j.id}` }, h("strong", {}, j.file_name), h("span", {}, new Date(j.created * 1000).toLocaleString([], { dateStyle: "medium", timeStyle: "short" }), j.form.near ? `, ${j.form.near}` : ""), h("em", { className: `tag ${s}` }, STATUS[s] || s)),
        h("button", { type: "button", className: "plain", "aria-label": `Delete ${j.file_name}`, onclick: () => confirmRemove(j) }, "Delete"));
    }))
    : [h("p", {}, "Nothing here yet. Recordings you locate are listed here, newest first, and stay on this computer."), h("p", {}, h("a", { className: "button primary", href: "#new" }, "Locate a recording"))],
  jobs.length >= 20 && h("p", { className: "hint" }, "Showing the newest 20."));
}

// ---- tools ----
function closeTool() {
  tool = null; $("card").hidden = true; test = null; map.unpin("test"); timeline.extra = null; map.measure([]);
  document.querySelectorAll("#tools [data-tool]").forEach((b) => b.dataset.tool !== "tilt" && b.setAttribute("aria-pressed", false));
}
/** Closes the open tool and redraws what it had drawn over. */
const dropTool = () => { closeTool(); timeline.draw(); flyNow(); };
const card = (...kids) => { $("card").replaceChildren(...kids.flat(Infinity).filter(Boolean)); $("card").hidden = false; };
const check = (key, label, title) => h("label", { className: "check" }, h("input", { type: "checkbox", checked: map.s[key], onchange: (e) => map.set({ [key]: e.target.checked }) }), h("span", {}, label, h("small", {}, title)));

const TOOLS = {
  layers() {
    const n = cur?.events?.length || 0;
    card(h("h2", {}, "Layers"),
      h("fieldset", {}, h("legend", {}, "Background"), [["chart", "Chart"], ["terrain", "Terrain"], ["imagery", "Aerial photos"]].map(([v, t]) => h("label", { className: "check" }, h("input", { type: "radio", name: "base", checked: map.s.base === v, disabled: v !== "chart" && !map.s[v], onchange: () => map.set({ base: v }) }), h("span", {}, t))),
        !map.s.online ? h("p", { className: "hint" }, "Offline: only the chart around the examples is available.")
          : (!map.s.terrain || !map.s.imagery) && h("p", { className: "hint" }, `${[!map.s.terrain && "Terrain", !map.s.imagery && "Aerial photos"].filter(Boolean).join(" and ")} can't be reached right now.`)),
      check("heat", "Likelihood", "How well each spot explains the sound"), check("region", "90% region", "Should hold the true spot 9 times in 10"), check("tracks", "Flights", "Blue is matched, grey is everything else nearby"),
      cur?.geojson && h("label", {}, "Show spots within ", h("output", { id: "win" }, `${window_} points of the best`), h("input", { type: "range", id: "window", min: 5, max: 80, step: 5, value: window_, oninput: (e) => { window_ = +e.target.value; $("win").textContent = `${window_} points of the best`; heat(); } })),
      cur?.geojson && n > 1 && h("label", {}, "Evidence from", h("select", { id: "pass", onchange: (e) => { pass = +e.target.value; heat(); } }, new Option("all passes together", -1), cur.events.map((e, i) => (e.matched ? new Option(`pass ${i + 1} only`, i, false, i === pass) : null)).filter(Boolean))));
  },
  try() {
    if (!cur?.flights.length) { card(h("h2", {}, "Try a spot"), h("p", {}, "Open a located recording first. Then you can drag a pin and see what a microphone there would have heard.")); return; }
    const out = h("p", { className: "readout", role: "status" });
    const move = (p) => {
      test = p;
      const e = cur.events.filter((x) => x.matched && x.curve), rows = e.map((x) => {
        const f = flightOf(x);
        return f && [predict(f, x.curve.ridge, cur.start, p, cur.ground), predict(f, x.curve.ridge, cur.start, cur.mic, cur.ground)];
      }).filter((r) => r && r[0] && r[1]);
      timeline.extra = rows.length ? rows.flatMap((r) => [...r[0].curve]) : null;
      timeline.draw();
      const mean = (k) => rows.reduce((a, r) => a + r[k].miss, 0) / rows.length;
      out.textContent = rows.length ? `${metresText(distance(p, cur.mic))} from the answer. The pitch here would miss the recording by ${mean(0).toFixed(1)} Hz on average. At the answer it misses by ${mean(1).toFixed(1)} Hz.` : "No matched pass reaches this spot.";
      if (!player.playing) flyNow();
    };
    const e = cur.mic, start = [e[0] + 0.006, e[1] + 0.004];
    map.pin("test", "test", start, { drag: move, label: "Drag me" });
    card(h("h2", {}, "Try a spot"), h("p", {}, "Drag the blue pin, or click the map. The dashed blue curve below shows the pitch a microphone there would have heard. The closer it sits to the magenta one, the better the spot."), out);
    timeline.zoom = true; $("zoom").setAttribute("aria-pressed", true);
    this.click = (p) => { map.pins.get("test").setLngLat(p); move(p); };
    move(start);
  },
  measure() {
    measured = cur?.mic ? [cur.mic] : [];
    const out = h("p", { className: "readout", role: "status" }, measured.length ? "Click a point to measure from the answer." : "Click two points.");
    this.click = (p) => {
      measured = measured.length ? [measured[0], p] : [p];
      const d = map.measure(measured);
      out.textContent = d === null ? "Now click the second point." : `${metresText(d)}${cur?.mic && measured[0] === cur.mic ? " from the answer" : ""}.`;
    };
    map.measure(measured);
    card(h("h2", {}, "Measure"), h("p", {}, "Know where it was really recorded? Click there to see how far off the answer is."), out,
      h("button", { type: "button", onclick: () => { measured = []; map.measure([]); out.textContent = "Click two points."; } }, "Start from another point"));
  },
};
$("tools").addEventListener("click", (e) => {
  const b = e.target.closest("button"), t = b?.dataset.tool;
  if (!t) return;
  if (t === "recentre") { frame(); return; }
  if (t === "tilt") { const on = !map.s.tilt; b.setAttribute("aria-pressed", on); map.tilt(on); return; }
  const was = tool;
  dropTool();
  if (was === t) return;
  tool = t; b.setAttribute("aria-pressed", true); TOOLS[t]();
});
map.addEventListener("pick", ({ detail: p }) => {
  if (map.s.picking && form.el.isConnected) { map.set({ picking: false }); form.setCenter(p); return; }
  if (tool && TOOLS.click && tool !== "layers") TOOLS.click(p);
});
map.addEventListener("cell", ({ detail: d }) => {
  $("tip").hidden = !d;
  if (!d) return;
  $("tip").textContent = `Match score ${Math.round(d.p.score)}, ${d.p.step} m square${d.p.in90 ? ", inside the 90% region" : ""}`;
  $("tip").style.setProperty("left", `${d.at.x + 14}px`); $("tip").style.setProperty("top", `${d.at.y + 14}px`);
});

// ---- whole-page behaviour ----
addEventListener("dragover", (e) => { e.preventDefault(); document.body.classList.add("over"); });
addEventListener("dragleave", (e) => { if (!e.relatedTarget) document.body.classList.remove("over"); });
addEventListener("drop", (e) => {
  e.preventDefault(); document.body.classList.remove("over");
  const f = e.dataTransfer.files[0];
  if (!f) return;
  if (!form.el.isConnected) { form.reuse = null; location.hash = "new"; setTimeout(() => form.choose(f), 50); } else form.choose(f);
});
addEventListener("keydown", (e) => { if (e.key === " " && !e.target.closest("button,a,input,select,textarea,summary")) { e.preventDefault(); $("play").click(); } if (e.key === "Escape") { if (!$("how").hidden) location.hash = "home"; else if (tracer.pen) tracer.drawing(false); else dropTool(); } });

async function go() {
  const mine = ++route, name = location.hash.slice(1) || "home", [view, ...rest] = name.split("-"), id = rest.join("-");
  player.pause(); normal(); $("live").textContent = "";
  document.querySelectorAll("nav a").forEach((a) => { if (a.hash === `#${name}`) a.setAttribute("aria-current", "page"); else a.removeAttribute("aria-current"); });
  $("how").hidden = view !== "how"; $("trace").hidden = view !== "trace"; tracer.close(); document.body.dataset.view = view;
  if (view === "how") { $("how").replaceChildren(...howPage({ close: () => { location.hash = "home"; } })); $("how").scrollTop = 0; return; }
  try {
    if (view === "new") newForm(mine);
    else if (view === "recordings") await recordings(mine);
    else if (view === "example") await example(id, mine);
    else if (view === "job") await openJob(id, mine);
    else if (view === "trace") await curves(id, mine);
    else if (view === "again") { const job = await api.getJob(id); if (mine === route) newForm(mine, job); }
    else await home(mine);
  } catch (e) {
    if (mine !== route) return;
    console.error(e);
    panel(h("h1", {}, "That didn't load"), h("p", {}, e.message), h("p", {}, h("button", { type: "button", onclick: go }, "Try again")));
  }
}
addEventListener("hashchange", go);

async function start() {
  const get = (n) => fetch(`samples/${n}.json`).then((r) => r.json());
  const base = Promise.all([get("basemap"), get("states")]).then(([b, s]) => map.set({ local: { ...b, features: [...b.features, s] } })).catch(() => {});
  engine = await api.info().catch(() => null);
  if (engine) form.maxUpload = engine.max_upload_bytes;
  $("engine").textContent = engine ? `Engine ${engine.version} ready` : "Preview, no engine";
  $("engine").className = engine ? "ok" : "";
  await Promise.all([map.ready, base]);
  map.goOnline().then(() => { if (tool === "layers") TOOLS.layers(); });
  go();
}
start();
