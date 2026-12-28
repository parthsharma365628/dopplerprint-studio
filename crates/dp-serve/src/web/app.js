import { $, h, toast } from "./dom.js";
import * as api from "./api.js";
import { ChartMap, heatCells } from "./map.js";
import { Flight, distance, predict } from "./flight.js";
import { Timeline, clock } from "./timeline.js";
import { Player } from "./player.js";
import { fromEngine, fromFile } from "./spectrum.js";
import { LocateForm, searched } from "./form.js";
import { resultPanel, others, answer, guess, narrowed } from "./result.js";
import { guidePage } from "./how.js";
import { SAMPLES, ON_PURPOSE, TOUR, TAB, NAMES, welcome, samplesPage, madeOf, strip } from "./pages.js";
import { TraceView } from "./trace.js";
import { Hud } from "./hud.js";
import { Profile } from "./profile.js";
import { library, spotOf } from "./library.js";
import { offer } from "./report.js";
import { offerCard } from "./card.js";
import { partners } from "./together.js";
import { still as picture, film, canFilm, credits } from "./picture.js";
import { comparison } from "./compare.js";
import { cut } from "./trim.js";
import { Several } from "./several.js";
import { PlaneForm, planePanel } from "./plane.js";
import { dropped } from "./files.js";
import { spots } from "./record.js";
import { later, dayFirst } from "./when.js";
import { prefs, applyTheme } from "./prefs.js";
import { STAGES, coordText, metresText, heightText, sentence } from "./explain.js";

const still = matchMedia("(prefers-reduced-motion: reduce)");
const phone = matchMedia("(max-width: 820px)");

applyTheme();
const map = new ChartMap($("map"));
const timeline = new Timeline($("spectrum"), $("scrub"));
const profile = new Profile($("profile"));
const hud = new Hud($("hud"));
const player = new Player();
const form = new LocateForm(), several = new Several(), plane = new PlaneForm();
globalThis.dopplerprint = { map, player, form }; // for the browser checks
const tracer = new TraceView($("trace"));
let engine = null;      // /api/info, or null when the page has no engine behind it
let cur = null;         // what is on the map: {result, geojson, flights, mic, ground, ...}
let repaint = null;     // writes the panel of the result on show
let route = 0;          // bumps on every navigation; stale async work compares and stops
let tool = null, test = null, measured = [], window_ = 25, pass = -1;

// ---- playback ----
for (const x of [timeline, profile]) x.addEventListener("seek", (e) => player.seek(e.detail));
/** Ordinary playback: the home page's silent, fast loop is only for show. */
const normal = () => { player.loop = false; setSpeed(1); player.setSilent(false); };
$("play").onclick = () => { if (player.loop && !player.playing && document.body.dataset.view !== "home") normal(); player.toggle(); };
$("hold").onclick = () => player.toggle();
$("mute").onclick = () => player.setSilent(!player.silent);
$("only").onclick = () => { player.engineOnly(!player.only); if (player.only && player.silent) player.setSilent(false); };
$("speed").onchange = (e) => player.setSpeed(+e.target.value);
$("zoom").onclick = () => { timeline.zoom = !timeline.zoom; $("zoom").setAttribute("aria-pressed", timeline.zoom); timeline.draw(); };
const setSpeed = (x) => { player.setSpeed(x); $("speed").value = String(x); };

player.addEventListener("state", () => {
  $("play-icon").setAttribute("d", player.playing ? "M6 4h4v16H6zM14 4h4v16h-4z" : "M7 4v16l13-8z");
  $("play").setAttribute("aria-label", player.playing ? "Pause" : "Play"); $("play").disabled = !player.dur; $("zoom").hidden = !timeline.events.length || !$("profile").hidden;
  $("hold").textContent = player.playing ? "Pause" : "Play";
  $("mute").hidden = !player.has; $("mute").textContent = player.silent ? "Sound off" : "Sound on"; $("mute").setAttribute("aria-pressed", player.silent);
  $("only").hidden = !player.has || !player.tone; $("only").setAttribute("aria-pressed", player.only); $("only").disabled = !!filming;
});
let drawn = 0;
player.addEventListener("tick", () => {
  $("time").textContent = `${clock(player.t)} / ${clock(player.dur)}`;
  if (player.playing && performance.now() - drawn < 30) return;
  drawn = performance.now();
  timeline.at(player.t); profile.at(player.t); tracer.at(player.t);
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
  if (!at || !cur?.start) { $("live").textContent = ""; hud.show(null); $("callout").hidden = true; return; }
  const t = cur.start + player.t, flight = flightAt(player.t);
  const s = map.fly(flight, t, at, cur.ground);
  $("live").textContent = !s ? "" : cur.flat ? "How far away it was can't be told without its height." : `Plane ${metresText(s.range)} away${s.delay === null ? "" : `, heard ${s.delay.toFixed(1)} s late`}${s.shift ? `, pitch ${Math.abs((s.shift - 1) * 100).toFixed(0)}% ${s.shift >= 1 ? "high" : "low"}` : ""}.`;
  hud.show(cur.flat ? null : s); // a height nobody could tell isn't shown
  const reg = flight && cur.result.aircraft?.find((a) => a.icao24 && a.icao24 === flight.p.icao24)?.registration;
  $("callout").textContent = s && cur.flat ? `${cur.several ? "Possible plane" : "Plane"}, height unknown` : s ? `${cur.several ? "Possible plane" : reg || flight.p.icao24?.toUpperCase() || "Plane"}, ${heightText(s.height)} ${s.sea ? "above the sea" : "up"}` : "";
}
map.addEventListener("land", () => {
  if (!cur?.mic) return;
  chart(); flyNow();
  // The first view was aimed before the ground had its height; aim again unless the map has been moved since.
  if (map.landed && cur.framed && !cur.landed && map.camera === "free") { cur.landed = true; frame(); }
});
for (const e of ["dragstart", "zoomstart", "rotatestart", "pitchstart"]) map.map.on(e, (x) => { if (x.originalEvent && cur) cur.framed = false; });
/** Keeps the plane's name beside it in the 3D view. */
map.scene.onframe = () => {
  const l = map.scene.live, p = l && map.s.three && map.scene.project(l.at), c = $("callout");
  c.hidden = !p || tool !== null && phone.matches;
  if (p) { const right = (phone.matches ? $("map").clientWidth : $("hud").offsetLeft) - c.offsetWidth - 8, low = $("map").clientHeight - c.offsetHeight - 8, within = (v, a, b) => Math.max(a, Math.min(b, v)).toFixed(1);
    c.style.setProperty("transform", `translate(${within(p[0] + 26, 8, right)}px, ${within(p[1] - 34, 8, low)}px)`); }
};
/** Height and distance for the whole recording, and the plane's arc across the sky, from the answer or a tried spot. */
function chart() {
  const at = test || cur?.mic, dur = cur?.result?.duration_s || 0;
  if (!at || !cur.start || !cur.flights.length) { profile.load([], player.dur); return; }
  const rows = Array.from({ length: 401 }, (_, i) => { const t = dur * i / 400, f = flightAt(t), T = cur.start + t, p = f?.at(T); return p ? { t, ...map.height(p, p[2] - cur.ground), range: f.range(T, at, cur.ground), look: f.look(T, at, cur.ground) } : { t }; });
  profile.load(rows, dur); hud.arc(rows.map((r) => r.look || null));
}

// ---- showing one result ----
const DECODE_MAX = 80e6; // bytes; decoding a bigger file could exhaust the page's memory
async function show(data) {
  const me = ++previews;
  const { result: r, geojson } = data, feats = geojson?.features || [];
  map.clear(); test = null; measured = []; pass = -1; closeTool();
  const maybe = data.possible && guess(r), at = maybe ? [maybe.lon, maybe.lat] : answer(r), best = feats.find((f) => f.properties.kind === "candidate" && f.properties.rank === 1);
  const ids = new Set((best?.properties.flight_ids || []).filter(Boolean));
  const tracks = feats.filter((f) => f.properties.kind === "track");
  const hit = (f) => !!at && ids.has(f.properties.id);
  const events = feats.filter((f) => f.properties.kind === "event").map((f, i) => ({ ...f.properties, matched: !!at && !!best?.properties.flight_ids[i] }));
  cur = { ...data, mic: at, start: at ? r.clock?.start_unix : null, ground: geojson?.run?.ground_h_ell_m ?? 0, events, flights: tracks.filter(hit).map((f) => new Flight(f)).filter((f) => f.usable) };
  if (data.truth) cur.distance = (p) => distance(p, [data.truth.lon, data.truth.lat]);
  map.set({ showCoverage: false, picking: false, heat: true });
  map.put("tracks", tracks.map((f) => ({ ...f, properties: { hit: hit(f), id: f.properties.id } })));
  if (at) {
    heat(); map.put("region", regions());
    map.paths(at, cur.ground, tracks.map((f) => ({ flight: new Flight(f), hit: hit(f) })).filter((x) => x.flight.usable), [cur.start, cur.start + r.duration_s], /^flat ground/.test(r.terrain || ""));
  }
  viewable(at && cur.flights.length > 0);
  if (r?.area) map.area([r.area.lon, r.area.lat], r.area.radius_km * 1000);
  if (data.truth) map.pin("truth", "truth", [data.truth.lon, data.truth.lat], { label: "True microphone" });
  (at ? r.posterior?.modes?.slice(1) || [] : []).filter((m) => m.probability > 0.03).forEach((m, i) =>
    map.pin(`alt${i}`, "alt", [m.lon, m.lat], { label: m.mirror ? "Mirror spot" : "Also possible" }));
  if (maybe) (r.alternatives || []).slice(0, 1).forEach((m, i) => map.pin(`alt${i}`, "alt", [m.lon, m.lat], { label: "Same flight, other spot" }));
  if (at) map.pin(maybe ? "guess" : "best", maybe ? "guess" : "best", at, maybe ? { label: "Possible, not confirmed" } : undefined);
  $("legend").hidden = !at;
  if (!at && narrowed(r)) considered(true);
  const none = !at && r?.status === "inconclusive" && r.area && !guess(r);
  $("blank").hidden = !none; if (none) $("blank").textContent = data.id === "wrong-hour" ? ON_PURPOSE : "No spot is marked, because nothing fitted well enough. The circle is the area that was searched.";
  frame();
  cur.sound = (async () => {
    try { return data.spec || (data.spectrogram ? await fromEngine(data.spectrogram) : data.blob && data.blob.size <= DECODE_MAX ? await fromFile(data.blob) : null); } catch (e) { console.warn("spectrogram:", e); return null; }
  })();
  const spec = await cur.sound;
  // Another tab of the same recording, or another page, may have come since.
  if (me !== previews || cur?.id !== data.id) return;
  const dur = r?.duration_s || spec?.t1 || 0;
  timeline.load({ spec, events, duration: dur });
  player.load(data.blob || null, dur);
  player.tone = toneOf(events); player.emit("state");
  chart(); dock();
}
/** The engine's lowest note over time, from the curves matched to a flight: that of the nearest in time, and of two at once the one whose plane is nearer its closest point. */
function toneOf(events) {
  const c = events.map((e) => e.matched && e.curve && { mid: (e.curve.fit?.[0]?.[0] + e.curve.fit?.at(-1)?.[0]) / 2, fit: e.curve.fit, k: e.curve.harmonic || 1 }).filter((x) => x?.fit?.length > 1);
  if (!c.length) return null;
  const away = ({ fit }, t) => Math.max(0, fit[0][0] - t, t - fit.at(-1)[0]);
  return (t) => {
    const { fit, k } = c.reduce((a, b) => ((away(b, t) - away(a, t) || Math.abs(b.mid - t) - Math.abs(a.mid - t)) < 0 ? b : a)), i = fit.findIndex((p) => p[0] >= t);
    if (i <= 0) return fit[i < 0 ? fit.length - 1 : 0][1] / k;
    const [a, b] = [fit[i - 1], fit[i]]; return (a[1] + (b[1] - a[1]) * (t - a[0]) / (b[0] - a[0] || 1)) / k;
  };
}
const regions = () => (cur.geojson?.features || []).filter((f) => f.properties.kind === "region" && f.properties.region !== "ellipse");
function heat() { map.put("heat", cur?.geojson ? heatCells(cur.geojson, window_, pass) : []); }

/** Nothing on the map: before a result, and behind the form. */
function empty() { map.clear(); cur = null; repaint = null; $("legend").hidden = $("blank").hidden = true; closeTool(); viewable(false); profile.load([], 0); hud.show(null); $("callout").hidden = true; dock(); }

// ---- map or 3D, camera, and the chart in the dock ----
let canFly = false;     // whether there is a flight to look at in 3D
function viewable(on) { canFly = !!on; view(); }
map.scene.onready = () => { if (map.scene.ok !== map.s.three) view(); };
function view() {
  const three = canFly && prefs.get("view") === "3d" && map.scene.ok === true;
  map.three(three);
  document.querySelectorAll("#tools [data-view]").forEach((b) => { b.setAttribute("aria-pressed", (b.dataset.view === "3d") === three); b.disabled = !canFly || (b.dataset.view === "3d" && map.scene.ok === false); b.title = map.scene.ok === false && b.dataset.view === "3d" ? "This browser or graphics card can't draw the 3D view" : ""; });
  $("cams").hidden = !three;
}
$("tools").addEventListener("click", (e) => {
  const v = e.target.closest("button[data-view]")?.dataset.view;
  if (!v || !canFly || (v === "3d" && !map.scene.ok)) return;
  prefs.set("view", v); view(); flyNow(); frame();
});
$("cams").addEventListener("click", (e) => {
  const name = e.target.closest("button")?.dataset.cam;
  if (!name) return;
  if (name === "circle") frame();
  map.view(name);
});
map.addEventListener("camera", ({ detail: { name, back } }) => {
  document.querySelectorAll("#cams button").forEach((b) => b.setAttribute("aria-pressed", b.dataset.cam === name));
  document.body.classList.toggle("listening", name === "listen");
  if (back && name === "free" && cur) frame();
});
/** The pitch picture or the height chart. The chart needs a matched flight. */
function dock() {
  const flight = !!cur?.flights?.length, name = flight ? prefs.get("dock") : "sound";
  $("dock-tabs").hidden = !flight; $("spectrum").hidden = name !== "sound"; $("profile").hidden = name === "sound"; $("zoom").hidden = name !== "sound" || !timeline.events.length;
  document.querySelectorAll("#dock-tabs button").forEach((b) => b.setAttribute("aria-pressed", b.dataset.dock === name));
  timeline.draw(); profile.draw();
}
$("dock-tabs").addEventListener("click", (e) => { const b = e.target.closest("button"); if (b) { prefs.set("dock", b.dataset.dock); dock(); } });

/** Keeps the map's subject clear of the panel. */
function frame() {
  if (!cur) return;
  const pts = [], a = cur.result?.area;
  if (map.camera !== "circle") map.view("free");
  if (cur.mic) {
    pts.push(cur.mic, ...(cur.result.posterior?.modes || []).filter((m) => m.probability > 0.03).map((m) => [m.lon, m.lat]));
    if (cur.plane) pts.push(...cur.plane);
    if (cur.truth) pts.push([cur.truth.lon, cur.truth.lat]);
    for (const f of cur.flights) for (let t = 0; t <= cur.result.duration_s; t += 5) { const p = f.at(cur.start + t); if (p && (!cur.plane || Math.abs(t - cur.events[0].t_cpa_s) <= 25)) pts.push([p[0], p[1]]); }
  } else if (narrowed(cur.result) && regions().length) {
    for (const f of regions()) pts.push(...(f.geometry.type === "Polygon" ? [f.geometry.coordinates] : f.geometry.coordinates).flat(2));
  } else if (a) {
    const d = a.radius_km / 111;
    pts.push([a.lon - d * 1.3, a.lat - d], [a.lon + d * 1.3, a.lat + d]);
  }
  cur.framed = true;
  if (pts.length) map.fit(pts, phone.matches ? 40 : { top: map.s.three ? 150 : 80, bottom: 50, left: 60, right: 270 });
}

function considered(open) {
  const g = guess(cur.result);
  if (g) map.pin("guess", "guess", open ? [g.lon, g.lat] : null, { label: narrowed(cur.result) ? "Best guess, not confirmed" : "Turned down" });
  if (cur.geojson) { if (open) { heat(); map.put("region", regions()); } else { map.put("heat", []); map.put("region", []); } $("legend").hidden = !open; }
}

/** Offers the result on show as one page, or as one picture (`give`). The map is drawn from the answer alone, not from what the map on show has on it. */
function report(c, give = offer) {
  if (filming) { toast("Stop the film first"); return; }
  const feats = c.geojson?.features || [], at = answer(c.result), modes = (c.result.posterior?.modes || []).filter((m) => m.probability > 0.03), pts = at ? [at, ...modes.map((m) => [m.lon, m.lat])] : [];
  if (at) for (const f of c.flights) for (let t = 0; t <= c.result.duration_s; t += 5) { const p = f.at(c.start + t); if (p) pts.push([p[0], p[1]]); }
  if (at) for (const f of regions()) pts.push(...(f.geometry.type === "Polygon" ? [f.geometry.coordinates] : f.geometry.coordinates).flat(2));
  const data = { heat: { type: "FeatureCollection", features: heatCells({ features: feats }, 25, -1) }, region: { type: "FeatureCollection", features: regions() }, tracks: map.data.tracks, area: map.data.area };
  give(c, { spec: c.sound, map: at && ((size, draw, stop) => map.still(pts, data, size, draw, stop)), credit: credits(map, true) });
}

const panel = (...kids) => { $("panel").replaceChildren(...kids.flat(Infinity).filter(Boolean)); $("panel").scrollTop = 0; };
const actions = (job) => ({
  seek: (t) => { player.loop = false; player.setSilent(false); player.seek(t - 6); player.play(); },
  go: (p) => map.map.easeTo({ center: p, zoom: Math.max(14, map.map.getZoom()) }),
  considered, report, card: (c) => report(c, offerCard),
  again: () => { location.hash = `again-${job.id}`; },
  engine: (name) => { swap = name; location.hash = `again-${job.id}`; },
  compare: () => comparison({ at: cur.mic, rings: regions().flatMap((f) => (f.geometry.type === "Polygon" ? [f.geometry.coordinates] : f.geometry.coordinates)) }, (other, name) => {
    if (other?.at && cur.mic && !map.map.getBounds().contains(other.at)) { cur.framed = false; map.fit([cur.mic, other.at], phone.matches ? 40 : { top: 110, bottom: 60, left: 60, right: 270 }); }
    map.pin("other", "other", other?.at || null, { label: name }); map.put("other", (other?.rings || []).map((r) => ({ type: "Feature", properties: {}, geometry: { type: "Polygon", coordinates: r } })));
  }, cur.compared ??= {}),
  remove: () => confirmRemove(job),
});

/** Waits until a search that was told to stop has done so. */
async function stopped(id) {
  for (let i = 0; i < 60; i++) { if ((await api.getJob(id)).state === "done") return; await new Promise((r) => setTimeout(r, 1000)); }
  throw new Error("The search hasn't stopped yet, so the recording is still here. Delete it again in a while.");
}

function confirmRemove(job) {
  const d = h("dialog", { onclose: () => d.remove() }, h("h2", {}, "Delete this recording?"), h("p", {}, `“${job.file_name}” and its results will be removed from this computer. This can't be undone.`),
    h("p", { className: "row" }, h("button", { type: "button", className: "danger", onclick: async () => {
      try {
        d.close();
        if ((await api.remove(job.id)).stopping) { toast("Stopping its search first, then it is deleted"); await stopped(job.id); await api.remove(job.id); }
        spots.set(job.id, null); toast("Recording deleted"); if (location.hash === "#recordings") go(); else location.hash = "recordings"; }
      catch (e) { d.close(); toast(e.message); }
    } }, "Delete"), h("button", { type: "button", onclick: () => d.close() }, "Keep it")));
  document.body.append(d); d.showModal();
}

// ---- views ----
async function sampleData(id) {
  const s = SAMPLES.find((x) => x.id === id);
  const [data, blob] = await Promise.all([api.loadSample(id), api.audioBlob(`samples/${s.audio}.mp3`).catch(() => null)]);
  return { ...data, blob, id, title: s.title };
}
async function home(mine) {
  empty();
  const mineToo = engine ? await api.jobs().then((x) => x.jobs.slice(0, 3)).catch(() => []) : [];
  if (mine !== route) return;
  panel(welcome(mineToo));
  const data = await sampleData("two-passes");
  if (mine !== route) return;
  $("showing").hidden = false; // whatever is drawn here is a sample, moving or not
  await show(data);
  if (mine !== route) return;
  player.setSilent(true); player.loop = true; setSpeed(4); player.seek(150);
  if (still.matches) return;
  player.play();
  if (map.s.three) setTimeout(() => { if (mine === route && map.camera === "free") map.view("circle"); }, 1000);
}

/** One step of the guided look: an example with what to notice above it. */
async function tour(n, mine) {
  const [id, title, text] = TOUR[n - 1] || [], next = n < TOUR.length;
  if (!id) { location.hash = "samples"; return; }
  await example(id, mine, () => h("section", { id: "tour" }, h("p", { className: "file" }, `Step ${n} of ${TOUR.length}`), h("h2", {}, title), h("p", {}, text),
    h("p", { className: "row" }, h("a", { className: "button primary", href: next ? `#tour-${n + 1}` : "#new" }, next ? "Next" : "Locate your own recording"), n > 1 && h("a", { href: `#tour-${n - 1}` }, "Back"))));
}

async function example(id, mine, lead) {
  if (!SAMPLES.some((s) => s.id === id)) { location.hash = "samples"; return; }
  const data = await sampleData(id);
  if (mine !== route) return;
  const ready = show(data);
  repaint = () => panel(lead?.(), resultPanel(cur, { ...actions(), report }), !lead && h("section", {}, h("h2", {}, "About this sample"), madeOf(), h("p", {}, h("a", { href: "#samples" }, "See the other samples")))); repaint();
  await ready;
}

let swap = null;         // engine to choose once the form is filled in again
function newForm(mine, job) {
  empty(); timeline.load({}); player.load(null, 0);
  map.set({ showCoverage: true, picking: false });
  panel(form.el, !engine && h("p", { className: "note" }, "This page has no engine behind it, so it can show your recording but not locate it. Build it from the project's repository, run ", h("code", {}, "dopplerprint serve --open"), " and use the page that opens."));
  form.mounted();
  if (!job && form.reuse && !form.file) form.forget();
  if (job) { form.fill(job); if (swap) form.use(swap); swap = null; api.audioBlob(job.audio_url).then((b) => mine === route && preview(b, mine)).catch(() => {}); }
  else if (form.file) preview(form.file, mine);
  else if (!form.reuse) form.need([]);
  form.area();
  if (!form.file && !form.reuse) $("live").textContent = "Choose a recording to see its sound here.";
  if (!searched(form.values())) map.fit([[-124, 25], [-67, 49]], 30, 6);
}

let previews = 0;       // the newest preview wins, and a finished result beats any preview
async function preview(blob, mine = route) {
  const me = ++previews, stale = () => mine !== route || me !== previews;
  $("live").textContent = "Drawing the sound…";
  try {
    const spec = blob.size > DECODE_MAX ? null : await fromFile(blob, (k) => { if (!stale()) $("live").textContent = `Drawing the sound, ${Math.round(k * 100)}%`; });
    if (stale()) return;
    timeline.load({ spec, duration: spec?.t1 || 0 }); player.load(blob, spec?.t1 || 0);
    if (form.file === blob && form.el.isConnected) { form.saved(spec?.t1 || null); form.offer(!!spec && spec.t1 > 20); }
    $("live").textContent = spec ? "Lines that step down from left to right are aircraft going by." : "Too long to preview here. It can still be located.";
  } catch {
    if (!stale() && form.file === blob && form.el.isConnected) form.saved(null);
    if (!stale()) $("live").textContent = "This browser can't preview that format. The engine may still read it.";
  }
}

form.addEventListener("file", ({ detail: f }) => { if (f) preview(f); else { previews++; timeline.load({}); player.load(null, 0); $("live").textContent = ""; } });
form.addEventListener("part", ({ detail: on }) => {
  timeline.part = null;
  if (on) { timeline.part = [timeline.dur * 0.05, timeline.dur * 0.95]; form.part(timeline.part); if (phone.matches) $("dock").scrollIntoView({ block: "end" }); }
  timeline.draw();
});
form.addEventListener("partedge", ({ detail: i }) => { if (timeline.part) timeline.move(i, player.t); });
timeline.addEventListener("part", ({ detail: p }) => { if (form.el.isConnected) form.part(p); });
form.addEventListener("pickarea", () => { map.set({ picking: true }); toast("Click the map where the recording was made"); if (phone.matches) $("stage").scrollIntoView(); });
form.addEventListener("area", ({ detail: { center, km } }) => {
  if (!form.el.isConnected) return;
  map.area(center, km * 1000);
  if (center) map.fit([[center[0] - km / 85, center[1] - km / 111], [center[0] + km / 85, center[1] + km / 111]], 50, 13);
});
form.addEventListener("locate", async ({ detail: { file, reuse, cut: part, spot, form: f } }) => {
  if (!engine) { form.error("There is no engine behind this page. See the note below."); return; }
  form.busy(part ? "Cutting…" : file ? "Uploading…" : "Starting…");
  const chosen = file;
  try {
    if (part) { file = await cut(file, ...part); f = { ...f, start: later(f.start, part[0]) }; form.busy("Uploading…"); }
    const job = file ? await api.upload(file, f, (k) => { $("upload").value = k; }) : await api.rerun(reuse, f);
    const at = spot || (reuse && spots.get(reuse)); if (at) spots.set(job.id, spot || [at.lon, at.lat]);
    // Another recording chosen meanwhile stays, and so does its page.
    if (form.taking || form.file !== chosen || form.reuse !== reuse) { toast(`${job.file_name} is being searched. It is under My recordings.`); return; }
    form.file = null; form.reuse = job.id;
    location.hash = `job-${job.id}`;
  } catch (e) { form.error(e.message); }
  finally { form.busy(""); }
});

let stopping = null;
function progressPanel(job) {
  const last = job.events.at(-1), at = STAGES.findIndex(([k]) => k === job.events.findLast((e) => STAGES.some(([s]) => s === e.stage))?.stage);
  const seen = new Set(job.events.map((e) => e.stage));
  const long = job.events.findLast((e) => e.stage === "long");
  const first = job.state === "running" && job.events.findLast((e) => e.at);
  const skipped = (k, i) => i < at && !seen.has(k);
  return [h("p", { className: "file" }, job.file_name),
    h("h1", {}, job.state === "queued" ? "Waiting its turn" : "Working on it"),
    h("p", { role: "status" }, job.state === "queued" ? (job.ahead ? `${job.ahead} other recording${job.ahead > 1 ? "s are" : " is"} first.` : "Starting now.") : sentence(last?.message || "Starting")),
    h("progress", { max: 1, "aria-label": "Progress", ...(last?.fraction != null ? { value: last.fraction } : {}) }),
    first && h("div", { className: "note", id: "first-match" }, h("strong", {}, "First match, still checking"),
      h("p", {}, `The best match so far is near ${first.at.lat.toFixed(4)}, ${first.at.lon.toFixed(4)}. It is on the map with a question mark. Don't rely on it yet: if flights from other times fit as well, it will be turned down.`)),
    h("ol", { className: "steps" }, STAGES.map(([k, name, text], i) => (skipped(k, i) || (k === "nationwide" && (job.form.near || job.form.claim)) ? null
      : h("li", { className: i < at ? "done" : i === at ? "now" : "" }, h("strong", {}, name), h("span", {}, text))))),
    long && h("p", {}, sentence(long.message)),
    h("p", { className: "hint" }, "You can leave this page. The search carries on, and the result will be under My recordings."),
    job.state === "running" && h("p", {}, h("button", { type: "button", disabled: stopping === job.id, onclick: async (e) => {
      e.target.disabled = true; stopping = job.id;
      try { await api.remove(job.id); } catch (x) { stopping = null; toast(x.message); }
    } }, stopping === job.id ? "Stopping…" : "Stop this search"))];
}

async function openJob(id, mine) {
  let wait = 700, drawnArea = false, pinned = "";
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
      drawnArea = true; empty(); timeline.load({}); player.load(null, 0); map.set({ showCoverage: false });
      form.el.isConnected || panel(); api.audioBlob(job.audio_url).then((b) => mine === route && !cur && preview(b, mine)).catch(() => {});
      const s = searched(job.form);
      if (s) { const { center: [lng, lat], km } = s; map.area(s.center, km * 1000); map.fit([[lng - km / 85, lat - km / 111], [lng + km / 85, lat + km / 111]], 50, 13); }
    }
    const first = job.state === "running" && job.events.findLast((e) => e.at)?.at;
    if (first && pinned !== `${first.lat} ${first.lon}`) { pinned = `${first.lat} ${first.lon}`; map.pin("guess", "guess", [first.lon, first.lat], { label: "First match, still checking" }); }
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
  const whole = { ...data, truth: spots.get(job.id), blob, job, id: job.id, title: job.file_name };
  // Without an answer the first possible match is on show, else the answer.
  let chosen = null;
  const open = async (rank) => { const d = await api.loadPossible(job, rank); return { ...whole, ...d, possible: rank }; };
  let picks = 0; // the newest choice wins, however long an earlier one takes to load
  const choose = async (rank, focus) => {
    const me = ++picks, stale = () => mine !== route || me !== picks;
    let next = whole;
    try { if (rank) next = await open(rank); } catch (e) { if (!stale()) toast(e.message); return; }
    if (stale()) return;
    chosen = rank ? { rank, report: next.result } : null; player.pause();
    const drawn = show(next); repaint(); if (focus) $(`possible-tab-${rank}`)?.focus();
    await drawn;
  };
  let first = whole;
  if (data.result?.status !== "found" && !narrowed(data.result) && data.result?.possible?.length) {
    try { first = await open(data.result.possible[0].rank); chosen = { rank: first.possible, report: first.result }; } catch (e) { console.warn("possible match:", e.message); }
    if (mine !== route) return;
  }
  const ready = show(first);
  const main = data.result;
  repaint = () => panel(data.missing.length > 0 && h("p", { className: "note", role: "status" }, `Some of this result couldn't be read: ${data.missing.join(", ")}. Run it again to rebuild ${data.missing.length > 1 ? "them" : "it"}.`), resultPanel(cur.possible ? { ...cur, result: main } : cur, { ...actions(job), possible: choose }, chosen));
  repaint();
  const picked = new Set((job.form.also || []).map((a) => a.id));
  const together = async (also) => {
    try { location.hash = `job-${(await api.rerun(job.id, { ...job.form, days: null, engine: null, also })).id}`; } catch (e) { toast(e.message); }
  };
  const more = (all) => {
    const p = mine === route && job.outcome.status !== "error" && partners(job, all, picked, together);
    if (p) ($("check") || $("panel").lastElementChild.previousElementSibling).before(p);
    const o = mine === route && !(chosen && answer(main)) && others(job, all, distance); if (o) $("panel").lastElementChild.previousElementSibling.before(o);
  };
  allJobs(job).then((all) => { if (mine !== route) return; const plain = repaint; more(all); repaint = () => { plain(); more(all); }; }).catch((e) => console.warn("other searches:", e.message));
  await ready;
}

/** The curve viewer, for a finished recording or a bundled example. */
async function curves(id, mine) {
  empty(); timeline.load({}); player.load(null, 0);
  const sample = /^example-(.+)$/.exec(id)?.[1], s = SAMPLES.find((x) => x.id === sample);
  if (sample && !s) { location.hash = "samples"; return; }
  let sound, open;
  if (s) {
    sound = `samples/${s.audio}.mp3`;
    open = { title: s.title, back: `#example-${s.id}`, trace: await api.loadSample(`${s.audio}-trace`) };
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
let asking = false; // a second press would start a second search
tracer.addEventListener("search", async ({ detail }) => {
  if (asking) return;
  asking = true;
  try { location.hash = `job-${(await api.rerun(tracedJob.id, { ...tracedJob.form, settings: null, passes: null, ...detail })).id}`; }
  catch (e) { toast(e.message); }
  finally { asking = false; }
});

/** The recordings made after `job`'s sound was first uploaded: every search of it is among them. */
async function allJobs(job) {
  const first = job.source || job.id; let { jobs } = await api.jobs();
  while (jobs.length && jobs.at(-1).id > first) { const next = (await api.jobs(jobs.at(-1).id)).jobs; if (!next.length || next.at(-1).id >= jobs.at(-1).id) break; jobs = [...jobs, ...next]; }
  return jobs;
}

async function recordings(mine) {
  empty(); timeline.load({}); player.load(null, 0); map.set({ showCoverage: false, picking: false });
  if (!engine) { panel(h("h1", {}, "My recordings"), h("p", {}, "Recordings you locate are kept on your own computer. This page has no engine behind it, so there is nothing to list."), h("p", {}, h("a", { className: "button", href: "#samples" }, "See samples"))); return; }
  let { jobs, total } = await api.jobs();
  if (mine !== route) return;
  if (!jobs.length) {
    panel(h("h1", {}, "My recordings"), h("p", {}, "Nothing here yet. Recordings you locate are listed here, newest first, and stay on this computer."), h("p", { className: "row" }, h("a", { className: "button primary", href: "#new" }, "Locate a recording"), h("a", { className: "button", href: "#samples" }, "See samples")), h("p", { className: "hint" }, "Samples are finished results to look around in before you have one of your own."));
    return;
  }
  let pins = [], settle = 0, first = true;
  const kept = {};
  const draw = () => panel(h("h1", {}, "My recordings"), library(jobs, {
    more: async () => {
      const next = await api.jobs(jobs.at(-1).id).catch((e) => toast(e.message));
      if (!next || mine !== route) return;
      jobs = [...jobs, ...next.jobs]; total = next.jobs.length ? next.total : jobs.length;
      const top = $("panel").scrollTop, at = document.activeElement?.id; draw();
      $("panel").scrollTop = top; ($(at === "find" ? at : "older") || $("panel")).focus({ preventScroll: true });
    },
    remove: confirmRemove,
    show: (list) => {
      pins.forEach((id) => map.unpin(id)); pins = [];
      const at = list.map((j) => [j, spotOf(j)]).filter(([, p]) => p);
      for (const [j, p] of at) { pins.push(`job-${j.id}`); map.pin(`job-${j.id}`, "job", p, { label: j.file_name, onclick: () => { location.hash = `job-${j.id}`; } }); }
      $("live").textContent = at.length ? `${at.length} located recording${at.length > 1 ? "s" : ""} on the map. Choose one to open it.` : "Located recordings appear on the map.";
      // The list changes with every letter typed in the search box, so move the map once it settles.
      clearTimeout(settle); settle = setTimeout(() => { if (mine !== route) return; if (at.length) map.fit(at.map(([, p]) => p), phone.matches ? 50 : 110, 13); else map.fit([[-124, 25], [-67, 49]], 30, 6); }, first ? 0 : 500); first = false;
    },
    point: (j) => { for (const [id, m] of map.pins) m.getElement().classList.toggle("on", !!j && id === `job-${j.id}`); },
  }, total, kept));
  draw();
}

// ---- a plane from several microphones ----
/** The microphones filled in so far, each on a pin that can be dragged. */
function micPins() {
  for (const m of plane.mics) {
    const pin = map.pins.get(`mic${m.i}`);
    if (pin && m.at) pin.setLngLat(m.at); else map.pin(`mic${m.i}`, "mic", m.at, { label: `Mic ${m.i + 1}`, drag: (p) => plane.put(p, m) });
  }
}
const frameMics = () => { const at = plane.mics.filter((m) => m.at).map((m) => m.at); if (at.length) map.fit(at, phone.matches ? 60 : 160, 14); };
plane.addEventListener("places", () => { if (plane.el.isConnected) micPins(); });
for (const m of plane.mics) m.place.addEventListener("change", frameMics);
plane.addEventListener("pickplace", () => { map.set({ picking: true }); toast(`Click where recording ${plane.picking.i + 1} was made`); if (phone.matches) $("stage").scrollIntoView(); });
plane.addEventListener("found", () => { if (plane.el.isConnected) location.hash = "plane-result"; else toast("The plane's path is ready under Find a plane"); });

async function planes(id, mine) {
  const answer = id === "example" ? { ...await api.loadSample("plane"), blob: await api.audioBlob("samples/plane.mp3").catch(() => null), title: "Simulated example" } : id && plane.answer;
  if (mine !== route) return;
  if (id && !answer) { location.hash = "plane"; return; }
  empty(); timeline.load({}); player.load(null, 0); map.set({ showCoverage: false, picking: false });
  if (!answer) {
    panel(plane.el, plane.answer && h("p", {}, h("a", { href: "#plane-result" }, "See the last result again"))); plane.mounted(engine); micPins(); frameMics();
    $("live").textContent = "The first recording appears here with the result.";
    return;
  }
  await showPlane(answer, 0, mine);
}
/** Draws one flight and plays it with the first recording. With several that fit, the others are drawn like flights that weren't matched. */
async function showPlane(answer, which, mine) {
  const { result: r, blob, title } = answer, START = 1e6; // only differences of time count here
  repaint = () => panel(planePanel(answer, which, async (i) => { player.pause(); const done = showPlane(answer, i, mine); $(`plane-flight-${i}`)?.focus(); await done; }));
  if (!r.flights.length) { repaint(); return; }
  previews++; map.clear(); test = null; measured = []; pass = -1; closeTool();
  const at = r.recordings.map((m) => [m.lon, m.lat]), f = r.flights[which], line = (x) => ({ type: "LineString", coordinates: x.track });
  const flights = r.flights.map((x, i) => new Flight({ properties: { id: i, times: x.times.map((t) => START + t), engine: "piston" }, geometry: line(x) }));
  cur = { plane: at, flat: f.height_m === null, several: r.status !== "found", title, result: { duration_s: r.duration_s }, mic: at[0], start: START, ground: 0, flights: [flights[which]],
    events: [{ matched: true, flight_id: which, t_cpa_s: r.recordings[0].closest_s, curve: { harmonic: r.curve.harmonic, fit: r.curve.fit, ridge: r.curve.fit } }] };
  const me = cur;
  map.set({ showCoverage: false, picking: false });
  map.put("tracks", r.flights.map((x, i) => ({ type: "Feature", properties: { hit: i === which, id: i }, geometry: line(x) })));
  map.put("region", [{ type: "Feature", properties: {}, geometry: { type: "Polygon", coordinates: [f.region] } }]);
  map.paths(at[0], 0, flights.map((flight, i) => ({ flight, hit: i === which })), [START, START + r.duration_s]);
  at.forEach((p, i) => map.pin(`mic${i}`, "mic", p, { label: `Mic ${answer.numbers?.[i] ?? i + 1}` }));
  viewable(!cur.flat); frame(); repaint();
  timeline.load({ events: cur.events, duration: r.duration_s }); player.load(blob, r.duration_s); player.tone = toneOf(cur.events); player.emit("state");
  chart(); dock(); player.seek(Math.max(0, f.times[0] + 0.5)); // the path is only known from where it was first heard
  let spec = null; try { spec = blob && blob.size <= DECODE_MAX ? await fromFile(blob) : null; } catch (e) { console.warn("spectrogram:", e); }
  if (mine !== route || cur !== me) return;
  timeline.spec = spec; timeline.draw();
}

// ---- tools ----
function closeTool() {
  tool = null; $("card").hidden = true; test = null; map.unpin("test"); timeline.extra = null; map.measure([]);
  document.querySelectorAll("#tools [data-tool]").forEach((b) => b.dataset.tool !== "recentre" && b.setAttribute("aria-pressed", false));
}
/** Closes the open tool and redraws what it had drawn over. */
const dropTool = () => { closeTool(); timeline.draw(); chart(); flyNow(); };
const card = (...kids) => { $("card").replaceChildren(...kids.flat(Infinity).filter(Boolean)); $("card").hidden = false; };
const check = (key, label, title) => h("label", { className: "check" }, h("input", { type: "checkbox", checked: map.s[key], onchange: (e) => map.set({ [key]: e.target.checked }) }), h("span", {}, label, h("small", {}, title)));

const TOOLS = {
  layers() {
    const n = cur?.events?.length || 0;
    card(h("h2", {}, "Layers"),
      h("fieldset", {}, h("legend", {}, "Background"), [["chart", "Chart"], ["terrain", "Terrain"], ["imagery", "Aerial photos"]].map(([v, t]) => h("label", { className: "check" }, h("input", { type: "radio", name: "base", checked: map.s.base === v, disabled: (v !== "chart" && !map.s[v]) || (v === "terrain" && !map.s.online), onchange: () => map.set({ base: v }) }), h("span", {}, t))),
        !map.s.online ? h("p", { className: "hint" }, "Offline: only the chart around the samples is available.")
          : (!map.s.terrain || !map.s.imagery) && h("p", { className: "hint" }, `${[!map.s.terrain && "Terrain", !map.s.imagery && "Aerial photos"].filter(Boolean).join(" and ")} can't be reached right now.`)),
      check("heat", "Likelihood", "How well each spot explains the sound"), check("region", "90% region", "Should hold the true spot 9 times in 10"), check("tracks", "Flights", "Blue is matched, grey is everything else nearby"),
      map.s.three && [check("hills", "Raise likelihood", "Likelier spots stand taller"),
        h("label", {}, "Heights", h("select", { id: "stretch", onchange: (e) => { prefs.set("stretch", +e.target.value); map.set({ stretch: +e.target.value }); } }, [[1, "true to scale"], [2, "twice as tall"], [4, "four times as tall"]].map(([v, t]) => new Option(t, v, false, v === map.s.stretch))))],
      cur?.geojson && h("label", {}, "Show spots within ", h("output", { id: "win" }, `${window_} points of the best`), h("input", { type: "range", id: "window", min: 5, max: 80, step: 5, value: window_, oninput: (e) => { window_ = +e.target.value; $("win").textContent = `${window_} points of the best`; heat(); } })),
      cur?.geojson && n > 1 && h("label", {}, "Evidence from", h("select", { id: "pass", onchange: (e) => { pass = +e.target.value; heat(); } }, new Option("all passes together", -1), cur.events.map((e, i) => (e.matched ? new Option(`pass ${i + 1} only`, i, false, i === pass) : null)).filter(Boolean))));
  },
  try() {
    if (!cur?.flights.length || cur.plane) { card(h("h2", {}, "Try a spot"), h("p", {}, "Open a located recording first. Then you can drag a pin and see what a microphone there would have heard.")); return; }
    const out = h("p", { className: "readout", role: "status" });
    const move = (p) => {
      test = p;
      const e = cur.events.filter((x) => x.matched && x.curve), rows = e.map((x) => {
        const f = flightOf(x);
        return f && [predict(f, x.curve.ridge, cur.start, p, cur.ground), predict(f, x.curve.ridge, cur.start, cur.mic, cur.ground)];
      }).filter((r) => r && r[0] && r[1]);
      timeline.extra = rows.length ? rows.flatMap((r) => [...r[0].curve]) : null;
      timeline.draw(); chart();
      const mean = (k) => rows.reduce((a, r) => a + r[k].miss, 0) / rows.length;
      out.textContent = rows.length ? `${metresText(distance(p, cur.mic))} from the ${cur.possible ? "possible spot" : "answer"}. The pitch here would miss the recording by ${mean(0).toFixed(1)} Hz on average. At ${cur.possible ? "that spot" : "the answer"} it misses by ${mean(1).toFixed(1)} Hz.` : "No matched pass reaches this spot.";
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
    measured = cur?.mic && !cur.plane ? [cur.mic] : [];
    const out = h("p", { className: "readout", role: "status" }, measured.length ? "Click a point to measure from the answer." : "Click two points.");
    this.click = (p) => {
      measured = measured.length ? [measured[0], p] : [p];
      const d = map.measure(measured);
      out.textContent = d === null ? "Now click the second point." : `${metresText(d)}${cur?.mic && !cur.plane && measured[0] === cur.mic ? ` from the ${cur.possible ? "possible spot" : "answer"}` : ""}.`;
    };
    map.measure(measured);
    card(h("h2", {}, "Measure"), h("p", {}, "Know where it was really recorded? Click there to see how far off the answer is."), out,
      h("button", { type: "button", onclick: () => { measured = []; map.measure([]); out.textContent = "Click two points."; } }, "Start from another point"));
  },
  save() {
    const name = (cur?.title || "map").replace(/\.[^.]+$/, ""), run = (f) => async () => { try { await f(); } catch (e) { toast(e.message); } };
    card(h("h2", {}, "Save this view"), h("p", {}, "Saves what the map shows now, with the answer and the map credits underneath."),
      h("button", { type: "button", id: "save-picture", onclick: run(async () => { await picture(map, words, name); toast("Picture saved"); }) }, "Save a picture"),
      canFly && canFilm() && [h("p", {}, "Or film the flyover from here on, at the speed you play it. Choose a camera first."),
        h("button", { type: "button", id: "film", onclick: run(async () => {
          if (filming) { await stopFilm(); return; }
          if (player.t >= player.dur) player.seek(0);
          filming = film(map, words, name, player.stream()); player.loop = false; player.play(); filmSign(); TOOLS.save();
        }) }, filming ? "Stop and save the film" : "Film the flyover"), filming && h("p", { id: "film-on", role: "status" }, "Filming. Pausing the flyover pauses the film. It stops by itself at the end.")]);
  },
};
let filming = null;     // the film being made: {pause, resume, stop}
/** While filming, the Save button says so wherever the page is, and stops it. */
function filmSign() { const b = document.querySelector('#tools [data-tool="save"]'); b.textContent = filming ? "Stop filming" : "Save"; b.classList.toggle("on-air", !!filming); $("only").disabled = !!filming; }
async function stopFilm() {
  const f = filming; filming = null; filmSign();
  if (!f) return;
  try { await f.stop(); toast("Film saved"); } catch (e) { toast(e.message); }
  if (tool === "save") TOOLS.save();
}
player.addEventListener("state", () => { if (!filming) return; if (player.playing) filming.resume(); else if (player.t >= player.dur) stopFilm(); else filming.pause(); });
/** What a saved picture says under the map. */
const words = () => ({
  title: cur?.plane && cur.several ? "One of several paths that fit the sound, and it can't tell which. Tested on simulated planes only" : cur?.plane ? "A plane's path from the sound at known places. Tested on simulated planes only" : cur?.possible ? `Possible, not confirmed: ${coordText(cur.mic[1], cur.mic[0])}` : cur?.mic ? `Recorded near ${coordText(cur.mic[1], cur.mic[0])}` : cur?.result ? "Can't tell where this was recorded" : "DopplerPin",
  line: [cur?.id && "Sample, not a recording of yours", cur?.title, cur?.result?.confidence && `confidence ${cur.result.confidence.level}`, dayFirst(cur?.result?.clock?.start_utc)].filter(Boolean).join(", "), note: $("callout").textContent,
});
$("wide").onclick = () => {
  const on = document.body.classList.toggle("wide");
  $("wide").setAttribute("aria-pressed", on); $("wide").textContent = on ? "Show details" : "Hide details";
};
$("tools").addEventListener("click", (e) => {
  const b = e.target.closest("button"), t = b?.dataset.tool;
  if (!t) return;
  if (t === "recentre") { frame(); return; }
  if (t === "save" && filming) { stopFilm(); return; }
  const was = tool;
  dropTool();
  if (was === t) return;
  tool = t; b.setAttribute("aria-pressed", true); TOOLS[t]();
});
map.addEventListener("pick", ({ detail: p }) => {
  if (map.s.picking && plane.el.isConnected) { map.set({ picking: false }); plane.put(p); if (phone.matches) plane.picking.place.scrollIntoView({ block: "center" }); return; }
  if (map.s.picking && form.el.isConnected) { map.set({ picking: false }); form.setCenter(p); return; }
  if (tool && TOOLS.click && tool !== "layers") TOOLS.click(p);
});
map.addEventListener("cell", ({ detail: d }) => {
  $("tip").hidden = !d;
  if (!d) return;
  $("tip").textContent = `Match score ${Math.round(d.p.score)}, ${heightText(d.p.step)} square${d.p.in90 ? ", inside the 90% region" : ""}`;
  $("tip").style.setProperty("left", `${d.at.x + 14}px`); $("tip").style.setProperty("top", `${d.at.y + 14}px`);
});

// ---- settings ----
const KEYS = [["Space", "play or pause"], ["← →", "five seconds back or on"], ["V", "map or 3D"], ["F", "follow the plane"], ["M", "look from the microphone"], ["C", "circle the spot"], ["D", "show or hide the details"], ["Esc", "close a tool or leave a camera"]];
$("settings").onclick = () => {
  const pick = (key, label, rows, off = false) => h("fieldset", {}, h("legend", {}, label), h("div", { className: "seg" }, rows.map(([v, t]) => h("button", { type: "button", disabled: off, "data-pref": `${key}-${v}`, "aria-pressed": String(prefs.get(key) === v),
    onclick: (e) => { prefs.set(key, v); const me = e.currentTarget; for (const b of me.parentNode.children) b.setAttribute("aria-pressed", b === me); } }, t))));
  const d = h("dialog", { className: "settings", onclose: () => d.remove(), onclick: (e) => { if (e.target === d) d.close(); } }, h("h2", {}, "Settings"),
    pick("units", "Units", [["metric", "Metres and km/h"], ["us", "Feet, miles and knots"]]),
    pick("theme", "Colours", [["auto", "Like my system"], ["light", "Day"], ["dark", "Night"]]),
    engine && h("section", { id: "runs-on" }, h("h2", {}, "Where searches run"),
      pick("light", "Light work", [["cpu", ["Processor", h("small", {}, "Recommended")]], ["card", "Graphics card"]], !engine.card),
      pick("heavy", "Heavy work", [["cpu", "Processor"], ["card", ["Graphics card", h("small", {}, "Recommended")]]], !engine.card),
      h("p", { className: "hint" }, engine.card ? `Your card is ${engine.card}. A search has light and heavy parts, so one search can use both. The answer is the same either way. Light work on the card with heavy work on the processor was slower than no card when we timed it. Some matching always runs on the processor.`
        : "No NVIDIA graphics card that can be used was found on this computer, so the processor does everything.")),
    h("section", {}, h("h2", {}, "Keyboard"), h("dl", {}, KEYS.map(([k, t]) => [h("dt", {}, h("kbd", {}, k)), h("dd", {}, t)]))),
    h("p", { className: "row" }, h("button", { type: "button", onclick: () => d.close() }, "Done")));
  document.body.append(d); d.showModal();
};
prefs.addEventListener("change", ({ detail: k }) => {
  if (k === "theme") { applyTheme(); timeline.draw(); profile.draw(); tracer.draw(); }
  if (k === "units") { profile.draw(); flyNow(); if (tool === "layers") TOOLS.layers(); again(); map.units(); form.units(); several.units(); }
});

/** Writes the result again in other units, with the page left as it is. */
function again() {
  if (!repaint || !cur) return;
  const p = $("panel"), at = p.scrollTop, open = [...p.querySelectorAll("details")].map((d) => d.open);
  repaint(); p.querySelectorAll("details").forEach((d, i) => { d.open = !!open[i]; }); p.scrollTop = at;
}
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => { timeline.draw(); profile.draw(); tracer.draw(); });

// ---- whole-page behaviour ----
/** Several files go to the page that searches them one after another. */
function many({ files, cut }) { if (!several.el.isConnected) location.hash = "several"; if (engine) several.engine = engine; several.add(files, cut); }
form.addEventListener("several", (e) => many({ files: e.detail }));
addEventListener("dragover", (e) => { e.preventDefault(); document.body.classList.add("over"); });
addEventListener("dragleave", (e) => { if (!e.relatedTarget) document.body.classList.remove("over"); });
addEventListener("drop", (e) => {
  e.preventDefault(); document.body.classList.remove("over");
  const f = e.dataTransfer.files[0], { folder, files } = dropped(e.dataTransfer);
  if (!f && !folder) return;
  if (plane.el.isConnected) { files.then(({ files: all }) => plane.add(all)); return; }
  if (folder || e.dataTransfer.files.length > 1 || several.el.isConnected) { files.then(many); return; }
  if (!form.el.isConnected) { form.reuse = null; location.hash = "new"; setTimeout(() => form.choose(f), 50); } else form.choose(f);
});
addEventListener("keydown", (e) => {
  if (e.ctrlKey || e.metaKey || e.altKey || document.querySelector("dialog[open]")) return;
  // Letters work wherever nothing is being typed. Space and the arrows are left to a control or map that uses them itself.
  const typing = e.target.closest('textarea,input:not([type="range"],[type="checkbox"],[type="radio"])'), taken = e.target.closest("input,select,textarea,button,a,summary");
  if (typing) return;
  if (e.key === "Escape") {
    if (!$("page").hidden) location.hash = "home"; else if (tracer.pen) tracer.drawing(false); else if (tool) dropTool(); else if (map.camera !== "free") map.view("free"); else dropTool();
  }
  const arrow = e.key === "ArrowLeft" || e.key === "ArrowRight";
  if (e.key === " " && !taken) { e.preventDefault(); if (!e.repeat) $("play").click(); }
  if (arrow && player.dur && !e.target.closest("input,select,.maplibregl-canvas-container,.chart")) { e.preventDefault(); player.seek(player.t + (e.key === "ArrowLeft" ? -5 : 5)); }
  if (e.repeat || (e.target.closest("select") && e.key.length === 1)) return; // a list jumps to the entry with that letter
  const key = e.key.toLowerCase(), cam = { f: "follow", m: "listen", c: "circle" }[key];
  if (key === "d" && !phone.matches) $("wide").click();
  if (key === "v" && canFly) $("tools").querySelector(`[data-view=${map.s.three ? "map" : "3d"}]`).click();
  if (cam && map.s.three) $("cams").querySelector(`[data-cam=${map.camera === cam ? "free" : cam}]`).click();
});

async function go() {
  const mine = ++route, name = location.hash.slice(1) || "home", [view, ...rest] = name.split("-"), id = rest.join("-");
  if (!["job", "example", "tour"].includes(view) && document.body.classList.contains("wide")) $("wide").click();
  stopFilm(); repaint = null; player.pause(); normal(); $("live").textContent = "";
  const tab = TAB[view] || (view === "trace" ? (/^example-/.test(id) ? "samples" : "recordings") : "home"), above = strip(view, id);
  $("strip").hidden = !above; $("strip").className = above?.sample ? "sample" : ""; $("strip").replaceChildren(...(above?.kids || []).filter(Boolean)); $("showing").hidden = $("blank").hidden = true;
  document.title = NAMES[view] ? `${NAMES[view]} - DopplerPin` : "DopplerPin";
  if (phone.matches) scrollTo(0, 0);
  document.querySelectorAll("nav a").forEach((a) => { if (a.hash === `#${tab}`) a.setAttribute("aria-current", "page"); else a.removeAttribute("aria-current"); });
  const guide = view === "guide" || view === "how", list = view === "several", page = guide || list || view === "samples";
  $("page").hidden = !page; $("trace").hidden = view !== "trace"; tracer.close(); document.body.dataset.view = guide ? "guide" : NAMES[view] === undefined ? "home" : view;
  if (page) {
    const sheet = guide ? guidePage() : list ? several.el : samplesPage(); $("page").replaceChildren(sheet); $("page").scrollTop = 0; $("page").setAttribute("aria-label", NAMES[view]);
    panel(guide && [h("h2", {}, "On this page"), h("ul", { className: "list" }, [...sheet.querySelectorAll("h2")].map((x) => h("li", {}, h("button", { type: "button", onclick: () => x.scrollIntoView({ behavior: still.matches ? "auto" : "smooth" }) }, h("strong", {}, x.textContent)))))]);
    if (list) several.mounted(engine, () => mine !== route);
    return;
  }
  try {
    if (view === "new") newForm(mine);
    else if (view === "plane") await planes(id, mine);
    else if (view === "recordings") await recordings(mine);
    else if (view === "example") await example(id, mine);
    else if (view === "tour") await tour(+id, mine);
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
  engine = await api.info().catch(() => null); form.phone.show(engine?.phone);
  if (engine) form.maxUpload = engine.max_upload_bytes;
  $("engine").textContent = engine ? `Engine ${engine.version} ready` : "Preview, no engine";
  $("engine").className = engine ? "ok" : "";
  await Promise.all([map.ready, base]);
  map.goOnline().then(() => { if (tool === "layers") TOOLS.layers(); });
  go();
}
start();
