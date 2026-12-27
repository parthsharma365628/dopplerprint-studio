// The map: one style built from state, so theme, background and overlays always change together.
import { circle, distance, lngLat, C } from "./flight.js";
import { Scene } from "./scene.js";
import { prefs } from "./prefs.js";
import { TERRAIN, serveRelief } from "./relief.js";

const gl = globalThis.maplibregl;
gl.setWorkerUrl(new URL("vendor/maplibre-gl-csp-worker.js", import.meta.url).href);
serveRelief(gl);

const DAY = {
  land: "#eaedd3", wood: "#d2deb4", urban: "#f5e6a3", park: "#dbe6bd", water: "#acd4ea", waterText: "#1f6d96",
  road: "#a39f92", minor: "#cfccbb", rail: "#6e6b62", text: "#12263f", halo: "#f7f8ea",
  sky: "#8fc1e6", haze: "#eef3e4",
  blue: "#14508c", magenta: "#b0124f", ramp: ["#e9a9c4", "#d4568a", "#b0124f", "#6e0733", "#3d0420"], grey: "#5c6675",
};
const NIGHT = {
  land: "#142030", wood: "#16281f", urban: "#2c2a1e", park: "#182a22", water: "#0b1622", waterText: "#6fa9cc",
  road: "#52627a", minor: "#2a384b", rail: "#5a6474", text: "#d9e4f2", halo: "#142030",
  sky: "#0a1524", haze: "#24384f",
  blue: "#7fbcf5", magenta: "#ff7bae", ramp: ["#6b1f45", "#a12d63", "#e04c8d", "#ff93bd", "#ffe3ee"], grey: "#9aa6b6",
};
const EMPTY = { type: "FeatureCollection", features: [] };
const fc = (features) => ({ type: "FeatureCollection", features });
const feat = (type, coordinates, properties = {}) => ({ type: "Feature", properties, geometry: { type, coordinates } });
const FONT = ["Barlow"];
export const COVERAGE = [-125.5, 24, -66, 50];

const TILES = "https://tiles.openfreemap.org/planet";
const IMAGERY = "https://basemap.nationalmap.gov/arcgis/rest/services/USGSImageryOnly/MapServer/tile/{z}/{y}/{x}";
const RELIEF = { type: "raster-dem", tiles: ["relief://{z}/{x}/{y}"], encoding: "terrarium", tileSize: 256, maxzoom: 14, attribution: "Terrain: Mapzen, USGS" };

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
  state: ["boundary", ["all", ["<=", ["coalesce", ["get", "admin_level"], 99], 4], ["!=", ["get", "maritime"], 1]]],
  village: ["place", ["in", ["get", "class"], ["literal", ["town", "village", "hamlet", "suburb"]]]],
  city: ["place", ["in", ["get", "class"], ["literal", ["city", "state"]]]],
};
const REMOTE = (kind) => ({ source: "base", "source-layer": REMOTE_KINDS[kind][0], filter: ["all", REMOTE_KINDS[kind][1]] });

function overlays(c, s) {
  const color = ["interpolate", ["linear"], ["get", "t"], ...c.ramp.flatMap((x, i) => [i / (c.ramp.length - 1), x])];
  const show = (on) => ({ visibility: on ? "visible" : "none" });
  const is = (k) => ["==", ["get", "k"], k], flat = s.tracks && !s.three;
  return [
    { id: "coverage", type: "fill", source: "coverage", layout: show(s.showCoverage), paint: { "fill-color": c.grey, "fill-opacity": 0.45 } },
    { id: "heat", type: "fill", source: "heat", layout: show(s.heat && !(s.three && s.hills)),
      paint: { "fill-color": color, "fill-antialias": false, "fill-opacity": ["interpolate", ["linear"], ["get", "t"], 0, 0.12, 0.5, 0.6, 1, 0.85] } },
    { id: "heat3d", type: "fill-extrusion", source: "heat", layout: show(s.heat && s.three && s.hills),
      paint: { "fill-extrusion-color": color, "fill-extrusion-opacity": 0.85, "fill-extrusion-height": ["*", ["^", ["get", "t"], 2], 420 * s.stretch], "fill-extrusion-height-transition": { duration: 0 } } },
    { id: "region", type: "line", source: "region", layout: show(s.region), paint: { "line-color": c.magenta, "line-width": 1.8, "line-dasharray": [3, 2] } },
    { id: "other", type: "line", source: "other", paint: { "line-color": c.text, "line-width": 1.6, "line-dasharray": [1, 2] } },
    { id: "area-fill", type: "fill", source: "area", paint: { "fill-color": c.blue, "fill-opacity": s.picking ? 0.08 : 0 } },
    { id: "area", type: "line", source: "area", paint: { "line-color": c.blue, "line-width": 1.6, "line-dasharray": [2, 2], "line-opacity": 0.7 } },
    { id: "track-other", type: "line", source: "tracks", filter: ["!", ["get", "hit"]], layout: show(flat), paint: { "line-color": c.grey, "line-width": 1.5, "line-opacity": 0.8 } },
    { id: "track-case", type: "line", source: "tracks", filter: ["get", "hit"], layout: show(flat), paint: { "line-color": c.halo, "line-width": 6 } },
    { id: "track", type: "line", source: "tracks", filter: ["get", "hit"], layout: show(flat), paint: { "line-color": c.blue, "line-width": 2.6 } },
    { id: "ring", type: "line", source: "fly", filter: is("ring"), layout: show(!s.three), paint: { "line-color": c.blue, "line-width": 1.6, "line-opacity": ["get", "o"] } },
    { id: "ray", type: "line", source: "fly", filter: is("ray"), layout: show(!s.three), paint: { "line-color": c.magenta, "line-width": 1.6, "line-dasharray": [1.5, 1.5] } },
    { id: "emit", type: "circle", source: "fly", filter: is("emit"), layout: show(!s.three), paint: { "circle-radius": 5, "circle-color": c.halo, "circle-stroke-color": c.magenta, "circle-stroke-width": 2 } },
    { id: "measure", type: "line", source: "measure", paint: { "line-color": c.text, "line-width": 2, "line-dasharray": [1, 1.5] } },
    { id: "measure-dot", type: "circle", source: "measure", filter: ["==", ["geometry-type"], "Point"], paint: { "circle-radius": 4, "circle-color": c.text } },
  ];
}

const once = (map, event) => new Promise((r) => map.once(event, r));
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

const PIN = {
  best: '<svg viewBox="0 0 44 44"><circle cx="22" cy="22" r="19" class="p-ring"/><circle cx="22" cy="22" r="8" class="p-dot"/><path d="M22 1v8M22 35v8M1 22h8M35 22h8" class="p-tick"/></svg>',
  alt: '<svg viewBox="0 0 28 28"><circle cx="14" cy="14" r="10" class="p-alt"/></svg>',
  mic: '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="8" class="p-mic"/></svg>',
  job: '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="8" class="p-job"/></svg>',
  guess: '<svg viewBox="0 0 30 30"><circle cx="15" cy="15" r="12" class="p-guess"/><text x="15" y="20.5" text-anchor="middle">?</text></svg>',
  other: '<svg viewBox="0 0 26 26"><path d="M4 4h18v18H4z" class="p-other"/></svg>',
  truth: '<svg viewBox="0 0 26 26"><path d="M13 3l9 10-9 10L4 13z" class="p-truth"/></svg>',
  test: '<svg viewBox="0 0 30 40"><path d="M15 39C6 26 2 21 2 14a13 13 0 0 1 26 0c0 7-4 12-13 25z" class="p-test"/><circle cx="15" cy="14" r="5" class="p-hole"/></svg>',
  plane: '<svg viewBox="-20 -20 40 40"><path d="M0-17c2 0 2.6 3 2.6 6v4L18-1v4L2.6 1.5V10l5 3.5V16L0 14l-7.6 2v-2.500l5-3.500V1.500L-18 3v-4L-2.600-7v-4c0-3 .6-6 2.600-6z" class="p-plane"/></svg>',
};

export class ChartMap extends EventTarget {
  constructor(el) {
    super();
    this.s = { base: "chart", heat: true, region: true, tracks: true, three: false, hills: false, stretch: prefs.get("stretch"), picking: false, showCoverage: false, local: null, online: false, terrain: false, imagery: false };
    this.data = { heat: EMPTY, region: EMPTY, tracks: EMPTY, area: EMPTY, fly: EMPTY, measure: EMPTY, other: EMPTY, coverage: outside() };
    this.pins = new Map();
    this.dark = matchMedia("(prefers-color-scheme: dark)");
    this.dark.addEventListener("change", () => this.restyle());
    new MutationObserver(() => this.restyle()).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    this.map = new gl.Map({
      container: el, style: this.style(), center: [-83.2, 40.5], zoom: 12.4, attributionControl: false, maxPitch: 85,
      cooperativeGestures: false, dragRotate: true, canvasContextAttributes: { antialias: true },
    });
    this.scene = new Scene();
    // A full style change drops layers the style doesn't know about, so put the 3D one back whenever it is missing.
    const add = () => { if (!this.map.getLayer(this.scene.id)) this.map.addLayer(this.scene); };
    this.map.on("styledata", add);
    // Ground heights read as 0 until their tiles arrive, so place the flight again whenever more have.
    // Tiles in view that failed to arrive. One that has left the view since says nothing about the ground there now.
    this.torn = new Set(); this.asks = 0; this.slowest = 60e3;
    const missing = () => { for (const t of this.torn) if (t.state === "loaded" || !(t.uses > 0)) this.torn.delete(t); return [...this.torn]; };
    const land = (tries) => {
      const at = this.scene.origin;
      if (!at || !this.map.getTerrain() || !this.map.getSource("relief")) return;
      // The spot's own height, or 0 once the map has drawn all it has for the part that holds it. Until then 0 means "not drawn yet".
      const known = this.map.queryTerrainElevation(at) || (this.drawn && !missing().length && this.map.getBounds().contains(at) && this.map.isSourceLoaded("relief"));
      if (!known) { if (tries > 0) this.landing = setTimeout(land, 500, tries - 1); return; }
      this.landed = true; this.scene.set({}); this.dispatchEvent(new Event("land"));
    };
    // Looking stops after 20 s, for example while the map is kept moving, so look once more whenever it comes to rest.
    // The map never asks again by itself for a tile that failed, so ask again, further and further apart, until it comes or leaves the view.
    const mendLater = () => {
      if (this.mending) return;
      this.mending = setTimeout(() => { this.mending = null; const lost = missing(); if (lost.length && this.map.getSource("relief")) this.map.refreshTiles("relief", lost.map((t) => t.tileID.canonical)); }, Math.min(this.slowest, 1000 * 2 ** this.asks++));
    };
    this.map.on("idle", () => { this.drawn = true; if (!this.landed) { clearTimeout(this.landing); land(0); } });
    this.map.on("error", (e) => { if (e.sourceId === "relief" && e.tile) { this.torn.add(e.tile); mendLater(); } });
    this.seek = () => { this.drawn = false; clearTimeout(this.landing); this.landing = setTimeout(land, 250, 40); };
    this.map.on("sourcedata", (e) => { if (e.sourceId === "relief" && e.tile) this.seek(); });
    // Taking hold of the map ends an automatic camera.
    for (const e of ["dragstart", "zoomstart", "rotatestart", "pitchstart"]) this.map.on(e, (x) => { if (x.originalEvent && this.camera !== "free") this.view("free", true); });
    this.camera = "free";
    this.map.addControl(new gl.AttributionControl({ compact: true, customAttribution: 'Flights: <a href="https://adsb.lol">adsb.lol</a> (ODbL)' }), "bottom-right");
    this.scale = new gl.ScaleControl({ maxWidth: 110 }); this.map.addControl(this.scale, "bottom-right"); this.units();
    this.map.on("click", (e) => this.dispatchEvent(new CustomEvent("pick", { detail: [e.lngLat.lng, e.lngLat.lat] })));
    this.map.on("mousemove", "heat", (e) => this.dispatchEvent(new CustomEvent("cell", { detail: { p: e.features[0].properties, at: e.point } })));
    this.map.on("mouseleave", "heat", () => this.dispatchEvent(new CustomEvent("cell", { detail: null })));
    this.map.on("error", (e) => console.warn("map:", e.error?.message));
    if (el.clientWidth < 600) this.map.once("load", () => el.querySelector(".maplibregl-compact-show")?.classList.remove("maplibregl-compact-show"));
    this.ready = new Promise((r) => this.map.once("load", r));
  }

  get night() {
    const t = document.documentElement.dataset.theme;
    return t ? t === "dark" : this.dark.matches;
  }

  /** The style of the map on show, or of a flat daytime picture of it (`paper`). */
  style(paper) {
    const s = paper ? { ...this.s, base: "chart", terrain: false, three: false, heat: true, region: true, tracks: true, picking: false, showCoverage: false } : this.s, photo = s.imagery && s.base === "imagery", c = this.night && !paper ? NIGHT : DAY, over = photo ? NIGHT : c; // photos are dark, so draw on them as at night
    const sources = {}, credit = '<a href="https://www.openstreetmap.org/copyright">© OpenStreetMap</a>';
    let layers;
    if (photo) {
      sources.img = { type: "raster", tiles: [IMAGERY], tileSize: 256, maxzoom: 16, attribution: "Imagery: USGS" };
      layers = [{ id: "land", type: "background", paint: { "background-color": c.land } }, { id: "img", type: "raster", source: "img" }];
    } else if (s.online) {
      sources.base = { type: "vector", url: TILES, attribution: `<a href="https://openfreemap.org">OpenFreeMap</a> ${credit}` };
      if (s.terrain && s.base === "terrain") sources.dem = RELIEF;
      layers = background(c, REMOTE, s.terrain && s.base === "terrain");
    } else {
      sources.base = { type: "geojson", data: s.local || EMPTY, attribution: `<a href="https://overturemaps.org">Overture Maps</a> ${credit}` };
      layers = background(c, LOCAL, false);
    }
    for (const [k, v] of Object.entries(this.data)) sources[k] = { type: "geojson", data: paper ? paper[k] || EMPTY : v };
    if (!paper) this.scene?.set({ on: s.three, tracks: s.tracks, stretch: s.stretch, colors: { blue: over.blue, magenta: over.magenta, grey: over.grey, halo: over.halo, ink: over.text } });
    const three = s.three ? { sky: { "sky-color": c.sky, "horizon-color": c.haze, "fog-color": c.haze, "sky-horizon-blend": 0.7, "horizon-fog-blend": 0.6, "fog-ground-blend": 0.85, "atmosphere-blend": 0 } } : {};
    if (s.terrain) sources.relief = RELIEF;
    const land = !paper && this.map?.getTerrain();
    if (land) three.terrain = land;
    return { version: 8, sources, ...three, layers: [...layers, ...overlays(over, s)] };
  }

  /** A picture of a result for paper: flat, in daytime colours, framed on `points`, whatever the map on show looks like now.
   *  `data` is {heat, region, tracks, area}. `draw(g, place)` adds pins, with `place` turning [lng, lat] into pixels.
   *  Gives {url, missing}, `missing` when the background hadn't all come in time, or null when no picture could be made or `stop` was aborted. */
  async still(points, data, [width, height], draw, stop) {
    if (stop?.aborted) return null;
    const given = new Promise((r) => stop?.addEventListener("abort", () => r(null)));
    const el = document.createElement("div"); let map;
    el.style.cssText = `position:fixed;left:-9999px;top:0;width:${width}px;height:${height}px`;
    document.body.append(el);
    this.stills = (this.stills || 0) + 1; this.map.triggerRepaint = () => {}; // the map on show rests meanwhile: without a graphics card the two together take half a minute
    try {
      const b = new gl.LngLatBounds(); points.forEach((p) => b.extend(p));
      map = new gl.Map({ container: el, style: this.style(data), bounds: b, fitBoundsOptions: { padding: 60, maxZoom: 14 }, interactive: false, attributionControl: false, pixelRatio: 0.5, fadeDuration: 0 });
      let failed = false; map.on("error", (e) => { failed = true; console.warn("report map:", e.error?.message); });
      const came = await Promise.race([once(map, "idle").then(() => true), wait(12000), given]);
      if (stop?.aborted) return null;
      map.setPixelRatio(2); // the frames until everything had come were only to get it here, so they were small and quick
      const shot = once(map, "render").then(() => {
        const src = map.getCanvas(), out = document.createElement("canvas"), g = out.getContext("2d");
        out.width = src.width; out.height = src.height; g.drawImage(src, 0, 0); g.scale(src.width / width, src.height / height);
        draw(g, (p) => { const { x, y } = map.project(p); return [x, y]; });
        return { url: out.toDataURL("image/jpeg", 0.88), missing: !came || failed };
      });
      map.triggerRepaint();
      return await Promise.race([shot, wait(4000).then(() => null), given]);
    } catch (e) { console.warn("report map:", e.message); return null; }
    finally { map?.remove(); el.remove(); if (!--this.stills) { delete this.map.triggerRepaint; this.map.triggerRepaint(); } }
  }

  set(patch) { Object.assign(this.s, patch); this.restyle(); }
  restyle() {
    if (!this.map) return;
    // MapLibre 5.24 can't change terrain as part of a style change (it rebuilds the whole style), so do it by itself.
    const want = this.s.three && this.s.terrain ? { source: "relief", exaggeration: this.s.stretch } : null, have = this.map.getTerrain();
    if (have && !want) { this.map.setTerrain(null); this.landed = false; this.dispatchEvent(new Event("land")); }
    this.map.setStyle(this.style(), { diff: true });
    if (want && have?.exaggeration !== want.exaggeration) { if (this.map.getSource("relief")) { this.map.setTerrain(want); this.seek(); } else this.map.once("styledata", () => this.restyle()); }
  }

  /** Puts the scale in the units chosen in Settings. */
  units() { this.scale.setUnit(prefs.get("units") === "us" ? "imperial" : "metric"); }

  put(name, features) {
    this.data[name] = fc(features);
    this.map.getSource(name)?.setData(this.data[name]);
  }

  /** Checks each outside map service once at start-up. Without them the bundled chart of the example area is used. */
  async goOnline() {
    const reach = (url) => fetch(url, { signal: AbortSignal.timeout(6000) }).then((r) => r.ok, () => false);
    const one = (url) => url.replace("{z}", 4).replace("{x}", 4).replace("{y}", 6);
    const [online, terrain, imagery] = await Promise.all([reach(TILES), reach(one(TERRAIN)), reach(one(IMAGERY))]);
    this.set({ online, terrain, imagery });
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
    this.last = null; this.landed = false; this.scene.load({ origin: null, paths: [] }); this.view("free");
    for (const k of ["heat", "region", "tracks", "area", "fly", "measure", "other"]) this.put(k, []);
  }

  area(center, radiusM) { this.put("area", center ? [feat("Polygon", [circle(center, radiusM)])] : []); }

  /** The flights as the 3D view needs them. With `sea`, `ground` is sea level and not the real ground. `live` is the part of a matched flight that is in the recording: it gets a wall. */
  paths(origin, ground, flights, live, sea) {
    this.landed = false; this.torn.clear(); this.asks = 0; this.seek(); // heights known for the last place say nothing about this one
    this.scene.load({ origin, sea, paths: flights.flatMap(({ flight, hit }) => {
      const T = flight.times, sample = (from, to) => {
        const pts = [], a = Math.max(T[0], from), b = Math.min(T.at(-1), to), n = Math.max(1, Math.min(600, Math.ceil((b - a) / 2)));
        if (b > a) for (let i = 0; i <= n; i++) { const p = flight.at(a + (b - a) * i / n); pts.push([p[0], p[1], p[2] - ground]); }
        return pts;
      };
      const parts = hit && live ? [[sample(T[0], live[0]), false], [sample(...live), true], [sample(live[1], T.at(-1)), false]] : [[sample(T[0], T.at(-1)), false]];
      return parts.filter(([p]) => p.length > 1).map(([pts, wall]) => ({ pts, hit, wall }));
    }) });
  }

  /** Plane, sound waves and the path of the sound being heard now, all at real scale. */
  fly(flight, t, mic, ground) {
    const now = flight?.at(t);
    if (!now) { this.unpin("plane"); this.scene.show(null); if (this.data.fly.features.length) this.put("fly", []); return null; }
    const motion = flight.motion(t), three = this.s.three, up = (p) => [p[0], p[1], p[2] - ground];
    const range = flight.range(t, mic, ground), life = Math.min(12, Math.max(4, range / C * 1.15)), step = life / (three ? 5 : 8), out = [], shells = [];
    for (let te = Math.ceil((t - life) / step) * step; te < t; te += step) {
      const p = flight.at(te);
      if (!p) continue;
      const slant = (t - te) * C, high = p[2] - ground, flat = Math.sqrt(Math.max(0, slant * slant - high * high)), left = 1 - (t - te) / life;
      if (three) shells.push([...up(p), slant, 0.6 * left]);
      else if (flat > 0) out.push(feat("LineString", circle(p, flat, 72), { k: "ring", o: 0.75 * left }));
    }
    const te = flight.emitted(t, mic, ground), from = te === null ? null : flight.at(te);
    if (three) {
      this.unpin("plane");
      this.scene.show({ at: up(now), motion, engine: flight.p.engine, mic, from: from && up(from), shells, pulse: t });
    } else {
      const plane = this.pins.get("plane") || this.pin("plane", "plane", [now[0], now[1]]);
      plane.setLngLat([now[0], now[1]]).setRotation(motion.heading);
      if (from) out.push(feat("LineString", [[from[0], from[1]], mic], { k: "ray" }), feat("Point", [from[0], from[1]], { k: "emit" }));
      this.put("fly", out);
    }
    this.last = { flight, t, mic, ground };
    this.aim();
    return { range, delay: te === null ? null : t - te, ...this.height(now, now[2] - ground), shift: flight.shift(t, mic, ground), ...motion, look: flight.look(t, mic, ground) };
  }

  /** Height above the ground below the plane where that is known, else above the ground (or sea) level the engine used. */
  height(p, up) {
    if (!this.landed) return { height: up, sea: !!this.scene.sea };
    const k = this.s.stretch, land = (q) => this.scene.land(q) / k;
    // The log and the terrain can disagree by a few metres near a runway; a plane is never under the ground.
    return { height: Math.max(0, up + (this.scene.sea ? 0 : land(this.scene.origin)) - land(p)), sea: false };
  }

  // ---- cameras of the 3D view ----
  /** "free", "follow" (behind the plane), "listen" (from the microphone, looking at the plane) or "circle" (round the spot). */
  /** `held` when a hand on the map ended the camera, so the map must stay where that hand has it. */
  view(name, held) {
    if (name === this.camera) return;
    const back = !held && (this.camera === "listen" || this.camera === "follow");
    this.camera = name;
    // Setting a limit would break off the gesture, so with a hand on the map that waits for it to end.
    const limit = () => { this.map.setCenterClampedToGround(this.camera === "free" || this.camera === "circle"); this.map.setMaxPitch(this.camera === "listen" ? 179 : 85); };
    if (held) this.map.once("moveend", limit); else limit();
    this.dispatchEvent(new CustomEvent("camera", { detail: { name, back } }));
    this.aim(); cancelAnimationFrame(this.spin);
    if (name === "circle") {
      let was = performance.now();
      const turn = (now) => { if (this.camera !== "circle") return; if (!this.map.isMoving()) this.map.jumpTo({ bearing: this.map.getBearing() + (now - was) * 0.004 }); was = now; this.spin = requestAnimationFrame(turn); };
      this.spin = requestAnimationFrame(turn);
    }
  }
  aim() {
    if (!this.s.three || !this.last || (this.camera !== "follow" && this.camera !== "listen")) return;
    const { flight, t, mic, ground } = this.last, p = flight.at(t), m = flight.motion(t), { stretch } = this.s, land = (q) => this.scene.land(q);
    if (!p) return;
    const high = (u) => (this.scene.sea ? 0 : land(mic)) + u * stretch;
    const h = (m.heading + 24) * Math.PI / 180, up = p[2] - ground;
    const eye = this.camera === "listen" ? [...mic, land(mic) + 4] : (() => { const q = lngLat(p, -Math.sin(h) * 900, -Math.cos(h) * 900); return [...q, Math.max(high(up + 260), land(q) + 60)]; })();
    this.map.jumpTo(this.map.calculateCameraOptionsFromTo([eye[0], eye[1]], eye[2], [p[0], p[1]], high(up)));
  }

  fit(points, padding, maxZoom = 14) {
    const b = new gl.LngLatBounds();
    points.forEach((p) => b.extend(p));
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (!b.isEmpty()) this.map.fitBounds(b, { padding, maxZoom, duration: still ? 0 : 900, pitch: this.s.three ? 62 : 0, bearing: this.s.three ? this.map.getBearing() || -24 : 0 });
  }
  three(on) {
    if (on === this.s.three) return;
    if (!on) this.view("free");
    this.set({ three: on }); this.unpin("plane"); this.put("fly", []);
  }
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
