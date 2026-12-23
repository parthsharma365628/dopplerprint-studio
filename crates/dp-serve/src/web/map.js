// The map: one style built from state, so theme, background and overlays always change together.
import { circle, distance, C } from "./flight.js";

const gl = globalThis.maplibregl;
gl.setWorkerUrl(new URL("vendor/maplibre-gl-csp-worker.js", import.meta.url).href);

const DAY = {
  land: "#eaedd3", wood: "#d2deb4", urban: "#f5e6a3", park: "#dbe6bd", water: "#acd4ea", waterText: "#1f6d96",
  road: "#a39f92", minor: "#cfccbb", rail: "#6e6b62", text: "#12263f", halo: "#f7f8ea",
  blue: "#14508c", magenta: "#b0124f", ramp: ["#e9a9c4", "#d4568a", "#b0124f", "#6e0733", "#3d0420"], grey: "#5c6675",
};
const NIGHT = {
  land: "#142030", wood: "#16281f", urban: "#2c2a1e", park: "#182a22", water: "#0b1622", waterText: "#6fa9cc",
  road: "#52627a", minor: "#2a384b", rail: "#5a6474", text: "#d9e4f2", halo: "#142030",
  blue: "#7fbcf5", magenta: "#ff7bae", ramp: ["#6b1f45", "#a12d63", "#e04c8d", "#ff93bd", "#ffe3ee"], grey: "#9aa6b6",
};
const EMPTY = { type: "FeatureCollection", features: [] };
const fc = (features) => ({ type: "FeatureCollection", features });
const feat = (type, coordinates, properties = {}) => ({ type: "Feature", properties, geometry: { type, coordinates } });
const FONT = ["Barlow"];
export const COVERAGE = [-125.5, 24, -66, 50];

const TILES = "https://tiles.openfreemap.org/planet";
const IMAGERY = "https://basemap.nationalmap.gov/arcgis/rest/services/USGSImageryOnly/MapServer/tile/{z}/{y}/{x}";
const TERRAIN = "https://s3.amazonaws.com/elevation-tiles-prod/terrarium/{z}/{x}/{y}.png";

const w = (...s) => ["interpolate", ["exponential", 1.5], ["zoom"], ...s];

/** Background layers for one source; `sel(kind)` gives {source-layer, filter} for either data set. */
function background(c, sel, terrain) {
  const fill = (id, kind, color) => ({ id, type: "fill", ...sel(kind), paint: { "fill-color": color } });
  const line = (id, kind, color, width, extra = {}) => ({
    id, type: "line", ...sel(kind), layout: { "line-cap": "round", "line-join": "round" },
    paint: { "line-color": color, "line-width": width, ...extra },
  });
  const label = (id, kind, size, color, extra = {}) => ({
    id, type: "symbol", ...sel(kind),
    layout: { "text-field": ["coalesce", ["get", "name:en"], ["get", "name"]], "text-font": FONT, "text-size": size, "text-max-width": 7, ...extra },
    paint: { "text-color": color, "text-halo-color": c.halo, "text-halo-width": 1.4 },
  });
  return [
    { id: "land", type: "background", paint: { "background-color": c.land } },
    fill("wood", "wood", c.wood), fill("urban", "urban", c.urban), fill("park", "park", c.park),
    ...(terrain ? [{ id: "hills", type: "hillshade", source: "dem", paint: { "hillshade-exaggeration": 0.35, "hillshade-shadow-color": c.text } }] : []),
    line("state", "state", c.road, 1), fill("water", "water", c.water), line("stream", "stream", c.water, w(10, 0.4, 15, 2)), line("river", "river", c.water, w(8, 0.8, 15, 5)),
    { ...line("road4", "road4", c.minor, w(11, 0.3, 16, 4)), minzoom: 11.5 },
    line("road3", "road3", c.minor, w(9, 0.5, 16, 6)), line("road2", "road2", c.road, w(7, 0.5, 16, 6)),
    line("road1", "road1", c.road, w(5, 0.7, 16, 9)), line("rail", "rail", c.rail, w(9, 0.4, 16, 2), { "line-dasharray": [4, 2] }),
    label("village", "village", w(9, 11, 15, 17), c.text), label("city", "city", w(4, 11, 13, 24), c.text),
  ];
}

const LOCAL = (kind) => ({ source: "base", filter: ["==", ["get", "k"], kind] });
const REMOTE_KINDS = {
  wood: ["landcover", ["in", ["get", "class"], ["literal", ["wood", "forest"]]]],
  urban: ["landuse", ["in", ["get", "class"], ["literal", ["residential", "commercial", "industrial", "retail", "suburb"]]]],
  park: ["park", true], water: ["water", true],
  stream: ["waterway", ["!=", ["get", "class"], "river"]], river: ["waterway", ["==", ["get", "class"], "river"]],
  road1: ["transportation", ["in", ["get", "class"], ["literal", ["motorway", "trunk"]]]],
  road2: ["transportation", ["in", ["get", "class"], ["literal", ["primary", "secondary"]]]],
  road3: ["transportation", ["==", ["get", "class"], "tertiary"]],
  road4: ["transportation", ["in", ["get", "class"], ["literal", ["minor", "service"]]]],
  rail: ["transportation", ["==", ["get", "class"], "rail"]],
  state: ["boundary", ["all", ["<=", ["get", "admin_level"], 4], ["!=", ["get", "maritime"], 1]]],
  village: ["place", ["in", ["get", "class"], ["literal", ["town", "village", "hamlet", "suburb"]]]],
  city: ["place", ["in", ["get", "class"], ["literal", ["city", "state"]]]],
};
const REMOTE = (kind) => ({ source: "base", "source-layer": REMOTE_KINDS[kind][0], filter: ["all", REMOTE_KINDS[kind][1]] });

function overlays(c, s) {
  const color = ["interpolate", ["linear"], ["get", "t"], ...c.ramp.flatMap((x, i) => [i / (c.ramp.length - 1), x])];
  const show = (on) => ({ visibility: on ? "visible" : "none" });
  const is = (k) => ["==", ["get", "k"], k];
  return [
    { id: "coverage", type: "fill", source: "coverage", layout: show(s.showCoverage), paint: { "fill-color": c.grey, "fill-opacity": 0.45 } },
    { id: "heat", type: "fill", source: "heat", layout: show(s.heat && !s.tilt),
      paint: { "fill-color": color, "fill-antialias": false, "fill-opacity": ["interpolate", ["linear"], ["get", "t"], 0, 0.12, 0.5, 0.6, 1, 0.85] } },
    { id: "heat3d", type: "fill-extrusion", source: "heat", layout: show(s.heat && s.tilt),
      paint: { "fill-extrusion-color": color, "fill-extrusion-opacity": 0.85, "fill-extrusion-height": ["*", ["^", ["get", "t"], 2], 1400] } },
    { id: "region", type: "line", source: "region", layout: show(s.region), paint: { "line-color": c.magenta, "line-width": 1.8, "line-dasharray": [3, 2] } },
    { id: "area-fill", type: "fill", source: "area", paint: { "fill-color": c.blue, "fill-opacity": s.picking ? 0.08 : 0 } },
    { id: "area", type: "line", source: "area", paint: { "line-color": c.blue, "line-width": 1.6, "line-dasharray": [2, 2], "line-opacity": 0.7 } },
    { id: "track-other", type: "line", source: "tracks", filter: ["!", ["get", "hit"]], layout: show(s.tracks), paint: { "line-color": c.grey, "line-width": 1.5, "line-opacity": 0.8 } },
    { id: "track-case", type: "line", source: "tracks", filter: ["get", "hit"], layout: show(s.tracks), paint: { "line-color": c.halo, "line-width": 6 } },
    { id: "track", type: "line", source: "tracks", filter: ["get", "hit"], layout: show(s.tracks), paint: { "line-color": c.blue, "line-width": 2.6 } },
    { id: "ring", type: "line", source: "fly", filter: is("ring"), paint: { "line-color": c.blue, "line-width": 1.6, "line-opacity": ["get", "o"] } },
    { id: "ray", type: "line", source: "fly", filter: is("ray"), paint: { "line-color": c.magenta, "line-width": 1.6, "line-dasharray": [1.5, 1.5] } },
    { id: "emit", type: "circle", source: "fly", filter: is("emit"), paint: { "circle-radius": 5, "circle-color": c.halo, "circle-stroke-color": c.magenta, "circle-stroke-width": 2 } },
    { id: "measure", type: "line", source: "measure", paint: { "line-color": c.text, "line-width": 2, "line-dasharray": [1, 1.5] } },
    { id: "measure-dot", type: "circle", source: "measure", filter: ["==", ["geometry-type"], "Point"], paint: { "circle-radius": 4, "circle-color": c.text } },
  ];
}

const PIN = {
  best: '<svg viewBox="0 0 44 44"><circle cx="22" cy="22" r="19" class="p-ring"/><circle cx="22" cy="22" r="8" class="p-dot"/><path d="M22 1v8M22 35v8M1 22h8M35 22h8" class="p-tick"/></svg>',
  alt: '<svg viewBox="0 0 28 28"><circle cx="14" cy="14" r="10" class="p-alt"/></svg>',
  guess: '<svg viewBox="0 0 30 30"><circle cx="15" cy="15" r="12" class="p-guess"/><text x="15" y="20.5" text-anchor="middle">?</text></svg>',
  truth: '<svg viewBox="0 0 26 26"><path d="M13 3l9 10-9 10L4 13z" class="p-truth"/></svg>',
  test: '<svg viewBox="0 0 30 40"><path d="M15 39C6 26 2 21 2 14a13 13 0 0 1 26 0c0 7-4 12-13 25z" class="p-test"/><circle cx="15" cy="14" r="5" class="p-hole"/></svg>',
  plane: '<svg viewBox="-20 -20 40 40"><path d="M0-17c2 0 2.6 3 2.6 6v4L18-1v4L2.6 1.5V10l5 3.5V16L0 14l-7.6 2v-2.500l5-3.500V1.500L-18 3v-4L-2.600-7v-4c0-3 .6-6 2.600-6z" class="p-plane"/></svg>',
};

export class ChartMap extends EventTarget {
  constructor(el) {
    super();
    this.s = { base: "chart", heat: true, region: true, tracks: true, tilt: false, picking: false, showCoverage: false, local: null, online: false, terrain: false, imagery: false };
    this.data = { heat: EMPTY, region: EMPTY, tracks: EMPTY, area: EMPTY, fly: EMPTY, measure: EMPTY, coverage: outside() };
    this.pins = new Map();
    this.dark = matchMedia("(prefers-color-scheme: dark)");
    this.dark.addEventListener("change", () => this.restyle());
    new MutationObserver(() => this.restyle()).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    this.map = new gl.Map({
      container: el, style: this.style(), center: [-83.2, 40.5], zoom: 12.4, attributionControl: false, maxPitch: 70,
      cooperativeGestures: false, dragRotate: true,
    });
    this.map.addControl(new gl.AttributionControl({ compact: true }), "bottom-right");
    this.map.addControl(new gl.ScaleControl({ maxWidth: 110 }), "bottom-right");
    this.map.on("click", (e) => this.dispatchEvent(new CustomEvent("pick", { detail: [e.lngLat.lng, e.lngLat.lat] })));
    this.map.on("mousemove", "heat", (e) => this.dispatchEvent(new CustomEvent("cell", { detail: { p: e.features[0].properties, at: e.point } })));
    this.map.on("mouseleave", "heat", () => this.dispatchEvent(new CustomEvent("cell", { detail: null })));
    this.map.on("error", (e) => console.warn("map:", e.error?.message));
    this.ready = new Promise((r) => this.map.once("load", r));
  }

  get night() {
    const t = document.documentElement.dataset.theme;
    return t ? t === "dark" : this.dark.matches;
  }

  style() {
    const c = this.night ? NIGHT : DAY, s = this.s;
    const sources = {}, credit = '<a href="https://www.openstreetmap.org/copyright">© OpenStreetMap</a>';
    let layers;
    if (s.imagery && s.base === "imagery") {
      sources.img = { type: "raster", tiles: [IMAGERY], tileSize: 256, maxzoom: 16, attribution: "Imagery: USGS" };
      layers = [{ id: "land", type: "background", paint: { "background-color": c.land } }, { id: "img", type: "raster", source: "img" }];
    } else if (s.online) {
      sources.base = { type: "vector", url: TILES, attribution: `<a href="https://openfreemap.org">OpenFreeMap</a> ${credit}` };
      if (s.terrain && s.base === "terrain") sources.dem = { type: "raster-dem", tiles: [TERRAIN], encoding: "terrarium", tileSize: 256, maxzoom: 14, attribution: "Terrain: Mapzen, USGS" };
      layers = background(c, REMOTE, s.terrain && s.base === "terrain");
    } else {
      sources.base = { type: "geojson", data: s.local || EMPTY, attribution: `<a href="https://overturemaps.org">Overture Maps</a> ${credit}` };
      layers = background(c, LOCAL, false);
    }
    for (const [k, v] of Object.entries(this.data)) sources[k] = { type: "geojson", data: v };
    sources.tracks.attribution = '<a href="https://adsb.lol">adsb.lol</a> (ODbL)';
    return { version: 8, sources, layers: [...layers, ...overlays(c, s)] };
  }

  set(patch) { Object.assign(this.s, patch); this.restyle(); }
  restyle() { this.map?.setStyle(this.style(), { diff: true }); }

  put(name, features) {
    this.data[name] = fc(features);
    this.map.getSource(name)?.setData(this.data[name]);
  }

  /** Checks each outside map service once at start-up. Without them the bundled chart of the example area is used. */
  async goOnline() {
    const reach = (url) => fetch(url, { signal: AbortSignal.timeout(6000) }).then((r) => r.ok, () => false);
    const one = (url) => url.replace("{z}", 4).replace("{x}", 4).replace("{y}", 6);
    const [online, terrain, imagery] = await Promise.all([reach(TILES), reach(one(TERRAIN)), reach(one(IMAGERY))]);
    this.set({ online, terrain: online && terrain, imagery });
  }

  pin(id, kind, at, { label, drag, onclick } = {}) {
    this.unpin(id);
    if (!at) return null;
    const el = document.createElement(onclick ? "button" : "div");
    el.className = `pin pin-${kind}`;
    el.innerHTML = PIN[kind];
    if (label) { const s = document.createElement("span"); s.textContent = label; el.append(s); }
    if (onclick) el.addEventListener("click", (e) => { e.stopPropagation(); onclick(); });
    const m = new gl.Marker({ element: el, draggable: !!drag, anchor: kind === "test" ? "bottom" : "center", rotationAlignment: kind === "plane" ? "map" : "viewport", pitchAlignment: kind === "plane" ? "map" : "viewport" })
      .setLngLat(at).addTo(this.map);
    if (drag) m.on("drag", () => { const p = m.getLngLat(); drag([p.lng, p.lat]); });
    this.pins.set(id, m);
    return m;
  }
  unpin(id) { this.pins.get(id)?.remove(); this.pins.delete(id); }
  clear() {
    for (const id of [...this.pins.keys()]) this.unpin(id);
    for (const k of ["heat", "region", "tracks", "area", "fly", "measure"]) this.put(k, []);
  }

  area(center, radiusM) { this.put("area", center ? [feat("Polygon", [circle(center, radiusM)])] : []); }

  /** Plane, sound waves and the path of the sound being heard now, all at real scale. */
  fly(flight, t, mic, ground) {
    const now = flight?.at(t);
    if (!now) { this.unpin("plane"); if (this.data.fly.features.length) this.put("fly", []); return null; }
    const plane = this.pins.get("plane") || this.pin("plane", "plane", [now[0], now[1]]);
    plane.setLngLat([now[0], now[1]]).setRotation(now[3]);
    const range = flight.range(t, mic, ground), life = Math.min(12, Math.max(4, range / C * 1.15)), step = life / 8, out = [];
    for (let te = Math.ceil((t - life) / step) * step; te < t; te += step) {
      const p = flight.at(te);
      if (!p) continue;
      const slant = (t - te) * C, up = p[2] - ground, flat = Math.sqrt(Math.max(0, slant * slant - up * up));
      if (flat > 0) out.push(feat("LineString", circle(p, flat, 72), { k: "ring", o: 0.75 * (1 - (t - te) / life) }));
    }
    const te = flight.emitted(t, mic, ground), from = te === null ? null : flight.at(te);
    if (from) out.push(feat("LineString", [[from[0], from[1]], mic], { k: "ray" }), feat("Point", [from[0], from[1]], { k: "emit" }));
    this.put("fly", out);
    return { range, delay: te === null ? null : t - te, height: now[2] - ground, shift: flight.shift(t, mic, ground) };
  }

  fit(points, padding, maxZoom = 14) {
    const b = new gl.LngLatBounds();
    points.forEach((p) => b.extend(p));
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (!b.isEmpty()) this.map.fitBounds(b, { padding, maxZoom, duration: still ? 0 : 900, pitch: this.s.tilt ? 55 : 0 });
  }
  tilt(on) { this.set({ tilt: on }); this.map.easeTo({ pitch: on ? 58 : 0, bearing: on ? -18 : 0, duration: 700 }); }
  measure(points) {
    this.put("measure", [...points.map((p) => feat("Point", p)), ...(points.length > 1 ? [feat("LineString", points)] : [])]);
    return points.length > 1 ? distance(points[0], points[1]) : null;
  }
}

function outside() {
  const [x0, y0, x1, y1] = COVERAGE;
  return fc([feat("Polygon", [[[-180, -85], [180, -85], [180, 85], [-180, 85], [-180, -85]], [[x0, y0], [x0, y1], [x1, y1], [x1, y0], [x0, y0]]])]);
}
export const covered = ([lng, lat]) => lng >= COVERAGE[0] && lng <= COVERAGE[2] && lat >= COVERAGE[1] && lat <= COVERAGE[3];

/** Heat cells with t = 0..1 likelihood inside `window` score units of the best; coarse cells that were refined are dropped. */
export function heatCells(geojson, window, pass) {
  const cells = geojson.features.filter((f) => f.properties.kind === "cell");
  const steps = [...new Set(cells.map((f) => f.properties.step_m))], parents = new Set();
  for (const { properties: p } of cells) for (const s of steps) {
    if (s > p.step_m && s % p.step_m === 0) parents.add(`${s}/${Math.floor(p.ix * p.step_m / s)}/${Math.floor(p.iy * p.step_m / s)}`);
  }
  const score = (p) => (pass < 0 ? p.score : p.event_scores[pass]);
  const top = cells.reduce((m, f) => Math.max(m, score(f.properties)), -Infinity);
  return cells.flatMap((f) => {
    const p = f.properties, t = 1 - (top - score(p)) / window;
    if (t <= 0 || parents.has(`${p.step_m}/${p.ix}/${p.iy}`)) return [];
    return [{ ...f, properties: { t, score: score(p), step: p.step_m, in90: p.in_cr90 } }];
  });
}
