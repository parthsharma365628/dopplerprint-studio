// Regression checks for the site alone: serves the web files, answers /api itself, and needs no engine or build.
//
//   node tools/web_checks.js [name filter]     (needs playwright)
const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const fs = require("node:fs"), http = require("node:http"), path = require("node:path");

const WEB = path.join(__dirname, "../crates/dp-serve/src/web");
const TYPES = { ".html": "text/html", ".css": "text/css", ".js": "text/javascript", ".json": "application/json", ".mp3": "audio/mpeg", ".woff2": "font/woff2" };
const sample = (id) => JSON.parse(fs.readFileSync(path.join(WEB, `samples/${id}.json`)));
const mp3 = fs.readFileSync(path.join(WEB, "samples/one-pass.mp3"));
const ID = "0123456789ab-cdef01";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const server = http.createServer((q, r) => {
  const f = path.join(WEB, q.url.split("?")[0] === "/" ? "index.html" : path.normalize(q.url.split("?")[0]));
  if (!f.startsWith(WEB) || !fs.existsSync(f)) { r.writeHead(404); r.end(); return; }
  r.writeHead(200, { "Content-Type": TYPES[path.extname(f)] || "application/octet-stream" }); fs.createReadStream(f).pipe(r);
});

const job = (status, extra = {}) => ({
  id: ID, created: 1788873325, updated: 1788873325, file_name: "walk.wav", audio: "audio.wav", bytes: 1000, state: "done", events: [], ahead: null,
  form: { start: "2026-09-08T09:23:30-04:00", tolerance_s: 60, near: "40.4246, -83.2120", radius_km: 5 },
  outcome: { status, message: "", needs: [], summary: {} }, audio_url: `/api/jobs/${ID}/audio`,
  files: Object.fromEntries(["json", "geojson", "spectrogram"].map((k) => [k, `/api/jobs/${ID}/files/${k}`])), ...extra,
});

/** A page whose engine is `api`: {"GET /api/jobs/…": value | function | Response options}. Outside hosts are blocked unless listed. */
async function open(b, base, api = {}, { outside = {}, ...options } = {}) {
  const p = await b.newPage({ viewport: { width: 1300, height: 850 }, timezoneId: "America/New_York", ...options });
  p.problems = [];
  p.on("pageerror", (e) => p.problems.push(e.message));
  const all = { "GET /api/info": { version: "test", max_upload_bytes: 1e9 }, "GET /api/jobs": { jobs: [] }, [`GET /api/jobs/${ID}/audio`]: { status: 200, body: mp3 }, ...api };
  await p.route("**/*", async (route) => {
    const q = route.request(), u = new URL(q.url());
    if (u.origin !== new URL(base).origin) {
      if (/^(blob|data):/.test(q.url())) return route.continue();
      const hit = Object.keys(outside).find((h) => u.host === h);
      return hit ? route.fulfill(outside[hit]) : route.abort();
    }
    if (!u.pathname.startsWith("/api/")) return route.continue();
    let v = all[`${q.method()} ${u.pathname}`];
    if (typeof v === "function") v = await v(q);
    if (v === undefined) return route.fulfill({ status: 404, json: { error: "Not found." } });
    return route.fulfill(v?.status >= 200 && ("body" in v || "json" in v) ? v : { json: v });
  });
  return p;
}
const files = (d) => ({ [`GET /api/jobs/${ID}/files/json`]: d.result, [`GET /api/jobs/${ID}/files/geojson`]: d.geojson, [`GET /api/jobs/${ID}/files/spectrogram`]: d.spectrogram });
const go = async (p, base, hash) => { await p.goto(`${base}#${hash}`); await p.waitForFunction(() => document.querySelector("#engine").textContent && !document.querySelector("#panel .quiet")); };

const CHECKS = {
  async "BUG-01 Locate opens again after a job was submitted"(b, base) {
    const p = await open(b, base, { "POST /api/jobs": { status: 202, json: job("inconclusive", { files: {} }) }, [`GET /api/jobs/${ID}`]: job("inconclusive", { files: {} }) });
    await go(p, base, "new");
    await p.setInputFiles("#file", { name: "walk.mp3", mimeType: "audio/mpeg", buffer: mp3 });
    await p.click("#submit");
    await p.waitForSelector('h1:has-text("Can\'t tell")');
    await p.click('nav a:has-text("Locate")');
    await p.waitForSelector("#submit", { timeout: 3000 });
    assert.match(await p.textContent("#file-name"), /Drop a file/);
    assert.deepEqual(p.problems, []);
  },

  async "BUG-02 What it considered shows the turned-down spot, not an alternative"(b, base) {
    const alternative = { lat: 40.5106, lon: -83.1903, distance_km: 1.4, direction: "NE", score_gap: 2, same_aircraft: true };
    // Both shapes: the engine before `rejected` existed, and after.
    for (const shape of ["location", "rejected"]) {
      const d = sample("two-passes"), spot = d.result.location, r = { ...d.result, status: "inconclusive", message: "It may be chance.", location: null, alternatives: [alternative], [shape]: spot };
      const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("inconclusive"), ...files({ ...d, result: r }) });
      await go(p, base, `job-${ID}`);
      await p.waitForSelector("#considered");
      assert.equal(await p.$(".pin-guess"), null, "nothing is drawn before it is opened");
      await p.click("#considered summary");
      await p.waitForSelector(".pin-guess");
      assert.match(await p.textContent("#considered"), new RegExp(`Turned down: ${spot.lat.toFixed(5)}, ${spot.lon.toFixed(5)}`));
      assert.equal(await p.$(".pin-best"), null);
      assert.deepEqual(p.problems, []);
      await p.close();
    }
  },

  async "BUG-02 the wrong-hour example says how far the search got"(b, base) {
    const p = await open(b, base);
    await go(p, base, "example-wrong-hour");
    await p.click("#considered summary");
    assert.match(await p.textContent("#considered"), /heard 1 possible aircraft pass .*logged flight.*nothing to show on the map/);
    assert.equal(await p.$(".pin-best, .pin-guess"), null);
    assert.deepEqual(p.problems, []);
  },

  async "BUG-03 place names are drawn on the bundled chart"(b, base) {
    const p = await open(b, base);
    // The glyph drawer asks the browser to paint each letter; record what it paints.
    await p.addInitScript(() => {
      globalThis.painted = new Set();
      for (const { prototype: ctx } of [CanvasRenderingContext2D, OffscreenCanvasRenderingContext2D]) {
        const draw = ctx.fillText;
        ctx.fillText = function (s, ...a) { if (/Barlow/.test(this.font) && s.length === 1) globalThis.painted.add(s); return draw.call(this, s, ...a); };
      }
    });
    await go(p, base, "example-one-pass");
    await p.waitForFunction(() => globalThis.painted.size > 8, null, { timeout: 8000 });
  },

  async "BUG-04 a reused form doesn't keep the last recording's time"(b, base) {
    const blank = job("needs_input", { form: { start: null, tolerance_s: null, near: "40.4246, -83.2120", radius_km: null }, files: {} });
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: blank });
    await go(p, base, "new");
    const zone = await p.inputValue("#tz");
    await p.fill("#start", "2026-01-02T03:04:05"); await p.selectOption("#tol", "3600"); await p.selectOption("#tz", { index: 3 });
    await p.evaluate((h) => { location.hash = h; }, `again-${ID}`);
    await p.waitForFunction(() => /walk/.test(document.querySelector("#file-name")?.textContent));
    assert.deepEqual([await p.inputValue("#start"), await p.inputValue("#tol"), await p.inputValue("#tz")], ["", "120", zone]);
  },

  async "BUG-05 a damaged result file doesn't lose the answer"(b, base) {
    const d = sample("one-pass"), bad = { status: 200, body: "{" };
    for (const broken of ["spectrogram", "geojson"]) {
      const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("found"), ...files(d), [`GET /api/jobs/${ID}/files/${broken}`]: broken === "spectrogram" ? { status: 200, body: "null" } : bad });
      await go(p, base, `job-${ID}`);
      await p.waitForSelector(".coords");
      await p.waitForSelector(".pin-best");
      assert.deepEqual(p.problems, []);
      await p.close();
    }
  },
};

(async () => {
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const base = `http://127.0.0.1:${server.address().port}/`;
  const b = await chromium.launch({ args: ["--use-gl=swiftshader", "--enable-webgl", "--ignore-gpu-blocklist"] });
  let failed = 0;
  const todo = Object.entries(CHECKS).filter(([n]) => n.includes(process.argv[2] || ""));
  const worker = async () => {
    for (let c = todo.shift(); c; c = todo.shift()) {
      const [name, run] = c;
      try { await run(b, base); console.log(`ok    ${name}`); } catch (e) { failed++; console.log(`FAIL  ${name}\n      ${e.message.split("\n").slice(0, 6).join("\n      ")}`); }
    }
  };
  await Promise.all([worker(), worker(), worker()]);
  await b.close(); server.close();
  process.exit(failed ? 1 : 0);
})();
