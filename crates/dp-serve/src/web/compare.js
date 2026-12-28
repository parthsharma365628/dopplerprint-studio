// Another program's answer beside this one: how far apart they are and whether each lies in the other's region.
import { h } from "./dom.js";
import { distance, circle } from "./flight.js";
import { coordText, metresText } from "./explain.js";

const num = (v) => (v === null || v === "" || typeof v === "boolean" ? NaN : Number(v));
const valid = (p) => p.every(Number.isFinite) && Math.abs(p[1]) <= 90 && Math.abs(p[0]) <= 180;
const PLACES = ["location", "answer", "estimate", "best", "position", "result", "properties", "point"];

const GAVE = /^(found|ok|success|located|done)$/i;
/** The program's own word for having no answer, wherever it keeps its answer, or null. A spot beside it is only what it turned down. */
function refused(o, deep = 3) {
  if (!o || typeof o !== "object" || Array.isArray(o)) return null;
  if (typeof o.status === "string" && !GAVE.test(o.status)) return o.status;
  if (o.reliable === false || o.found === false) return "it calls its spot unreliable";
  for (const k of deep ? PLACES : []) { const why = refused(o[k], deep - 1); if (why) return why; }
  return null;
}

/** [lng, lat] written in an object under the usual names, or in one of the places programs keep it. */
function spot(o, deep = 3) {
  if (!o || typeof o !== "object" || Array.isArray(o)) return null;
  const p = [num(o.lon ?? o.lng ?? o.long ?? o.longitude ?? o.lon_deg ?? null), num(o.lat ?? o.latitude ?? o.lat_deg ?? null)];
  if (valid(p)) return p;
  for (const k of deep ? PLACES : []) { const q = spot(o[k], deep - 1); if (q) return q; }
  return null;
}

/**
 * What someone else's answer says, from coordinates, JSON or GeoJSON: {at: [lng, lat] | null, rings: [polygon rings], said}.
 * `said` is the program's own word when it gave no answer. Throws with a sentence when nothing can be read from it.
 */
export function read(text) {
  const m = /^\s*(-?\d+(?:\.\d+)?)\s*[, ]\s*(-?\d+(?:\.\d+)?)\s*$/.exec(text);
  if (m) { const at = [+m[2], +m[1]]; if (!valid(at)) throw new Error("Those coordinates aren't on Earth. Write latitude first."); return { at, rings: [], said: null }; }
  let o;
  try { o = JSON.parse(text); } catch { throw new Error("Give coordinates as latitude, longitude, or a JSON or GeoJSON file."); }
  if (o?.type === "FeatureCollection" || o?.type === "Feature") {
    const all = (o.features || [o]).filter((f) => f?.geometry), kind = (f) => f.properties?.kind, own = all.some((f) => kind(f) === "candidate");
    // Our own map layers hold thousands of squares; only the best candidate and its region count.
    const points = all.filter((f) => f.geometry.type === "Point" && (!own || (kind(f) === "candidate" && f.properties.rank === 1))), areas = all.filter((f) => /Polygon$/.test(f.geometry.type) && (!own || kind(f) === "region"));
    const at = points.length === 1 ? points[0].geometry.coordinates.slice(0, 2).map(Number) : null;
    if (own && !areas.length) return { at: null, rings: [], said: "no region, so no answer" };
    const why = refused(o.run) || refused(o.properties) || (points.length === 1 && refused(points[0].properties, 0));
    if (why) return { at: null, rings: [], said: why };
    if (!at || !valid(at)) throw new Error(points.length > 1 ? "That file has more than one point, so there is no telling which is the answer." : "There is no point in that file.");
    return { at, rings: areas.flatMap((f) => (f.geometry.type === "Polygon" ? [f.geometry.coordinates] : f.geometry.coordinates)), said: null };
  }
  const why = refused(o);
  if (why) return { at: null, rings: [], said: why };
  const at = spot(o);
  if (!at) throw new Error("No latitude and longitude could be found in that file.");
  const km = num(o.radius_km ?? o.error_radius_km ?? (o.radius_m == null ? null : o.radius_m / 1000));
  return { at, rings: km > 0 && km < 1000 ? [[circle(at, km * 1000)]] : [], said: null };
}

/** Whether [lng, lat] lies in any of the polygons, holes left out. */
export function inside(p, polygons) {
  const ring = (r) => { let odd = false; for (let i = 0, j = r.length - 1; i < r.length; j = i++) if (r[i][1] > p[1] !== r[j][1] > p[1] && p[0] < (r[j][0] - r[i][0]) * (p[1] - r[i][1]) / (r[j][1] - r[i][1]) + r[i][0]) odd = !odd; return odd; };
  return polygons.some(([outer, ...holes]) => ring(outer) && !holes.some(ring));
}

/** `mine` is {at, rings} of this result, `at` null when it has no answer. Gives {verdict: "agree" | "disagree" | "unknown", text}. */
export function judge(mine, other) {
  if (!mine.at || !other.at) return { verdict: "unknown", text: !mine.at ? "This search gave no answer, so there is nothing to compare." : `The other program gave no answer either way (${other.said}), so it neither supports nor contradicts this one.` };
  const d = distance(mine.at, other.at), apart = `The two spots are ${metresText(d)} apart.`, a = inside(other.at, mine.rings), b = inside(mine.at, other.rings);
  if (!mine.rings.length && !other.rings.length) return { verdict: "unknown", text: `${apart} Neither answer has a region, so whether that is close enough can't be said.` };
  if (a || b) return { verdict: "agree", text: `${apart} ${a && b ? "Each lies in the other's region." : a ? "The other spot lies in this answer's 90% region." : "This spot lies in the other answer's region."}` };
  return { verdict: "disagree", text: `${apart} ${mine.rings.length && other.rings.length ? "Neither lies in the other's region" : mine.rings.length ? "The other spot lies outside this answer's 90% region" : "This spot lies outside the other answer's region"}, so at least one is probably wrong.` };
}

const HEAD = { agree: "They agree", disagree: "They disagree", unknown: "Can't tell" };

/**
 * The section of a result. `on(other | null, name)` draws the other answer on the map. `kept` holds what was compared last,
 * so the section can be written again.
 */
export function comparison(mine, on, kept) {
  const out = h("div", { role: "status", id: "compared" }), name = h("input", { id: "other-name", autocomplete: "off", placeholder: "Another program", maxLength: 40, value: kept.name || "" });
  const text = h("input", { id: "other-at", autocomplete: "off", placeholder: "40.41260, -83.20101", value: kept.typed || "" });
  const run = (t) => {
    Object.assign(kept, { name: name.value, typed: text.value, read: t });
    const who = name.value.trim() || "Other answer";
    try {
      const other = read(t), { verdict, text: why } = judge(mine, other);
      on(other.at ? other : null, who);
      out.replaceChildren(h("p", { className: "note" }, h("strong", {}, HEAD[verdict]), ". ", why), other.at ? h("p", {}, `${who}: ${coordText(other.at[1], other.at[0])}, the square on the map.`) : "",
        verdict === "agree" ? h("p", { className: "hint" }, "Agreement helps but isn't proof. Two programs or engines can share a mistake, such as the same wrong start time or the same flight log.") : "");
    } catch (e) { on(null); out.replaceChildren(h("p", { className: "error" }, e.message)); }
  };
  if (kept.read != null) run(kept.read);
  return h("details", { id: "compare", open: kept.read != null }, h("summary", {}, "Compare with another answer"),
    h("form", { onsubmit: (e) => { e.preventDefault(); if (text.value.trim()) run(text.value); } },
      h("p", {}, "Have you run this recording through another program, or do you know a spot to test? Nothing you enter leaves this page."),
      h("label", {}, "Its name", name), h("label", {}, "Its coordinates", text),
      h("p", { className: "row" }, h("button", {}, "Compare"), h("label", { className: "button" }, "Open its result file",
        h("input", { type: "file", id: "other-file", className: "sr", accept: ".json,.geojson,application/json", onchange: async (e) => { const f = e.target.files[0]; e.target.value = ""; if (f) { text.value = ""; if (!name.value.trim()) name.value = f.name.replace(/\.[^.]+$/, "").slice(0, 40); run(f.size > 60e6 ? "" : await f.text()); } } }))), out));
}
