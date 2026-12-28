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
  const all = { "GET /api/info": { version: "test", max_upload_bytes: 1e9 }, "GET /api/jobs": { jobs: [], total: 0 }, [`GET /api/jobs/${ID}/audio`]: { status: 200, body: mp3 }, ...api };
  await p.route("**/*", async (route) => {
    const q = route.request(), u = new URL(q.url());
    if (u.origin !== new URL(base).origin) {
      if (/^(blob|data):/.test(q.url())) return route.continue();
      const hit = Object.keys(outside).find((h) => u.host === h);
      const v = typeof outside[hit] === "function" ? await outside[hit](u) : outside[hit];
      return v ? route.fulfill(v) : route.abort();
    }
    if (!u.pathname.startsWith("/api/")) return route.continue();
    let v = all[`${q.method()} ${u.pathname}`];
    if (typeof v === "function") v = await v(q);
    if (v === undefined) return route.fulfill({ status: 404, json: { error: "Not found." } });
    return route.fulfill(v?.status >= 200 && ("body" in v || "json" in v) ? v : { json: v });
  });
  return p;
}
/** A ground-height tile as the public service sends it, `metres` high all over. */
function ground(metres) {
  const zlib = require("node:zlib"), N = 256, v = metres + 32768, rows = Buffer.concat(Array.from({ length: N }, () => Buffer.concat([Buffer.from([0]), Buffer.alloc(N * 3, Buffer.from([v >> 8, v & 255, 0]))])));
  const chunk = (type, data) => { const b = Buffer.concat([Buffer.from(type), data]), len = Buffer.alloc(4), crc = Buffer.alloc(4); len.writeUInt32BE(data.length); crc.writeUInt32BE(zlib.crc32(b)); return Buffer.concat([len, b, crc]); };
  const head = Buffer.alloc(13); head.writeUInt32BE(N, 0); head.writeUInt32BE(N, 4); head.set([8, 2, 0, 0, 0], 8);
  return { status: 200, headers: { "Access-Control-Allow-Origin": "*" }, contentType: "image/png", body: Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", head), chunk("IDAT", zlib.deflateSync(rows)), chunk("IEND", Buffer.alloc(0))]) };
}
/** A sample moved east by some degrees, as another recording from another place. */
const moved = (d, east) => { const walk = (x, k) => (Array.isArray(x) ? (k === "coordinates" && typeof x[0] === "number" ? [x[0] + east, ...x.slice(1)] : x.map((y) => walk(y, k))) : x && typeof x === "object" ? Object.fromEntries(Object.entries(x).map(([n, y]) => [n, walk(y, n)])) : k === "lon" ? x + east : x); return walk(d); };
const files = (d) => ({ [`GET /api/jobs/${ID}/files/json`]: d.result, [`GET /api/jobs/${ID}/files/geojson`]: d.geojson, [`GET /api/jobs/${ID}/files/spectrogram`]: d.spectrogram });
const go = async (p, base, hash) => { await p.goto(`${base}#${hash}`); await p.waitForFunction(() => document.querySelector("#engine").textContent && !document.querySelector("#panel .quiet")); };

/** Types a start time the way a person would: the date day first, then the time. */
const setStart = async (p, iso) => { await p.fill("#day", iso.replace(/^..(..)-(..)-(..).*/, "$3/$2/$1")); await p.fill("#clock", iso.slice(11)); };
const startOf = (p) => p.evaluate(() => document.querySelector("#start").value);

/** What the site would send of a file, as {same, bytes, sound} or {no, silent}. */
const soundOf = (p, name, buffer) => p.evaluate(async ([name, s]) => {
  const { soundOnly } = await import("./video.js"), f = new File([Uint8Array.from(atob(s), (c) => c.charCodeAt(0))], name);
  try { const o = await soundOnly(f), a = await o.arrayBuffer(); let t = ""; for (const x of new Uint8Array(a)) t += String.fromCharCode(x); return { same: o === f, bytes: t, sound: await new OfflineAudioContext(1, 1, 48000).decodeAudioData(a).then((x) => x.length, () => 0) }; } catch (e) { return { no: e.message, silent: !!e.silent }; }
}, [name, Buffer.from(buffer).toString("base64")]);
/** An MP4 box. */
const mp4Box = (kind, ...parts) => { const body = Buffer.concat(parts.map((x) => Buffer.from(x))), head = Buffer.alloc(8); head.writeUInt32BE(body.length + 8); head.write(kind, 4, "latin1"); return Buffer.concat([head, body]); };

/** The WebM sample with `x` put behind its last part, inside its segment. */
const webmWith = (...x) => { const webm = fs.readFileSync(path.join(WEB, "../../../dp-core/src/audio/testdata/tone250.webm")), out = Buffer.concat([webm, ...x.map((b) => Buffer.from(b))]), at = webm.indexOf(Buffer.from([0x18, 0x53, 0x80, 0x67])); assert.equal(webm[at + 4], 1); out.writeUIntBE(out.length - at - 12, at + 6, 6); return out; };

const CHECKS = {
  "FEAT-20261225-07: Find a plane says it is untested, asks for what is missing, sends the recordings as one body, and shows a path only when there is one": async (b, base) => {
    const example = sample("plane"), [f] = example.result.flights; let sent = null, reply = { status: "unknown", message: "No plane flying straight past fits.", flights: [] };
    const p = await open(b, base, { "POST /api/plane": (q) => { sent = { form: JSON.parse(decodeURIComponent(q.headers()["x-plane"])), size: q.postDataBuffer().length }; return reply; } });
    await go(p, base, "plane"); await p.waitForSelector("#plane");
    assert.equal(await p.textContent("nav a[aria-current]"), "Find a plane"); assert.match(await p.textContent("#plane-untested"), /Not thoroughly tested yet.*only been tried on simulated planes/s); assert.equal(await p.locator("#plane-how svg").count(), 1);
    const says = async (re) => { await p.click("#plane-go"); assert.match(await p.textContent("#plane-error"), re); };
    await says(/at least two recordings/);
    for (const n of [1, 2]) await p.setInputFiles(`#plane-file-${n}`, { name: `mic ${n}.mp3`, mimeType: "audio/mpeg", buffer: mp3 });
    await says(/where recording 1 was made/); await p.fill("#plane-place-1", "40.4223, -83.2158");
    await p.click("#plane-map-2"); await p.waitForTimeout(1200); await p.click("#map canvas", { position: { x: 400, y: 260 } }); assert.match(await p.inputValue("#plane-place-2"), /^4\d\.\d{5}, -8\d\.\d{5}$/); assert.equal(await p.locator(".pin-mic").count(), 2);
    await says(/when the clap is heard in recording 1/); await p.fill("#plane-when-1", "0:03.9"); await p.fill("#plane-when-2", "1:02,5");
    // Two can't be lined up by start times, and what was typed for the clap is still there afterwards.
    await p.check("#plane-times"); await says(/need three recordings/); assert.equal(await p.inputValue("#plane-when-1"), ""); await p.check("#plane-clap"); assert.equal(await p.inputValue("#plane-when-2"), "1:02,5");
    await p.click("#plane-go"); await p.waitForSelector("text=Can't tell where the plane was"); assert.equal(await p.locator("#plane-values").count(), 0); assert.equal(sent.size, 2 * mp3.length);
    assert.deepEqual(sent.form.recordings.map((m) => [m.name, m.at_s, m.bytes]), [["mic 1.mp3", 3.9, mp3.length], ["mic 2.mp3", 62.5, mp3.length]]); assert.equal(sent.form.clocks, "clap");
    // Two that fit: neither is the answer, each can be looked at, and a height nobody could tell is not shown.
    reply = { ...example.result, status: "several", message: "Two fit.", check: "Check that each place <b>belongs</b> to its recording.", recordings: example.result.recordings.slice(0, 2), flights: [f, { ...f, heading_deg: 80, height_m: null, height_pm: null }] };
    await p.click("text=Change the recordings"); await p.click("#plane-go"); await p.waitForSelector('h1:has-text("2 flights fit, and it can\'t tell which")'); assert.match(await p.textContent("#plane-untested"), /Not thoroughly/); assert.equal(await p.textContent("#plane-check"), reply.check);
    await p.click("#plane-flight-1"); await p.waitForFunction(() => document.querySelector("#plane-flight-1").getAttribute("aria-pressed") === "true"); assert.match(await p.textContent("#plane-values"), /Can't tell\. It passed too far/);
    await p.waitForFunction(() => /height unknown/.test(document.querySelector("#callout").textContent)); assert.ok(await p.isHidden("#hud")); assert.ok(await p.isDisabled('[data-view="3d"]')); assert.equal(await p.locator(".pin-best").count(), 0);
    await p.goto(`${base}#plane-example`); await p.waitForSelector('h1:has-text("A plane flying")'); assert.match(await p.textContent("#strip"), /Sample, not your recording/); assert.match(await p.textContent("#panel"), /The true answer/); assert.deepEqual(p.problems, []);
    // Without an engine only the example works.
    const q = await open(b, base, { "GET /api/info": { status: 404, json: {} } }); await go(q, base, "plane"); await q.waitForSelector("text=can't work out a path"); assert.ok(await q.isDisabled("#plane-go")); await q.close(); await p.close();
  },
  "FEAT-20261226-02: the first match is shown as unconfirmed while it is checked, and leaves no trace when it is turned down": async (b, base) => {
    const events = [{ stage: "search", fraction: 0.6, message: "Searching" }, { stage: "first", fraction: 0.7, message: "First match", at: { lat: 40.4123, lon: -83.2011 } }, { stage: "decoys", fraction: 0.8, message: "Checking other times" }];
    let now = { ...job("inconclusive"), state: "running", outcome: null, events: events.slice(0, 1) };
    const d = structuredClone(sample("one-pass")); Object.assign(d.result, { status: "inconclusive", location: null, posterior: null, reasons: [{ code: "chance_match", message: "may be chance" }], possible: [] });
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: () => now, ...files(d) }); await p.goto(`${base}#job-${ID}`);
    await p.waitForSelector(".steps"); assert.equal(await p.locator("#first-match").count(), 0); assert.equal(await p.locator(".pin").count(), 0);
    now = { ...now, events };
    await p.waitForSelector("#first-match"); assert.match(await p.textContent("#first-match"), /still checking.*40\.4123, -83\.2011.*Don't rely on it yet/s);
    await p.waitForSelector(".pin-guess"); assert.equal(await p.locator(".pin-best").count(), 0); assert.match(await p.textContent(".pin-guess"), /still checking/);
    now = job("inconclusive"); await p.waitForSelector("#first-match", { state: "detached" });
    await sleep(500); assert.doesNotMatch(await p.textContent("body"), /First match, still checking/); assert.equal(await p.locator(".pin-best").count(), 0); assert.deepEqual(p.problems, []); await p.close();
  },
  "FEAT-20261226-03: light and heavy work each run where Settings says, with the usual choice marked, and need a card": async (b, base) => {
    let sent; const info = (card) => ({ "GET /api/info": { version: "test", max_upload_bytes: 1e9, card } });
    const j = { ...job("found"), form: { ...job("found").form, device: "cpu" } }, d = structuredClone(sample("one-pass"));
    const p = await open(b, base, { ...info("NVIDIA GeForce RTX 3050"), ...files(d), [`GET /api/jobs/${ID}`]: j, [`POST /api/jobs/${ID}/rerun`]: (q) => { sent = q.postDataJSON(); return { status: 400, json: { error: "Stop here" } }; } });
    const on = () => p.$$eval("#runs-on [aria-pressed=true]", (x) => x.map((e) => e.textContent));
    const search = async () => { sent = null; await Promise.all([p.waitForResponse(/rerun/), p.click("#submit")]); return sent.device; };
    await go(p, base, `again-${ID}`); assert.equal(await search(), undefined, "the usual choice, not that of the search before");
    await p.click("#settings"); assert.deepEqual(await on(), ["ProcessorRecommended", "Graphics cardRecommended"]); assert.match(await p.textContent("#runs-on"), /RTX 3050/); await p.click('dialog button:has-text("Done")');
    for (const [light, heavy, device] of [["card", "card", "cuda"], ["cpu", "cpu", "cpu"], ["card", "cpu", "cuda-light"], ["cpu", "card", undefined]]) {
      await p.click("#settings"); await p.click(`[data-pref="light-${light}"]`); await p.click(`[data-pref="heavy-${heavy}"]`); await p.click('dialog button:has-text("Done")');
      assert.equal(await search(), device, `${light} ${heavy}`);
    }
    assert.deepEqual(p.problems.filter((x) => !/400/.test(x)), []); await p.close();
    const none = await open(b, base, info(null)); await go(none, base, "home"); await none.click("#settings");
    assert.match(await none.textContent("#runs-on"), /No NVIDIA graphics card/); assert.equal(await none.locator("#runs-on button:enabled").count(), 0); await none.close();
  },
  "FEAT-20261226-S2: a code opens the site on a phone, and only the computer itself offers it": async (b, base) => {
    const asked = [], code = ["101", "010", "111"], url = "https://192.168.1.5:8747/open/0123456789abcdef";
    let fail = true;
    const answer = (q) => { const { on } = JSON.parse(q.postData()); asked.push(on); return on && fail ? { status: 409, json: { error: "This computer isn't on a network." } } : on ? { url, code } : { url: null }; };
    const info = (phone) => ({ "GET /api/info": { version: "test", max_upload_bytes: 1e9, ...(phone && { phone }) }, "POST /api/phone": answer });
    let p = await open(b, base, info({ on: false })); await go(p, base, "new");
    await p.click("#phone summary"); await p.click("#phone-on"); await p.waitForSelector("text=This computer isn't on a network.");
    fail = false; await p.click("#phone-on"); await p.waitForSelector("#phone svg");
    assert.equal((await p.getAttribute("#phone path", "d")).match(/M/g).length, 6); assert.match(await p.textContent("#phone"), /192\.168\.1\.5:8747/); assert.doesNotMatch(await p.textContent("#phone"), /0123456789abcdef/);
    await p.click("#phone-off"); await p.waitForSelector("#phone-on"); assert.deepEqual(asked, [true, true, false]); await p.close();
    p = await open(b, base, info(null)); await go(p, base, "new"); await p.waitForSelector("#rec"); assert.ok(await p.isHidden("#phone")); assert.equal(asked.length, 3); await p.close();
  },
  "A phone that can't connect gets help, and a choice of connection": async (b, base) => {
    let step = "waiting"; const asked = [], addresses = [{ ip: "192.168.1.5", name: "Wi-Fi", unlikely: false }, { ip: "10.2.0.2", name: "Proton<b>VPN", unlikely: true }];
    const p = await open(b, base, { "GET /api/info": { version: "test", max_upload_bytes: 1e9, phone: { on: false } }, "GET /api/phone": () => ({ step }),
      "POST /api/phone": (q) => { const { on, ip } = JSON.parse(q.postData()); asked.push(ip || on); const at = ip || "192.168.1.5"; return on ? { url: `https://${at}:8747/open/abc`, code: ["1"], ip: at, addresses } : { url: null }; } });
    await p.clock.install(); await go(p, base, "new"); await p.click("#phone summary"); await p.click("#phone-on"); await p.waitForSelector("#phone-step");
    assert.match(await p.textContent("#phone-step"), /None has reached/); assert.equal(await p.getAttribute("#phone-help", "open"), null);
    assert.deepEqual(await p.locator("#phone-ip option").allTextContents(), ["Wi-Fi (192.168.1.5)", "Proton<b>VPN (10.2.0.2), probably a VPN or virtual network"]);
    for (let i = 0; i < 20; i++) { await p.clock.runFor(1500); await sleep(30); }
    await p.waitForSelector("#phone-help[open]"); assert.match(await p.textContent("#phone-help"), /same Wi-Fi/);
    await p.selectOption("#phone-ip", "10.2.0.2"); await p.waitForSelector("text=looks like the address of a VPN"); assert.deepEqual(asked, [true, "10.2.0.2"]);
    const until = async (words) => { for (let i = 0; i < 40; i++) { await p.clock.runFor(1500); await sleep(30); if (words.test(await p.textContent("#phone-step"))) return; } assert.fail(await p.textContent("#phone-step")); };
    await p.click("#phone-help summary"); step = "reached"; await until(/Something on the network.*If that was your phone.*visit this website/); assert.ok(await p.locator("#phone-help[open]").count(), "it may not have been the phone, so the help stays"); step = "open"; await until(/Your phone is connected/);
    assert.deepEqual(p.problems, []); await p.close();
    const w = await open(b, base, { "GET /api/info": { version: "test", max_upload_bytes: 1e9, phone: { on: false } }, "GET /api/phone": { step: "waiting" }, "POST /api/phone": { url: "https://192.168.1.5:8747/open/abc", code: ["1"], ip: "192.168.1.5", addresses } }, { userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64)" });
    await go(w, base, "new"); await w.click("#phone summary"); assert.match(await w.textContent("#phone"), /Windows asks.*Press Allow/); await w.click("#phone-on");
    assert.match(await w.locator("#phone-help li").first().textContent(), /pressed Cancel.*doesn't ask again/); await w.close();
  },
  "FEAT-20261226-S1: recordings of one spot are searched as one": async (b, base) => {
    const d = structuredClone(sample("one-pass")), other = { ...job("inconclusive"), id: "0123456789ab-cdef02", file_name: "bench <b>.wav", attempt: 1 }; let sent;
    const mine = job("found", { attempt: 1 }), far = { ...job("found"), id: "0123456789ab-cdef03", file_name: "far.wav", form: { start: "2026-09-08T09:23:30-04:00", near: "Boston" } }, noTime = { ...job("needs_input"), id: "0123456789ab-cdef04", file_name: "undated.wav", form: {} };
    const api = { ...files(d), [`GET /api/jobs/${ID}`]: mine, "GET /api/jobs": { jobs: [noTime, far, other, mine], total: 4 }, [`POST /api/jobs/${ID}/rerun`]: (q) => { sent = JSON.parse(q.postData()); return { status: 400, json: { error: "Stop here" } }; } };
    let p = await open(b, base, api); await go(p, base, `job-${ID}`);
    await p.click("#partners summary"); assert.ok(await p.isDisabled("#join"));
    assert.deepEqual((await p.locator("#partners label").allTextContents()).map((t) => t.split(",")[0]), ["bench <b>.wav", "far.wav"], "same place first, undated left out");
    await p.check("#partners input >> nth=0"); assert.equal(await p.textContent("#join"), "Search these 2 as one"); await p.click("#join");
    await p.waitForFunction(() => !document.querySelector("#join").disabled);
    assert.deepEqual([sent.also, sent.near, sent.engine], [[{ id: other.id, name: other.file_name }], mine.form.near, null]); assert.deepEqual(p.problems, []); await p.close();
    // The result: who counted, who didn't, and nothing that looks like an answer without one.
    const part = (role, extra = {}) => ({ audio: "/secret/audio.wav", role, duration_s: 60, passes: 1, start: { lo: 0, hi: 0, nominal: 1788873325, source: "" }, gain: 20, decoy: null, clock: null, aircraft: [], ...extra });
    d.result.recordings = [part("backs", { clock: { start_utc: "2026-09-08 13:15:25 UTC" }, aircraft: d.result.aircraft }), part("backs"), part("left_out", { why: "alone" })];
    const joined = { ...mine, form: { ...mine.form, also: [{ id: other.id, name: other.file_name }, { id: far.id, name: "far.wav" }] } };
    p = await open(b, base, { ...api, [`GET /api/jobs/${ID}`]: joined }); await go(p, base, `job-${ID}`);
    const text = await p.textContent("#together"); assert.match(text, /2 of 3 recordings fit one spot/); assert.match(text, /bench <b>\.wav/); assert.match(text, /08\/09\/26/); assert.doesNotMatch(text, /secret/); assert.match(text, /far\.wav.*can't overrule the first.*Left out/s);
    assert.equal(await p.locator("#together .tag.found").count(), 2);
    await go(p, base, `again-${ID}`); await p.waitForSelector("#also-row:not([hidden])"); assert.match(await p.textContent("#also-names"), /bench <b>\.wav, far\.wav/); await p.close();
    d.result.status = "inconclusive"; d.result.rejected = { ...d.result.location }; d.result.location = null; d.result.reasons = [{ code: "not_with_others", message: "It doesn't fit." }];
    p = await open(b, base, { ...api, ...files(d), [`GET /api/jobs/${ID}`]: { ...joined, outcome: { status: "inconclusive", message: "", needs: [], summary: {} } } }); await go(p, base, `job-${ID}`);
    assert.equal(await p.locator("#together .tag.found").count(), 0); assert.match(await p.textContent("#panel"), /search from there without this one/); assert.deepEqual(p.problems, []); await p.close();
  },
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

  async "FEAT-20261227-01: a match without one spot shows its area and a guess, never an answer"(b, base) {
    const d = sample("one-pass"), at = d.result.posterior.answer, reasons = [{ code: "far_spots", message: "the sound narrows it down to an area of 23 km², not to one spot." }];
    const page = async (reasons) => { const r = { ...d.result, status: "inconclusive", location: null, confidence: null, reasons, rejected: { ...d.result.location } }; const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("inconclusive"), ...files({ ...d, result: r }) }); await go(p, base, `job-${ID}`); await p.waitForSelector("h1"); return p; };
    let p = await page(reasons); await p.waitForSelector(".pin-guess");
    assert.match(await p.textContent("h1"), /Can't tell the exact spot, only the area/); assert.equal(await p.$(".pin-best"), null);
    const said = await p.textContent("#narrowed"); assert.match(said, /Best guess, not confirmed: /); assert.ok(said.includes(`${at.lat.toFixed(5)}, ${at.lon.toFixed(5)}`), said);
    assert.equal(await p.evaluate(() => globalThis.dopplerprint.map.data.region.features?.length > 0), true, "the area is on the map at once");
    assert.match(await p.textContent("#sharing"), /gives an area away/); assert.doesNotMatch(await p.textContent("body"), /Copy coordinates|Recorded near/);
    if (process.env.SHOTS) { await sleep(1500); await p.screenshot({ path: `${process.env.SHOTS}/narrowed.png` }); } assert.deepEqual(p.problems, []); await p.close();
    assert.match(said, /21 times in 23/); p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("inconclusive"), ...files({ ...d, result: { ...d.result, status: "inconclusive", location: null, confidence: null, reasons, rejected: d.result.location, posterior: { ...d.result.posterior, calibrated: false } } }) }); await go(p, base, `job-${ID}`); await p.waitForSelector("#narrowed"); const untested = await p.textContent("#narrowed"); assert.match(untested, /weren't tested/); assert.doesNotMatch(untested, /in 23/); await p.close();
    // BUG-20261227-18: what was already given isn't asked for again.
    const tips = async (r) => { const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("inconclusive"), ...files({ ...d, result: { ...d.result, status: "inconclusive", location: null, confidence: null, reasons, rejected: d.result.location, ...r } }) }); await go(p, base, `job-${ID}`); await p.waitForSelector("#narrowed"); const t = await p.textContent("#panel"); await p.close(); return t; };
    assert.match(await tips({ start: { lo: 0, hi: 240 } }), /know the start time to within 10 seconds.*second plane/); const known = await tips({ start: { lo: 0, hi: 20 }, aircraft: [d.result.aircraft[0], { ...d.result.aircraft[0], icao24: "a00001" }] }); assert.doesNotMatch(known, /know the start time|second plane in it/); assert.match(known, /Another recording from the same spot/);
    // With luck not ruled out as well there is no area to trust.
    p = await page([...reasons, { code: "chance_match", message: "may be chance." }]); assert.equal(await p.$("#narrowed"), null); assert.equal(await p.$(".pin-guess"), null); await p.close();
  },

  async "BUG-20261228-02: a narrowed result with other planes that fit opens on its area"(b, base) {
    const d = sample("one-pass"), at = d.result.location, plane = d.result.aircraft[0], one = (rank, registration) => ({ rank, lat: at.lat, lon: at.lon, score: 140, score_gap: rank - 1, clock: d.result.clock, aircraft: [{ ...plane, registration }] });
    const r = { ...d.result, status: "inconclusive", location: null, confidence: null, reasons: [{ code: "far_spots", message: "an area." }], rejected: { ...at }, possible: [one(1, "N111AA"), one(2, "N222ZZ")] }, report = (rank) => ({ ...r, posterior: null, possible: undefined, reasons: [{ code: "possible", message: "not confirmed." }], aircraft: r.possible[rank - 1].aircraft });
    const extra = Object.fromEntries([1, 2].flatMap((n) => [[`GET /api/jobs/${ID}/files/possible-${n}.json`, report(n)], [`GET /api/jobs/${ID}/files/possible-${n}.geojson`, d.geojson]]));
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("inconclusive"), ...files({ ...d, result: r }), ...extra }); await go(p, base, `job-${ID}`); await p.waitForSelector("#narrowed");
    const regions = () => p.evaluate(() => globalThis.dopplerprint.map.data.region.features.length); assert.ok(await regions() > 0); assert.equal((await p.$$("#possible-tabs button")).length, 2); assert.match(await p.textContent("#panel"), /Could it be luck/);
    await p.click("#possible-tab-2"); await p.waitForSelector("#possible"); assert.equal(await p.$("#narrowed"), null); assert.match(await p.textContent("#possible"), /not confirmed/);
    await p.click("text=Back to the area"); await p.waitForSelector("#narrowed"); assert.ok(await regions() > 0); assert.equal(await p.$(".pin-best"), null);
    assert.deepEqual(p.problems, []); await p.close();
  },

  async "BUG-20261228-01: a picture and a report of a narrowed result say the same as the page, and not where"(b, base) {
    const d = sample("one-pass"), r = { ...d.result, status: "inconclusive", location: null, confidence: null, reasons: [{ code: "far_spots", message: "the sound narrows it down to an area of 23 km²." }], rejected: { ...d.result.location } };
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("inconclusive"), ...files({ ...d, result: r }) }); await go(p, base, `job-${ID}`); await p.waitForSelector("#narrowed");
    const [card, paper] = await p.evaluate(async (r) => { const { lines } = await import("./card.js"), { page } = await import("./report.js"), c = { result: r, job: { id: "x" }, title: "walk.wav", events: [] }; return [lines(c).map((l) => l[1]).join(" "), page(c, { spec: null, pic: null, credit: "" })]; }, r);
    for (const t of [card, paper]) { assert.match(t, /only the area/); assert.match(t, /better than luck/); assert.match(t, /23 km²/); assert.doesNotMatch(t, /isn't strong enough|40\.4\d|83\.2\d/); }
    assert.deepEqual(p.problems, []); await p.close();
  },

  async "Advice before sharing fits the verdict and never repeats the place"(b, base) {
    const d = sample("one-pass"), advice = async (status, r) => {
      const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job(status), ...files({ ...d, result: { ...d.result, ...r } }) });
      await go(p, base, `job-${ID}`); await p.click("#sharing summary");
      const t = await p.textContent("#sharing"); assert.deepEqual(p.problems, []); await p.close();
      assert.doesNotMatch(t, /-?\d+\.\d{3}/, "no coordinates"); return t;
    };
    const none = { status: "inconclusive", location: null, posterior: null };
    assert.match(await advice("found", {}), /gives its place away.*about.*without its sound/s);
    assert.match(await advice("inconclusive", { ...none, events_found: 2 }), /doesn't make it safe.*without its sound/s);
    const quiet = await advice("inconclusive", { ...none, events_found: 0 });
    assert.match(quiet, /No aircraft was heard.*can be missed/); assert.doesNotMatch(quiet, /without its sound/);
  },

  async "Report: one page with nothing to fetch or run, that shows the place only for an answer"(b, base) {
    const d = sample("one-pass"), name = "<img src=x onerror=alert(1)>.wav", make = async (status, r) => {
      const j = { ...job(status), file_name: name, form: { ...job(status).form, also: [{ id: "0123456789ab-cdef02", name: "other.wav" }] } }, p = await open(b, base, { [`GET /api/jobs/${ID}`]: j, ...files({ ...d, result: { ...d.result, ...r } }) }, { colorScheme: "dark" });
      await p.addInitScript((id) => localStorage.setItem("dopplerprint-spots", JSON.stringify({ [id]: [-83.22222, 40.41111] })), ID);
      await go(p, base, `job-${ID}`); await p.click("#report"); const said = await p.textContent("#report-offer");
      await p.waitForSelector("#report-save:enabled", { timeout: 60000 });
      const [tab] = await Promise.all([p.context().waitForEvent("page"), p.click("#report-open")]); await tab.waitForSelector("footer"); assert.match(await tab.title(), /recording/); await tab.close();
      const [f] = await Promise.all([p.waitForEvent("download"), p.click("#report-save")]), html = fs.readFileSync(await f.path(), "utf8"); assert.deepEqual(p.problems, []); await p.close();
      // As the person who gets it: any request at all is a fault.
      const q = await b.newPage(), asked = []; await q.route(/^(?!data:)/, (x) => { asked.push(x.request().url()); return x.abort(); }); await q.setContent(html);
      const seen = { said, html, text: await q.textContent("body"), pics: await q.$$eval("img, image", (e) => e.length), live: await q.$$eval("script, button, iframe, [onerror]", (e) => e.length) };
      const map = await q.$eval("body > figure img", async (i) => { await i.decode(); const cv = document.createElement("canvas"), g = cv.getContext("2d"); cv.width = 100; cv.height = 56; g.drawImage(i, 0, 0, 100, 56); const px = g.getImageData(0, 0, 100, 56).data; return { light: px.reduce((a, v) => a + v, 0) / px.length, colours: new Set(new Uint32Array(px.buffer)).size }; }).catch(() => null);
      await q.close(); assert.deepEqual(asked, []); assert.equal(seen.live, 0); assert.ok(seen.text.includes(name)); assert.doesNotMatch(html, /40\.41111|83\.22222/, "the true spot stays in the browser");
      return { ...seen, map };
    };
    const part = (role) => ({ role, start: { nominal: 1788873812 }, clock: { start_utc: "2026-09-08 13:23:20 UTC" }, aircraft: [] });
    const yes = await make("found", { clock_check: { corrected: false, pinned: false, earliest_s: -30, latest_s: 20, given_tolerance_s: 60, searched_s: 120, moves_m: 700 }, recordings: [part("backs"), part("left_out")] });
    assert.match(yes.text, /Recordings searched together.*other\.wav.*Left out.*If the clock was 30 seconds off, the true spot is about 700 m/s); assert.doesNotMatch(yes.html, /href="#/);
    assert.match(yes.said, /shows where and when.*nor is the true spot you gave/s); assert.match(yes.text, /Recorded near 40\.41267, -83\.20107.*medium.*N1134F.*Could it be luck.*keep in mind/s);
    assert.equal(yes.pics, 2); assert.ok(yes.map.colours > 100 && yes.map.light > 150, `a day map with something on it: ${JSON.stringify(yes.map)}`);
    const no = await make("inconclusive", { status: "inconclusive", location: null, rejected: { lat: 40.412657, lon: -83.201223, score: 100 }, reasons: [{ code: "chance_match", message: `it could be luck near ${d.result.area.label}.` }], flight_logs: ["my farm.gpx"], recordings: [part("left_out"), part("left_out")] });
    assert.match(no.said, /gives no location and doesn't name the place you searched/); assert.doesNotMatch(no.html, /my farm|bench|other\.wav/); assert.ok(!no.html.includes(d.result.area.label), "the place searched can be where it was made"); assert.match(no.text, /it could be luck near the place searched/i); assert.match(no.text, /Can't tell where.*It could be luck/s); assert.doesNotMatch(no.html, /40\.4126|83\.2012|N1134F|Recorded near/); assert.equal(no.pics, 1); assert.equal(no.map, null);
  },

  async "BUG-20261226-29 and 30 a report's map is a day chart whatever is on show, and closing the dialog ends its work"(b, base) {
    const p = await open(b, base); await go(p, base, "example-one-pass"); await p.waitForSelector("#report");
    const got = await p.evaluate(async () => {
      const { map } = globalThis.dopplerprint, was = { ...map.s }; Object.assign(map.s, { imagery: true, terrain: true, base: "imagery" });
      const photo = map.style({}).layers.map((l) => l.type); map.s.base = "terrain"; const hills = map.style({}); Object.assign(map.s, was);
      const none = { heat: { type: "FeatureCollection", features: [] } }, size = [300, 200], pts = [[-83.2, 40.4], [-83.1, 40.5]], stop = new AbortController(), own = Object.hasOwn(map.map, "triggerRepaint");
      const one = map.still(pts, none, size, () => {}, stop.signal), two = map.still(pts, none, size, () => {}); stop.abort();
      const first = await one, resting = Object.hasOwn(map.map, "triggerRepaint"), second = await two;
      return { raster: photo.includes("raster"), hills: hills.layers.some((l) => l.type === "hillshade") || !!hills.sources.relief, first, resting, second: !!second?.url, after: Object.hasOwn(map.map, "triggerRepaint") === own, left: document.querySelectorAll("body > div[style*='-9999px']").length };
    });
    assert.deepEqual(got, { raster: false, hills: false, first: null, resting: true, second: true, after: true, left: 0 }); assert.deepEqual(p.problems, []);
  },

  async "FEAT-20261226-04: a result as one picture, with a place only for an answer"(b, base) {
    const d = sample("one-pass"), spot = /40\.4\d|83\.2\d/, make = async (status, r, extra = {}) => {
      const sent = [], p = await open(b, base, { [`GET /api/jobs/${ID}`]: { ...job(status), file_name: "walk.wav", ...extra }, ...files({ ...d, result: { ...d.result, ...r } }) }, { colorScheme: "dark" });
      // What is written on the picture, as the browser is asked to write it.
      await p.addInitScript(() => { globalThis.wrote = []; globalThis.rings = 0; const { fillText, arc } = CanvasRenderingContext2D.prototype; CanvasRenderingContext2D.prototype.fillText = function (t, ...a) { globalThis.wrote.push(t); return fillText.call(this, t, ...a); }; CanvasRenderingContext2D.prototype.arc = function (...a) { globalThis.rings++; return arc.apply(this, a); }; });
      await go(p, base, `job-${ID}`); const page = await p.textContent("#panel"); await p.evaluate(() => { globalThis.wrote = []; globalThis.rings = 0; });
      p.on("request", (q) => q.method() !== "GET" && sent.push(q.url()));
      await p.click("#result-card"); await p.waitForSelector("#card-save:enabled", { timeout: 60000 }); await p.waitForFunction(() => document.querySelector("#card-shown").naturalWidth);
      const [f] = await Promise.all([p.waitForEvent("download"), p.click("#card-save")]); assert.equal(f.suggestedFilename(), "walk-result.png");
      if (process.env.SHOTS) { await f.saveAs(`${process.env.SHOTS}/card-${status}-${r.claim?.fit || "plain"}.png`); await p.screenshot({ path: `${process.env.SHOTS}/card-page-${status}.png` }); }
      const seen = { page, text: (await p.evaluate(() => globalThis.wrote)).join(" "), said: await p.textContent("#card-offer"), rings: await p.evaluate(() => globalThis.rings), size: await p.$eval("#card-shown", (i) => [i.naturalWidth, i.naturalHeight]) };
      assert.deepEqual([sent, p.problems], [[], []]); await p.close(); return seen;
    };
    const claim = (fit) => ({ fit, message: "About the claim.", place: { lat: 41.98765, lon: -84.98765, radius_km: 1, label: "Claimtown" } });
    const yes = await make("found", { claim: claim("consistent"), noisy: true });
    assert.match(yes.text, /Recorded near 40\.41267, -83\.20107.*Confidence: medium.*region covers.*9 times in 10.*Recording started \d\d\/\d\d\/\d\d.*N1134F.*The claimed place fits\..*noisy.*OpenStreetMap/s);
    assert.match(yes.said, /exactly where and when.*hasn't been sent anywhere/s); assert.ok(yes.rings > 0, "the spot is marked on the map"); assert.equal(yes.size[0], 1620);
    for (const t of ["Recorded near 40.41267, -83.20107", "Confidence: medium", "The claimed place fits"]) assert.ok(yes.page.includes(t), `the page says it the same way: ${t}`);
    const no = await make("inconclusive", { status: "inconclusive", location: null, rejected: { lat: 40.412657, lon: -83.201223, score: 100 }, reasons: [{ code: "chance_match", message: "it could be luck near Secretville" }], area: { ...d.result.area, label: "Secretville" }, claim: claim("does_not_fit") });
    assert.match(no.text, /Can't tell where this was recorded.*It could be luck near the place searched\..*no location is given.*Can't tell if the claimed place is right/s); assert.equal(no.rings, 0, "no pin"); assert.doesNotMatch(no.text, /OpenStreetMap/, "no map, so no credit for one");
    assert.doesNotMatch(no.text, spot); assert.doesNotMatch(no.text, /N1134F|Claimtown|Secretville|41\.98|Confidence|started|doesn't fit|Recorded near/); assert.match(no.said, /gives no location/);
  },

  async "BUG-02 the wrong-hour example says how far the search got"(b, base) {
    const p = await open(b, base);
    await go(p, base, "example-wrong-hour");
    await p.click("#considered summary");
    assert.match(await p.textContent("#considered"), /heard 1 possible aircraft pass .*logged flight.*nothing to show on the map/);
    assert.equal(await p.$(".pin-best, .pin-guess"), null);
    assert.deepEqual(p.problems, []);
  },

  async "The sample without an answer says its empty map is on purpose, and only that one does"(b, base) {
    const p = await open(b, base);
    await go(p, base, "samples"); await p.waitForSelector(".samples");
    assert.match(await p.textContent(".samples li:last-child"), /What a wrong start time does.*on purpose/s);
    await p.click(".samples li:last-child a"); await p.waitForSelector("#blank:not([hidden])"); await sleep(800);
    if (process.env.SHOTS) await p.screenshot({ path: `${process.env.SHOTS}/no-answer.png` });
    assert.match(await p.textContent("#blank"), /empty on purpose.*won't guess/s);
    await go(p, base, "example-one-pass"); assert.ok(await p.isHidden("#blank"));
    await go(p, base, "new"); assert.ok(await p.isHidden("#blank"));
    const q = await open(b, base, { [`GET /api/jobs/${ID}`]: job("inconclusive"), ...files(sample("wrong-hour")) });
    await go(q, base, `job-${ID}`); await q.waitForSelector("#blank:not([hidden])");
    assert.doesNotMatch(await q.textContent("#blank"), /on purpose/, "the user's own recording");
    assert.deepEqual([...p.problems, ...q.problems], []);
  },

  async "Curves: a key says what each line is, and snapping is explained"(b, base) {
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("found"), [`POST /api/jobs/${ID}/trace`]: sample("one-pass-trace"), [`POST /api/jobs/${ID}/fit`]: sample("one-pass-trace").passes[0] });
    await p.goto(`${base}#trace-${ID}`); await p.waitForSelector(".curves li");
    const key = () => p.$$eval(".chart-key li", (e) => e.map((x) => x.textContent));
    assert.deepEqual(await key(), ["The curve the search uses", "The sound it was fitted to"]);
    await p.click('[data-act="see-f0"]'); await p.click("text=Adjust this curve"); await p.waitForSelector(".grab");
    assert.ok((await key()).includes("Through your points")); assert.match(await p.textContent(".caption"), /strongest sound near them.*untick Snap to the nearest line/s);
    if (process.env.SHOTS) await p.screenshot({ path: `${process.env.SHOTS}/curve-key.png` });
    await p.click(".how-steps button >> nth=4"); assert.deepEqual(await key(), ["Kept", "Turned down"]);
    await p.click(".how-steps button >> nth=0"); assert.deepEqual(await key(), []);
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
    await setStart(p, "2026-01-02T03:04:05"); await p.selectOption("#tol", "3600"); await p.selectOption("#tz", { index: 3 });
    await p.evaluate((h) => { location.hash = h; }, `again-${ID}`);
    await p.waitForFunction(() => /walk/.test(document.querySelector("#file-name")?.textContent));
    assert.deepEqual([await startOf(p), await p.inputValue("#tol"), await p.inputValue("#tz")], ["", "120", zone]);
    assert.deepEqual([await p.isVisible("#rec"), await p.isVisible("#coming")], [false, false], "this recording is already made");
    await p.setInputFiles("#file", { name: "other.mp3", mimeType: "audio/mpeg", buffer: mp3 }); await p.waitForSelector("#rec"); assert.deepEqual(p.problems, []);
  },

  async "the flight data choice is sent only with a place, and comes back when searching again"(b, base) {
    const again = job("needs_input", { form: { start: null, tolerance_s: null, near: "40.4246, -83.2120", radius_km: null, flights: "day" }, files: {} });
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: again });
    await go(p, base, `again-${ID}`);
    await p.waitForFunction(() => document.querySelector("#flights")?.value === "day");
    await p.click("#f-more summary");
    assert.match(await p.innerText("#flights-hint"), /3\.5 GB once/);
    await p.selectOption("#flights", "area");
    assert.match(await p.innerText("#flights-hint"), /0\.1 to 0\.6 GB/);
    await p.fill("#near", "");
    assert.match(await p.innerText("#flights-hint"), /whole country/);
  },

  async "An unknown date: what the search takes is shown first, more disk space has to be allowed, and all of it is sent"(b, base) {
    let sent, slow = 0; const asked = [], j = job("inconclusive", { files: {} });
    const p = await open(b, base, { "POST /api/jobs": (q) => { sent = JSON.parse(decodeURIComponent(q.headers()["x-locate"])); return { status: 202, json: j }; }, [`GET /api/jobs/${ID}`]: j,
      "POST /api/estimate": async (q) => { const f = q.postDataJSON(); asked.push(f); await sleep(slow); const any = f.tolerance_s === 43200, n = (f.days || 1) * (any ? 24 : 1); return { days: f.days || 1, windows: n, checkable: !any, download_gb: 0.4 * f.days, disk_gb: f.days, used_gb: 2, limit_gb: 20, search_s: [60 * n, any ? 60 * n : 600 * n], device: "cpu" }; } });
    await go(p, base, "new");
    await p.setInputFiles("#file", { name: "walk.mp3", mimeType: "audio/mpeg", buffer: mp3 });
    await setStart(p, "2026-10-30T09:24"); await p.selectOption("#tz", { index: 0 });
    await sleep(600); assert.equal(asked.length, 0, "an ordinary search asks nothing"); assert.ok(!(await p.isVisible("#scope")));
    await p.selectOption("#days", "7");
    await p.waitForFunction(() => /downloads about/.test(document.querySelector("#scope-text").textContent));
    assert.match(await p.textContent("#scope-text"), /7 searches over 7 days.*2\.8 GB.*7\.0 GB of disk space.*7 minutes.*70 minutes/);
    assert.match(await p.textContent("#start-hint"), /around 09:24 on each day from 30\/10\/26 to 05\/11\/26.*clocks change/);
    assert.match(await p.textContent("#scope-luck"), /covers every day at once/); assert.ok(!(await p.isVisible("#disk")));
    const n = asked.length; await p.locator("#near").pressSequentially("Marion"); await sleep(600); assert.equal(asked.length, n, "a half-typed place is not looked up"); await p.locator("#near").blur();
    await p.selectOption("#days", "31"); await p.selectOption("#tol", "43200");
    await p.waitForFunction(() => /744 searches/.test(document.querySelector("#scope-text").textContent));
    assert.match(await p.textContent("#scope-luck"), /only list possible matches/); assert.match(await p.textContent("#start-hint"), /every hour on each day/);
    if (process.env.SHOTS) { await p.locator("#scope").scrollIntoViewIfNeeded(); await p.screenshot({ path: `${process.env.SHOTS}/scope.png` }); }
    await p.click("#submit"); assert.match(await p.textContent("#form-error"), /more disk space/); assert.equal(sent, undefined);
    // The yes belongs to the search it was given for: gone for an ordinary one, asked again for a bigger one.
    await p.check("#disk"); await p.selectOption("#days", "1"); await p.selectOption("#tol", "60"); assert.ok(!(await p.isVisible("#scope")));
    assert.equal(await p.evaluate(() => globalThis.dopplerprint.form.values().max_gb), undefined, "an ordinary search asks for no extra space");
    // Pressing Locate before the estimate is there shows it first.
    slow = 2000; await p.selectOption("#tol", "43200"); await p.selectOption("#days", "31"); await p.click("#submit");
    assert.match(await p.textContent("#form-error"), /what this search takes/); assert.equal(sent, undefined);
    await p.waitForFunction(() => /744 searches/.test(document.querySelector("#scope-text").textContent)); assert.ok(await p.isChecked("#disk"), "the same space was allowed before");
    await p.click("#submit"); await p.waitForSelector('h1:has-text("Can\'t tell")');
    assert.deepEqual([sent.days, sent.max_gb, sent.tolerance_s, sent.start, sent.near], [31, 34, 43200, "2026-10-30T12:00:00-04:00", "Marion"]);
    assert.deepEqual(p.problems, []);
  },

  async "An unknown date: a disk without room is named, and asked about again once some was made"(b, base) {
    let free = 1, sent = 0; const j = job("inconclusive", { files: {} });
    const p = await open(b, base, { "POST /api/jobs": () => { sent++; return { status: 202, json: j }; }, [`GET /api/jobs/${ID}`]: j,
      "POST /api/estimate": () => ({ days: 7, windows: 7, checkable: true, download_gb: 3, disk_gb: 7, used_gb: 2, limit_gb: 20, free_gb: free, search_s: [60, 600], device: "cpu" }) });
    await go(p, base, "new");
    await p.setInputFiles("#file", { name: "walk.mp3", mimeType: "audio/mpeg", buffer: mp3 });
    await setStart(p, "2026-10-30T09:24"); await p.selectOption("#days", "7");
    await p.waitForFunction(() => /Only 1\.0 GB are free/.test(document.querySelector("#scope-text").textContent));
    await p.click("#submit"); assert.match(await p.textContent("#form-error"), /doesn't have room/); assert.equal(sent, 0);
    free = 50; await p.click("#submit"); await p.waitForFunction(() => !/are free/.test(document.querySelector("#scope-text").textContent) && /downloads about/.test(document.querySelector("#scope-text").textContent));
    await p.click("#submit"); await p.waitForSelector('h1:has-text("Can\'t tell")'); assert.equal(sent, 1);
    assert.deepEqual(p.problems, []);
  },

  async "An unknown date: any time of day needs the date, days to come are named, and a failed estimate doesn't block"(b, base) {
    let est = { days: 2, windows: 2, future_from_utc: "2026-11-01 13:10:00 UTC", checkable: true, download_gb: 0, disk_gb: 0, used_gb: 2, limit_gb: 20, search_s: [60, 600], device: "cpu" }, sent = 0, slow = 0; const j = job("inconclusive", { files: {} });
    const p = await open(b, base, { "POST /api/estimate": async () => { await sleep(slow); return est; }, "POST /api/jobs": () => { sent++; return { status: 202, json: j }; }, [`GET /api/jobs/${ID}`]: j });
    await go(p, base, "new"); await p.setInputFiles("#file", { name: "walk.mp3", mimeType: "audio/mpeg", buffer: mp3 });
    await p.selectOption("#tol", "43200"); assert.match(await p.textContent("#start-hint"), /Fill in the first date/);
    await p.click("#submit"); assert.match(await p.textContent("#form-error"), /first date/); assert.equal(sent, 0);
    await p.selectOption("#tol", "60"); await setStart(p, "2026-10-30T09:24"); await p.selectOption("#days", "7");
    await p.waitForFunction(() => /over 2 days\. Times from 01\/11\/26 13:10:00 UTC on are still to come/.test(document.querySelector("#scope-text").textContent));
    est = { status: 422, json: { error: "No place called Nowhere." } }; slow = 2000; await p.selectOption("#days", "14"); await p.click("#submit"); assert.equal(sent, 0);
    await p.waitForFunction(() => /Nowhere/.test(document.querySelector("#scope-text").textContent));
    await p.click("#submit"); await p.waitForSelector('h1:has-text("Can\'t tell")'); assert.equal(sent, 1);
  },

  async "An unknown date comes back when searching again, and a search turned down for lack of space can be allowed more"(b, base) {
    const form = { ...job("found").form, days: 5, tolerance_s: 43200, start: "2026-09-08T12:00:00-04:00" }, est = { days: 5, windows: 120, checkable: false, download_gb: 3, disk_gb: 4, used_gb: 19, limit_gb: 20, search_s: [600, 600], device: "cuda (NVIDIA A100)" };
    let j = job("inconclusive", { form }); const p = await open(b, base, { [`GET /api/jobs/${ID}`]: () => j, "POST /api/estimate": () => est });
    await go(p, base, `again-${ID}`); await p.waitForSelector("#disk-row:not([hidden])");
    assert.deepEqual([await p.inputValue("#days"), await p.inputValue("#tol")], ["5", "43200"]); assert.match(await p.textContent("#scope-text"), /graphics card.*haven't been tested/);
    j = job("needs_input", { form: { ...form, days: undefined, tolerance_s: 60 }, outcome: { status: "needs_input", message: "Downloading needs up to 2 GB of cache; allow more disk space.", needs: [], summary: {} } });
    await p.goto("about:blank"); await go(p, base, `job-${ID}`); await p.waitForSelector("#disk-row:not([hidden])"); assert.equal(await p.inputValue("#days"), "1");
    // The file's own time was used, so there is no start to work the space out from yet.
    j = job("needs_input", { form: { ...form, days: undefined, tolerance_s: 60, start: null }, outcome: j.outcome });
    await p.goto("about:blank"); await go(p, base, `job-${ID}`); await p.waitForSelector("#scope:not([hidden])"); assert.match(await p.textContent("#scope-text"), /Fill in the start time.*allow it more disk space/); assert.ok(!(await p.isVisible("#disk")));
    await p.click("#submit"); assert.match(await p.textContent("#form-error"), /Fill in the start time/);
    await setStart(p, "2026-09-08T09:24"); await p.waitForSelector("#disk-row:not([hidden])"); assert.deepEqual(p.problems, []);
  },

  async "FEAT-20261226-01: what the sound says about the start time"(b, base) {
    const d = sample("one-pass"), check = { corrected: false, pinned: false, earliest_s: -52, latest_s: 41, given_tolerance_s: 10, searched_s: 120, moves_m: 1800 };
    const said = async (off, clock_check) => {
      const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("found"), ...files({ ...d, result: { ...d.result, clock: { ...d.result.clock, offset_from_given_s: off }, clock_check } }) });
      await go(p, base, `job-${ID}`); await p.waitForSelector("h1"); const t = await p.$("#clock-check") && await p.textContent("#clock-check"); assert.deepEqual(p.problems, []);
      if (process.env.SHOTS && t) { await p.locator("#clock-check").scrollIntoViewIfNeeded(); await p.screenshot({ path: `${process.env.SHOTS}/clock-${check.pinned}-${off}.png` }); } await p.close(); return t;
    };
    assert.match(await said(4, check), /started 4 seconds later than.*can't confirm the start time: other starts fit about as well, the earliest 52 seconds earlier and the latest 41 seconds later.*30 seconds off, the true spot is about 1\.\d (km|mi) from here/);
    assert.match(await said(4, { ...check, pinned: true, moves_m: null }), /No other start within 2 minutes fits/);
    assert.match(await said(-74, { ...check, corrected: true, pinned: true, moves_m: null }), /probably wrong.*no start within 10 seconds of the time given.*started 74 seconds earlier/);
    assert.match(await said(9, { ...check, better_s: 18, moves_m: null }), /may be wrong.*fits better if the recording started 18 seconds later than the time given.*just outside the 10 seconds allowed/);
    assert.match(await said(4, { ...check, moves_m: null }), /rests on the time\. How far the spot would move with another start couldn't be told/);
    assert.equal(await said(-74, undefined), null);
    const far = await said(45, { ...check, offset_s: 45, uncertain_s: 20, far_off: true });
    assert.match(far, /^The clock may be wrong.*Estimated clock error: the recording started 45 seconds later than the time given, give or take 20 seconds\. Check the clock/); assert.match(await said(-45, { ...check, offset_s: -45, uncertain_s: 20, far_off: true }), /started 45 seconds earlier than the time given, give/); assert.doesNotMatch(await said(4, { ...check, offset_s: 4, uncertain_s: 46, far_off: false }), /may be wrong|Check the clock/);
  },

  async "Possible matches have a tab each, with their own values and map, and none looks like an answer"(b, base) {
    const d = sample("one-pass"), far = moved(d, 0.05), at = d.result.location, plane = d.result.aircraft[0], clock = d.result.clock;
    const p1 = { rank: 1, lat: at.lat, lon: at.lon, score: 142, score_gap: 0, clock, aircraft: [plane] }, p2 = { rank: 2, lat: at.lat, lon: at.lon + 0.05, score: 139, score_gap: 3, clock: { ...clock, start_utc: "2026-09-10 13:20:00 UTC" }, aircraft: [{ ...plane, registration: "N222ZZ" }] };
    const one = (x, p) => ({ ...x.result, status: "inconclusive", location: null, posterior: null, confidence: null, alternatives: [], rejected: { lat: p.lat, lon: p.lon, score: p.score }, clock: p.clock, aircraft: p.aircraft });
    const extra = Object.fromEntries([[d, p1], [far, p2]].flatMap(([x, p]) => [[`GET /api/jobs/${ID}/files/possible-${p.rank}.json`, one(x, p)], [`GET /api/jobs/${ID}/files/possible-${p.rank}.geojson`, x.geojson]]));
    const days = { days: 7, from_utc: "2026-09-04 13:00:00 UTC", to_utc: "2026-09-10 14:00:00 UTC", windows: 7, empty: 1, skipped: ["2026-09-09 UTC"], future_from_utc: "2026-09-10 14:00:00 UTC", checkable: true };
    const page = async (status, r) => { const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job(status), ...files({ ...d, result: { ...d.result, days, possible: [p1, p2], ...r } }), ...extra }); await go(p, base, `job-${ID}`); await p.waitForSelector("#possible-tabs"); return p; };
    const mic = (p) => p.evaluate(() => globalThis.dopplerprint.map.pins.get("guess")?.getLngLat().lng);

    let p = await page("inconclusive", { status: "inconclusive", location: null, posterior: null, confidence: null, rejected: { lat: at.lat, lon: at.lon, score: 142 }, reasons: [{ code: "other_time", message: "a flight at another time fits as well" }] });
    assert.match(await p.textContent("h1"), /Can't tell/); assert.deepEqual(await p.$$eval("#possible-tabs strong", (e) => e.map((x) => x.textContent)), [plane.registration, "N222ZZ"]);
    assert.match(await p.textContent("#possible"), /not confirmed/); assert.match(await p.textContent("#days"), /7 searches.*Times from 10\/09\/26 14:00:00 UTC on.*missing for 09\/09\/26 UTC/s);
    await p.waitForSelector(".pin-guess"); assert.ok(Math.abs(await mic(p) - at.lon) < 1e-6);
    await p.focus("#possible-tab-1"); await p.keyboard.press("ArrowRight"); await p.waitForFunction(() => /If it was N222ZZ/.test(document.querySelector("#possible").textContent));
    assert.match(await p.textContent("#possible"), /10\/09\/26 13:20:00 UTC.*3\.0 below the best/s); assert.ok(Math.abs(await mic(p) - at.lon - 0.05) < 1e-6);
    assert.equal(await p.evaluate(() => document.activeElement.id), "possible-tab-2"); assert.equal(await p.$(".pin-best"), null); assert.doesNotMatch(await p.textContent("#panel"), /Recorded near|Confidence:/);
    assert.deepEqual(p.problems, []); if (process.env.SHOTS) await p.screenshot({ path: `${process.env.SHOTS}/possible.png` }); await p.close();

    p = await page("found", {});
    assert.match(await p.textContent("h1"), /Recorded near/); assert.deepEqual(await p.$$eval("#possible-tabs strong", (e) => e.map((x) => x.textContent)), ["Answer", "N222ZZ"]); await p.waitForSelector(".pin-best");
    await p.click("#possible-tab-2"); await p.waitForSelector(".pin-guess"); assert.equal(await p.$(".pin-best"), null); assert.equal(await p.$("h1"), null);
    await p.click('button:has-text("Back to the answer")'); await p.waitForSelector(".pin-best"); assert.match(await p.textContent("h1"), /Recorded near/); assert.equal(await p.$(".pin-guess"), null);
    assert.deepEqual(p.problems, []); await p.close();

    // The newest tab wins, however long an earlier one takes to load. A nationwide search has no rejected spot of its own.
    p = await page("inconclusive", { status: "inconclusive", location: null, posterior: null, confidence: null, rejected: null, reasons: [{ code: "other_time", message: "a flight at another time fits as well" }] });
    await p.click("#possible-tab-2"); await p.waitForFunction(() => /If it was N222ZZ/.test(document.querySelector("#possible").textContent));
    let late; await p.route("**/files/possible-1.json", async (r) => { late = r; });
    await p.click("#possible-tab-1"); await sleep(100); await p.click("#possible-tab-2"); await sleep(300); await late.fallback(); await sleep(400);
    assert.match(await p.textContent("#possible"), /If it was N222ZZ/); assert.ok(Math.abs(await mic(p) - at.lon - 0.05) < 1e-6);
    assert.deepEqual(p.problems, []);
  },

  async "the engine choice explains itself, needs a place for the second engine, and is sent"(b, base) {
    const again = job("needs_input", { form: { start: null, tolerance_s: null, near: "40.4246, -83.2120", radius_km: null, engine: "geodoppler" }, files: {} });
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: again });
    await go(p, base, `again-${ID}`);
    await p.waitForFunction(() => document.querySelector("#method")?.value === "geodoppler");
    await p.click("#f-more summary");
    assert.match(await p.innerText("#method-hint"), /no 90% area/);
    await p.fill("#near", "");
    assert.match(await p.innerText("#method-hint"), /needs a place/);
    await p.fill("#near", "40.4246, -83.2120");
    const [sent] = await Promise.all([p.waitForRequest((r) => r.method() === "POST" && /\/api\/jobs/.test(r.url())), p.click("#submit")]);
    assert.match(sent.postData() || "", /"engine":"geodoppler"/);
    await p.selectOption("#method", "");
    assert.match(await p.innerText("#method-hint"), /double-check/);
  },

  async "FEAT-20261225-04 a claimed place is sent, stands in for the place, and only a trusted answer speaks for or against it"(b, base) {
    const place = { lat: 40.41, lon: -83.2, radius_km: 5, label: "Marion <b>" }, r = sample("one-pass").result, say = (fit) => ({ ...r, claim: { fit, place, distance_km: 0, message: `engine says ${fit}` } });
    let result = say("consistent"), status = "found";
    const form = { start: "2026-09-08T09:23:30-04:00", tolerance_s: 60, near: null, radius_km: null, claim: "Marion, OH" };
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: () => job(status, { form }), [`GET /api/jobs/${ID}/files/json`]: () => result, [`GET /api/jobs/${ID}/files/geojson`]: sample("one-pass").geojson });
    for (const [fit, st, title] of [["consistent", "found", /place fits/], ["does_not_fit", "found", /doesn't fit/], ["cant_tell", "found", /Can't tell/], ["consistent", "inconclusive", /Can't tell/]]) {
      status = st; result = { ...say(fit), status: st, ...(st === "found" ? {} : { location: null, posterior: null }) };
      await p.goto(`${base}#new`); await go(p, base, `job-${ID}`);
      await p.waitForSelector("#claim-result");
      assert.match(await p.textContent("#claim-result h2"), title, `${fit} with ${st}`);
      assert.match(await p.textContent("#claim-result"), /Claimed: Marion <b>, taken as exact to 5/, "engine text is text");
    }
    result = { ...say("consistent") }; result.claim.bbox = [-83.3, 40.3, -83.1, 40.5]; status = "found"; await p.goto(`${base}#new`); await go(p, base, `job-${ID}`);
    await p.waitForSelector("#claim-result"); assert.doesNotMatch(await p.textContent("#claim-result"), /exact to/, "a box has no exactness");
    await go(p, base, `again-${ID}`);
    await p.waitForFunction(() => document.querySelector("#claim")?.value === "Marion, OH");
    assert.ok(await p.isVisible("#claim"), "a claim given before is in sight");
    assert.match(await p.innerText("#near-hint"), /around the claimed place/);
    await p.click("#f-engine summary"); await p.selectOption("#method", "geodoppler");
    assert.match(await p.innerText("#claim-hint"), /Only the standard engine/);
    assert.match(await p.innerText("#method-hint"), /separate way/, "the claim is a place to search near");
    const [sent] = await Promise.all([p.waitForRequest((q) => q.method() === "POST" && /rerun/.test(q.url())), p.click("#submit")]);
    assert.equal(sent.postDataJSON().claim, "Marion, OH");
    assert.deepEqual(p.problems, []);
  },

  async "a flight log says what it holds, needs a place, is sent, and comes back when searching again"(b, base) {
    const log = { id: "aaaaaaaaaaaa-000001", name: "mine.gpx" }, form = { start: null, tolerance_s: null, near: "40.4246, -83.2120", radius_km: null, engine: "geodoppler", logs: [log] };
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("needs_input", { form, files: {} }),
      "POST /api/logs": (q) => (/bad/.test(q.headers()["x-filename"]) ? { status: 422, contentType: "application/json", body: '{"error":"the flight log can\'t be used: <b>no times</b>."}' } : { ...log, id: "aaaaaaaaaaaa-000002", holds: { aircraft: "N1<i>", from: 1788873325, to: 1788875125, positions: 1800 } }) });
    await go(p, base, `again-${ID}`);
    await p.waitForFunction(() => document.querySelector("#logs li"));
    assert.match(await p.innerText("#logs"), /mine\.gpx/);
    const put = (name) => p.setInputFiles("#log", { name, mimeType: "text/plain", buffer: Buffer.from("x") });
    await put("mine.gpx");
    await p.waitForFunction(() => document.querySelectorAll("#logs li").length === 2);
    assert.match(await p.innerText("#logs"), /N1<i>, 08\/09\/26 13:15 to 13:45 UTC, 1,800 positions/);
    await put("bad.gpx");
    await p.waitForFunction(() => /no times/.test(document.querySelector("#log-hint").textContent));
    assert.match(await p.innerText("#log-hint"), /bad\.gpx: .*<b>no times/);
    await p.click("#logs li button");
    await p.fill("#near", "");
    assert.match(await p.innerText("#log-hint"), /needs a place/);
    await p.fill("#near", "40.4246, -83.2120");
    const [sent] = await Promise.all([p.waitForRequest((r) => r.method() === "POST" && /\/api\/jobs/.test(r.url())), p.click("#submit")]);
    assert.deepEqual(JSON.parse(sent.postData()).logs, [{ id: "aaaaaaaaaaaa-000002", name: "mine.gpx" }]);
  },

  async "curves can be opened when a search failed or still needs something"(b, base) {
    for (const [status, then] of [["needs_input", /isn't downloaded yet/], ["error", /Search/]]) {
      const j = job(status, { files: {}, outcome: { status, message: "The flight data isn't downloaded yet.", needs: [], summary: {} } });
      const p = await open(b, base, { [`GET /api/jobs/${ID}`]: j, [`POST /api/jobs/${ID}/trace`]: sample("one-pass-trace") });
      await go(p, base, `job-${ID}`);
      await p.click("text=See and fix the curves");
      await p.waitForFunction((t) => location.hash.startsWith("#trace-") && new RegExp(t).test(document.querySelector("#panel").innerText), then.source, { timeout: 15000 });
      assert.deepEqual(p.problems, []);
      await p.close();
    }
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

  async "A running search says how long is left, warns when it is long, and can be stopped"(b, base) {
    let asked = 0;
    const events = [{ stage: "long", fraction: 0.5, message: "This may take up to about 9 minutes (an estimate)" },
      { stage: "search", fraction: 0.55, message: "Searching: 25% done, about 40 seconds left" }];
    const p = await open(b, base, {
      [`GET /api/jobs/${ID}`]: () => (asked ? job("error", { files: {}, outcome: { status: "error", message: "You stopped this search.", needs: [], summary: {} } }) : job("found", { state: "running", outcome: null, files: {}, events })),
      [`DELETE /api/jobs/${ID}`]: async () => { await sleep(1500); asked++; return { status: 202, json: { stopping: ID } }; },
    });
    await go(p, base, `job-${ID}`);
    await p.waitForSelector("text=about 40 seconds left");
    assert.match(await p.textContent("#panel"), /may take up to about 9 minutes/);
    await p.click('button:has-text("Stop this search")');
    await p.waitForSelector('button:disabled:has-text("Stopping")');
    await p.waitForSelector("text=You stopped this search");
    assert.equal(asked, 1);
    assert.deepEqual(p.problems, []);
    await p.close();
  },

  async "BUG-06 a slow preview doesn't replace a finished result"(b, base) {
    const d = sample("one-pass"); let done = false;
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: () => (done ? job("found") : job("found", { state: "running", outcome: null, files: {} })), ...files(d) });
    await p.addInitScript(() => {
      const real = OfflineAudioContext.prototype.decodeAudioData;
      OfflineAudioContext.prototype.decodeAudioData = async function (x) { globalThis.decoding = true; await new Promise((r) => { globalThis.release = r; }); return real.call(this, x); };
    });
    await go(p, base, `job-${ID}`);
    await p.waitForFunction(() => globalThis.decoding);
    done = true;
    await p.waitForSelector(".pin-best");
    await p.evaluate(() => globalThis.release());
    await sleep(2500);
    // The zoom button is only offered while the engine's curves are loaded.
    await p.evaluate(() => document.querySelector("#scrub").dispatchEvent(new Event("input")));
    await p.click("#play"); await sleep(200);
    assert.ok(await p.isVisible("#zoom"), "the fitted curves are gone");
    assert.doesNotMatch(await p.textContent("#live"), /Lines that step down/);
  },

  async "BUG-07 playback starts normal on Locate, and Pause pauses"(b, base) {
    const p = await open(b, base);
    await go(p, base, "home");
    await p.waitForSelector("#showing"); assert.match(await p.textContent("#showing"), /Sample, not your recording/);
    await p.click('#hold:has-text("Pause")'); assert.equal(await p.getAttribute("#play", "aria-label"), "Play");
    await p.click('#hold:has-text("Play")'); assert.equal(await p.getAttribute("#mute", "aria-pressed"), "true", "the sample on the welcome page stays silent");
    await p.click('nav a:has-text("Locate")');
    await p.setInputFiles("#file", { name: "walk.mp3", mimeType: "audio/mpeg", buffer: mp3 });
    await p.waitForFunction(() => /Lines that/.test(document.querySelector("#live").textContent));
    assert.deepEqual([await p.inputValue("#speed"), await p.getAttribute("#mute", "aria-pressed")], ["1", "false"]);
  },

  async "BUG-08 Escape clears the tried spot from the picture and map"(b, base) {
    const p = await open(b, base);
    await go(p, base, "example-one-pass");
    await p.waitForSelector(".pin-best"); await sleep(1200);
    const live = await p.textContent("#live");
    const look = () => p.evaluate(() => { let x = 0; for (const c of document.querySelector("#spectrum").toDataURL()) x = (x * 31 + c.charCodeAt(0)) | 0; return x; });
    await p.click("#zoom"); await p.mouse.move(5, 5);
    const before = await look();
    await p.click("[data-tool=try]");
    await p.mouse.move(5, 5);
    assert.notEqual(await look(), before); assert.notEqual(await p.textContent("#live"), live);
    await p.keyboard.press("Escape");
    assert.equal(await look(), before, "the dashed curve is still drawn");
    assert.equal(await p.textContent("#live"), live);
  },

  async "BUG-09 each pass uses its own flight"(b, base) {
    // A second matched flight, in the air all along and first in the file, 60 km north.
    const d = sample("one-pass"), f = d.geojson.features, ev = f.find((x) => x.properties.kind === "event"), tr = f.find((x) => x.properties.kind === "track" && x.properties.id === ev.properties.flight_id);
    const far = structuredClone(tr); far.properties.id = "far/1"; far.geometry.coordinates.forEach((c) => { c[1] += 0.54; });
    f.unshift(far);
    f.find((x) => x.properties.kind === "candidate" && x.properties.rank === 1).properties.flight_ids.push("far/1");
    f.push({ ...structuredClone(ev), properties: { ...structuredClone(ev.properties), flight_id: "far/1", index: 1, t_cpa_s: 1e4 } });
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("found"), ...files(d) });
    await go(p, base, `job-${ID}`);
    await p.waitForSelector(".pin-best");
    await p.waitForFunction(() => /away/.test(document.querySelector("#live").textContent));
    const km = /Plane ([\d.]+) (k?m) away/.exec(await p.textContent("#live"));
    assert.ok(km[2] === "m" || +km[1] < 20, km[0]);
  },

  async "BUG-10 a background that can't be reached isn't offered"(b, base) {
    let release; const wait = new Promise((r) => { release = r; });
    const ok = { status: 200, contentType: "application/json", headers: { "Access-Control-Allow-Origin": "*" }, body: JSON.stringify({ tilejson: "3.0.0", tiles: ["https://tiles.openfreemap.org/{z}/{x}/{y}.pbf"] }) };
    const png = { ...ok, contentType: "image/png", body: Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==", "base64") };
    const p = await open(b, base, {}, { outside: { "s3.amazonaws.com": png } });
    await p.route("https://tiles.openfreemap.org/planet", async (r) => { await wait; await r.fulfill(ok); });
    await go(p, base, "example-one-pass");
    await p.click("[data-tool=layers]");
    const state = () => p.$$eval("input[name=base]", (e) => e.map((x) => !x.disabled));
    assert.deepEqual(await state(), [true, false, false]);
    release();
    await p.waitForFunction(() => !document.querySelectorAll("input[name=base]")[1].disabled, null, { timeout: 15000 });
    assert.deepEqual(await state(), [true, true, false], "aerial photos are blocked here");
    assert.match(await p.textContent("#card"), /Aerial photos.*can't be reached/);
  },

  async "BUG-11 tips fit what went wrong, and the chance check is worded"(b, base) {
    const d = sample("wrong-hour"), tips = async (r) => {
      const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("inconclusive", { files: { json: `/api/jobs/${ID}/files/json` } }), ...files({ ...d, result: { ...d.result, reasons: undefined, checks: undefined, ...r } }) });
      await go(p, base, `job-${ID}`); await p.waitForSelector("#considered");
      const t = await p.textContent("#panel"); await p.close(); return t;
    };
    assert.match(await tips({ events_found: 0 }), /Use a clip where a propeller plane/);
    assert.match(await tips({ tracks_considered: 0 }), /Check the date, time zone and place/);
    assert.doesNotMatch(await tips({ events_found: 0 }), /longer clip that includes the whole flyover/);
    assert.match(await tips({ reasons: [{ code: "single_pass", message: "One pass matched." }] }), /Add a rough place/);
    const chance = { rejected: { lat: 40.4, lon: -83.2, score: 50 }, decoy: { shifts_s: [900, -900], scores: [60, 20], margin: -10, compared: 2, beaten_by: 1 },
      reasons: [{ code: "chance_match", message: "It may be chance." }], checks: [{ name: "chance", passed: false, value: 0.42, threshold: 0.1, message: "" }] };
    // The engine stops at the first other time that ties, so a failed check has no meaningful percentage.
    assert.doesNotMatch(await tips(chance), /% of the time/); assert.match(await tips(chance), /this could be luck/);
    chance.decoy = { ...chance.decoy, scores: [40, 20], margin: 10, beaten_by: 0 }; chance.checks[0].value = 0.1;
    assert.match(await tips(chance), /by luck about 10% of the time/);
  },

  async "BUG-13 a very large recording isn't decoded in the page"(b, base) {
    const d = sample("wrong-hour");
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("inconclusive", { files: { json: `/api/jobs/${ID}/files/json` } }), ...files(d) });
    await p.addInitScript(() => {
      const size = Object.getOwnPropertyDescriptor(Blob.prototype, "size").get, real = OfflineAudioContext.prototype.decodeAudioData;
      Object.defineProperty(Blob.prototype, "size", { get() { return size.call(this) * 1e5; } });
      OfflineAudioContext.prototype.decodeAudioData = function (x) { globalThis.decoded = true; return real.call(this, x); };
    });
    await go(p, base, `job-${ID}`);
    await p.waitForSelector("#considered"); await sleep(800);
    assert.equal(await p.evaluate(() => globalThis.decoded), undefined);
    await p.click("#play"); await sleep(300);
    assert.equal(await p.getAttribute("#play", "aria-label"), "Pause", "it can still be played");
  },

  async "3D: the plane stands where the map says, and the readings agree with the log"(b, base) {
    const p = await open(b, base);
    await go(p, base, "example-one-pass");
    await p.waitForFunction(() => globalThis.dopplerprint.map.scene.live && globalThis.dopplerprint.map.scene.m);
    await p.waitForFunction(() => !globalThis.dopplerprint.map.map.isMoving());
    const seen = await p.evaluate(() => {
      const { map } = globalThis.dopplerprint, { scene } = map, [lng, lat, up] = scene.live.at, ground = map.map.project([lng, lat]);
      return { on: map.s.three, up, lift: ground.y - scene.project([lng, lat, up])[1], ground: scene.project([lng, lat, 0]), flat: [ground.x, ground.y] };
    });
    assert.ok(seen.on, "3D is the usual view of a located recording");
    assert.ok(Math.hypot(seen.ground[0] - seen.flat[0], seen.ground[1] - seen.flat[1]) < 1, `ground point drawn at ${seen.ground}, map says ${seen.flat}`);
    assert.ok(seen.lift > 10, "the plane is drawn above its ground point");
    // Independent reading of the log: height, distance and bearing at the start.
    const d = sample("one-pass"), run = d.geojson.run, f = d.geojson.features.find((x) => x.properties.id === "2026-09-08/a03a42-1"), T = f.properties.times, t0 = d.result.clock.start_unix;
    const i = T.findIndex((t) => t > t0), k = (t0 - T[i - 1]) / (T[i] - T[i - 1]), at = f.geometry.coordinates[i - 1].map((v, c) => v + (f.geometry.coordinates[i][c] - v) * k);
    const height = +(await p.textContent("#hud dl div:first-child dd, #hud dd")).replace(/\D/g, "");
    assert.ok(Math.abs(height - (at[2] - run.ground_h_ell_m)) < 20, `height ${height}`);
    assert.match(await p.textContent("#hud"), /Above sea level/, "the engine had no terrain, so this is not the height above ground");
    assert.match(await p.textContent(".sky-say"), at[0] > d.result.posterior.answer.lon ? /east/ : /west/);
    assert.deepEqual(p.problems, []);
  },

  async "3D: cameras, tools and going back to the map"(b, base) {
    const p = await open(b, base);
    await go(p, base, "example-one-pass");
    await p.waitForSelector("#cams:not([hidden])");
    const state = () => p.evaluate(() => { const { map } = globalThis.dopplerprint; return { cam: map.camera, three: map.s.three, pitch: map.map.getPitch() }; });
    await p.evaluate(() => { const s = document.querySelector("#scrub"); s.value = 60; s.dispatchEvent(new Event("input")); });
    await p.click("[data-cam=listen]");
    let s = await state(); assert.equal(s.cam, "listen"); assert.ok(s.pitch > 95, `looking up from the ground, pitch ${s.pitch}`);
    await p.click("[data-tool=layers]");
    assert.equal((await state()).cam, "listen", "opening a tool leaves the camera alone");
    await p.keyboard.press("Escape"); await p.keyboard.press("f");
    s = await state(); assert.equal(s.cam, "follow"); assert.ok(s.pitch < 90);
    await p.keyboard.press("Escape"); assert.equal((await state()).cam, "free");
    await p.click("#tools [data-view=map]");
    await p.waitForSelector(".pin-plane");
    assert.equal((await state()).three, false); assert.ok(await p.isHidden("#cams"));
    await p.evaluate(() => { location.hash = "example-two-passes"; }); await p.waitForFunction(() => /Two legs|two legs/.test(document.querySelector("#panel").textContent) && document.querySelector(".pin-best"));
    assert.equal((await state()).three, false, "the choice of view is kept");
    await p.evaluate(() => { location.hash = "new"; }); await p.waitForSelector("#submit");
    assert.ok(await p.isDisabled("#tools [data-view='3d']"), "nothing to see in 3D behind the form");
    assert.deepEqual(p.problems, []);
  },

  async "Units change everywhere, and are kept"(b, base) {
    const p = await open(b, base);
    await go(p, base, "example-one-pass"); await p.waitForSelector("#hud:not([hidden])");
    assert.match(await p.textContent("#hud"), /km\/h/);
    await p.click("#settings"); await p.click('[data-pref="units-us"]'); await p.click("text=Done");
    await p.waitForFunction(() => /knots/.test(document.querySelector("#hud").textContent) && /sq mi|acres/.test(document.querySelector("#panel").textContent));
    assert.doesNotMatch(await p.textContent("#panel"), /km²/);
    await p.reload(); await p.waitForSelector("#hud:not([hidden])");
    assert.match(await p.textContent("#hud"), /knots/);
    assert.deepEqual(p.problems, []);
  },

  async "The height chart can be opened, and a click on it seeks"(b, base) {
    const p = await open(b, base);
    await go(p, base, "example-one-pass"); await p.waitForSelector("#dock-tabs:not([hidden])");
    await p.click("[data-dock=flight]");
    const c = await (await p.$("#profile")).boundingBox(); await p.mouse.click(c.x + 58 + (c.width - 58) / 2, c.y + 40);
    assert.match(await p.textContent("#time"), /^(0:59|1:00) /);
    await p.click('nav a:has-text("Locate")'); await p.waitForSelector("#submit");
    assert.ok(await p.isVisible("#spectrum"), "without a flight the sound picture is back");
    assert.deepEqual(p.problems, []);
  },

  async "Dates are day first everywhere, whatever the browser's language"(b, base) {
    let sent; const p = await open(b, base, { "POST /api/jobs": (q) => { sent = JSON.parse(decodeURIComponent(q.headers()["x-locate"])); return { status: 202, json: job("found") }; }, [`GET /api/jobs/${ID}`]: job("found"), "GET /api/jobs": { jobs: [job("found")], total: 1 }, ...files(sample("one-pass")) }, { locale: "en-US" });
    await go(p, base, "new"); await p.setInputFiles("#file", { name: "walk.mp3", mimeType: "audio/mpeg", buffer: mp3 });
    const read = await p.evaluate(async () => { const { readDay } = await import("./start.js"); return ["4/11/26", "04.11.2026", "041126", "2026-11-04", "11/23/26", "31/02/26", "soon", ""].map((x) => { const r = readDay(x); return r.iso ?? r.wrong; }); });
    assert.deepEqual(read.slice(0, 4), Array(4).fill("2026-11-04")); assert.match(read[4], /no month 23.*day comes first/); assert.match(read[5], /doesn't exist/); assert.match(read[6], /dd\/mm\/yy/); assert.equal(read[7], "");
    await p.fill("#day", "4/11/26"); await p.locator("#day").blur(); assert.equal(await p.inputValue("#day"), "04/11/26"); assert.match(await p.textContent("#start-hint"), /Fill in the time/);
    await p.click("#submit"); assert.match(await p.textContent("#form-error"), /Fill in the time/); assert.equal(sent, undefined);
    await p.selectOption("#tol", "43200"); assert.ok(await p.isDisabled("#clock")); assert.match(await p.textContent("#start-hint"), /every hour of 04\/11\/26/); await p.selectOption("#tol", "60");
    await p.fill("#clock", "09:15:25"); await p.selectOption("#tz", "America/New_York"); assert.match(await p.textContent("#start-hint"), /That is 04\/11\/26 14:15:25 UTC/);
    await p.click("#submit"); await p.waitForSelector('h1:has-text("Recorded near")'); assert.equal(sent.start, "2026-11-04T09:15:25-05:00");
    assert.match(await p.textContent("#panel"), /08\/09\/26 13:/); assert.doesNotMatch(await p.textContent("#panel"), /20\d\d-\d\d-\d\d/);
    await go(p, base, "recordings"); assert.match(await p.textContent(".jobs"), /08\/09\/26, \d\d:\d\d/); assert.deepEqual(p.problems, []);
  },

  async "BUG-20261225-116 to 118 odd years are asked about, and dates in engine text turn but file names don't"(b, base) {
    const p = await open(b, base); await go(p, base, "new");
    const days = await p.evaluate(async () => { const { readDay } = await import("./start.js"); return ["04/11/0099", "04/11/0999", "29/02/0000", "04/11/99", "04/11/1999", "29/02/2024"].map((x) => { const r = readDay(x); return r.iso ?? r.wrong; }); });
    for (const d of days.slice(0, 3)) assert.match(d, /year as 26 or 2026/); assert.match(days[3], /04\/11\/2099 hasn't happened/); assert.deepEqual(days.slice(4), ["1999-11-04", "2024-02-29"]);
    const turns = { "at 2026-11-04T09:15:25Z.": "at 04/11/26 09:15:25 UTC.", "2026-11-04T09:15:25.5-05:00": "04/11/26 09:15:25 -05:00", "2026-11-04-2026-11-05": "04/11/26 to 05/11/26", "for 2026-11-04, 2026-11-05": "for 04/11/26, 05/11/26", "2026-11-04 13:20:00 UTC": "04/11/26 13:20:00 UTC", "2026-11-04 from adsb.lol": "04/11/26 from adsb.lol", "On 2026-11-04.": "On 04/11/26.",
      ...Object.fromEntries(["file 2026-11-04.wav", "Recorded 2026-11-04 09.15.wav", "2026-11-04 recording.mov", "2026-11-04 recording.txt", "2026-11-04_walk.AIFF", "2026-11-04 a.jpg", "2026-11-04 clip.3gp", "2026-11-04 b.xyz", "2026-11-04 recording.backup", "2026-11-04 a.x", "2026-11-04 a.x.", "Heard in 2026-11-04 recording.mov.", "2026-11-04 recording.123456", "2026-11-04 recording.1", "2026-11-04 3.a1", "D:\\data\\2026-11-04\\x", "2026-11-04/a03a42-1", "2026-13-45", "2026-02-30"].map((x) => [x, x])) };
    assert.deepEqual(await p.evaluate(async (t) => { const { dayFirst } = await import("./when.js"); return t.map(dayFirst); }, Object.keys(turns)), Object.values(turns)); assert.deepEqual(p.problems, []);
  },

  async "BUG-20261225-119 the sample on the welcome page is labelled when motion is reduced, and so is its picture"(b, base) {
    const p = await open(b, base, {}, { reducedMotion: "reduce" }); await go(p, base, "home");
    await p.waitForFunction(() => globalThis.dopplerprint.map.pins.has("best")); assert.ok(await p.isVisible("#showing")); assert.match(await p.textContent("#showing"), /Sample, not your recording/);
    assert.equal(await p.textContent("#hold"), "Play"); await p.click("#hold"); await p.waitForFunction(() => globalThis.dopplerprint.player.playing);
    await go(p, base, "example-one-pass"); await p.waitForSelector("#hud:not([hidden])"); await p.click('[data-tool="save"]');
    await p.evaluate(() => { const real = CanvasRenderingContext2D.prototype.fillText; globalThis.said = []; CanvasRenderingContext2D.prototype.fillText = function (...a) { globalThis.said.push(a[0]); return real.apply(this, a); }; });
    await p.click("#save-picture"); await p.waitForFunction(() => globalThis.said.some((x) => /^Sample, not a recording of yours, One straight pass/.test(x))); assert.deepEqual(p.problems, []);
  },

  async "FEAT-20261225-14 the start time is filled in from the file's metadata, says so, and can be changed"(b, base) {
    let saved = { t: Date.UTC(2026, 8, 8, 13, 25, 20) / 1000, wall: null, is_start: false };
    const heard = { duration_s: 120, verdict: "usable", passes_s: [62], why: null };
    const p = await open(b, base, { "POST /api/look": () => ({ saved, heard, error: null }) });
    const choose = async (name) => { await p.setInputFiles("#file", { name, mimeType: "audio/mpeg", buffer: mp3 }); await p.waitForSelector("#heard strong"); };
    await go(p, base, "new"); await choose("walk.mp3");
    // The time can be the start or the end, so the middle is taken, with room for both.
    assert.deepEqual([await startOf(p), await p.inputValue("#tol")], ["2026-09-08T09:24:20", "180"]);
    assert.match(await p.textContent("#from-file"), /^Filled in from the file's metadata\. You can change it\.It says 08\/09\/26, 09:25:20 your time\./);
    assert.ok(!(await p.isVisible("#saved-time")), "one source is enough");
    await p.click("#file-end"); assert.deepEqual([await startOf(p), await p.inputValue("#tol")], ["2026-09-08T09:23:20", "120"]);
    await p.fill("#clock", "08:00:00"); assert.match(await p.textContent("#from-file"), /^The file's metadata says 08\/09\/26, 09:25:20 your time\. Use that time$/);
    await p.click("#use-file-time"); assert.equal(await startOf(p), "2026-09-08T09:24:20");
    // The moment is known, so choosing the zone where it was recorded doesn't move it.
    await p.selectOption("#tz", "America/Chicago"); assert.equal(await startOf(p), "2026-09-08T08:24:20"); assert.match(await p.textContent("#from-file"), /^Filled in/); assert.match(await p.textContent("#start-hint"), /08\/09\/26 13:24:20 UTC/);
    // Another file: a time from the last one goes, and one that is a start is taken as it is.
    saved = { ...saved, is_start: true }; await choose("moth.wav");
    assert.deepEqual([await startOf(p), await p.inputValue("#tol"), await p.textContent("#from-file")], ["2026-09-08T08:25:20", "120", "Filled in from the file's metadata. You can change it."]);
    saved = { t: null, wall: "2026-09-08T07:25:20", is_start: false }; await choose("zoom.wav"); await p.selectOption("#tz", "America/Denver");
    assert.equal(await startOf(p), "2026-09-08T07:24:20"); assert.match(await p.textContent("#from-file"), /You can change it\. The metadata has no time zone, so check the one below\.It says 08\/09\/26, 07:25:20\. /);
    saved = null; await choose("plain.wav"); assert.equal(await startOf(p), ""); assert.ok(!(await p.isVisible("#from-file"))); assert.match(await p.textContent("#start-hint"), /^This file's metadata has no start time/);
    // A time someone typed is never replaced.
    await setStart(p, "2026-01-02T03:04:05"); saved = { t: 1788873920, wall: null, is_start: false }; await choose("walk.mp3");
    assert.equal(await startOf(p), "2026-01-02T03:04:05"); assert.ok(await p.isVisible("#use-file-time")); assert.deepEqual(p.problems, []);
  },

  async "FEAT-20261226-05: a phone video is sent as its sound alone, with the same sound and its own notes"(b, base) {
    const video = fs.readFileSync(path.join(WEB, "../../../dp-core/src/audio/testdata/tone250-video.mov")), sent = [];
    const p = await open(b, base, { "POST /api/look": (q) => { sent.push(q.postDataBuffer()); return { saved: { t: 1778778120, wall: null, is_start: false }, heard: { duration_s: 4, verdict: "nothing", passes_s: [], why: "Too short." }, error: null }; } });
    const choose = async (name, buffer, mimeType = "video/quicktime") => { const n = sent.length; await p.setInputFiles("#file", { name, mimeType, buffer }); await p.waitForFunction(() => document.querySelector("#heard strong")); assert.equal(sent.length, n + 1); return sent.at(-1); };
    await go(p, base, "new"); const got = await choose("IMG_0042.MOV", video);
    assert.ok(got.length < video.length * 0.6, `${got.length} of ${video.length} bytes`); assert.match(await p.textContent("#file-note"), /of sound from a video of .* The picture isn't sent or kept/); assert.equal(await p.textContent("#file-name"), "IMG_0042.MOV");
    assert.ok(got.includes("2026-05-14T10:02:00-0700") && got.includes("vide") && got.includes("skip"), "the date stays, and that it was a video");
    const same = await p.evaluate(async ([x, y]) => {
      const read = async (s) => (await new OfflineAudioContext(1, 1, 48000).decodeAudioData(Uint8Array.from(atob(s), (c) => c.charCodeAt(0)).buffer)).getChannelData(0), [a, c] = [await read(x), await read(y)];
      return [a.length, c.length, a.every((v, i) => v === c[i]), Math.max(...a.slice(0, 48000))];
    }, [video.toString("base64"), got.toString("base64")]);
    assert.ok(same[0] > 180000 && same[0] === same[1] && same[2] && same[3] > 0.05, `the same sound: ${same}`);
    // Another file chosen while the sound is being taken out wins.
    await p.setInputFiles("#file", { name: "late.mov", mimeType: "video/quicktime", buffer: video }); await p.setInputFiles("#file", { name: "walk.mp3", mimeType: "audio/mpeg", buffer: mp3 }); await sleep(500); assert.equal(await p.textContent("#file-name"), "walk.mp3");
    // Several at once are treated the same.
    const before = sent.length; await go(p, base, "several"); await p.setInputFiles("#several-files", { name: "a.mov", mimeType: "video/quicktime", buffer: video }); await p.waitForFunction(() => /Too short/.test(document.querySelector(".several-table").textContent)); assert.ok(sent.at(-1).equals(got) && sent.length === before + 1);
    assert.deepEqual(p.problems, []);
  },

  async "BUG-20261226-55, 56 and 59: a video's picture, place and thumbnail go nowhere unless the person says so"(b, base) {
    const data = path.join(WEB, "../../../dp-core/src/audio/testdata"), video = fs.readFileSync(path.join(data, "tone250-video.mov")), sent = [];
    const box = (kind, ...parts) => { const body = Buffer.concat(parts.map((x) => Buffer.from(x))), head = Buffer.alloc(8); head.writeUInt32BE(body.length + 8); if (typeof kind === "number") head.writeUInt32BE(kind, 4); else head.write(kind, 4, "latin1"); return Buffer.concat([head, body]); };
    // The index is the last box of this file, so more can be put at its end.
    const moov = video.lastIndexOf("moov") - 4, more = (...x) => { const out = Buffer.concat([video, ...x]); out.writeUInt32BE(out.length - moov, moov); return out; };
    const edit = (f) => { const v = Buffer.from(video), soun = v.indexOf("soun"); f(v, soun); return v; };
    const list = (...rows) => box("meta", box("hdlr", Buffer.alloc(24)), box("keys", [0, 0, 0, 0, 0, 0, 0, rows.length], ...rows.map(([k]) => box("mdta", k))), box("ilst", ...rows.map(([, v], i) => box(i + 1, box("data", [0, 0, 0, 1, 0, 0, 0, 0], v)))));
    const told = more(box("udta", box("\u00a9xyz", "+40.7128-074.0060/")), list(["com.apple.quicktime.location.ISO6709", "+40.7128-074.0060+010/"], ["com.apple.quicktime.model", "iPhone 99"], ["com.android.version", "16"]), box("udta", box("meta", Buffer.alloc(4), box("hdlr", Buffer.alloc(24)), box("ilst", box("covr", "THUMBNAIL")))));
    const p = await open(b, base, { "POST /api/look": (q) => { sent.push(q.postDataBuffer()); return { saved: null, heard: { duration_s: 4, verdict: "nothing", passes_s: [], why: "Too short." }, error: null }; } });
    const put = (name, buffer, mimeType = "video/quicktime") => p.setInputFiles("#file", { name, mimeType, buffer });
    const heard = (n) => { const t0 = Date.now(); return (async () => { while (sent.length < n) { assert.ok(Date.now() - t0 < 10000, "nothing was sent"); await sleep(20); } })(); };
    await go(p, base, "new"); await put("home.mov", told); await heard(1);
    const got = sent[0]; assert.doesNotMatch(got.toString("latin1"), /40\.7128|iPhone 99|ISO6709|THUMBNAIL|covr|xyz/); assert.match(got.toString("latin1"), /2026-05-14T10:02:00-0700.*com\.android\.version|com\.android\.version.*2026-05-14T10:02:00-0700/s, "what tells the start time stays");
    assert.ok(await p.evaluate(async (s) => (await new OfflineAudioContext(1, 1, 48000).decodeAudioData(Uint8Array.from(atob(s), (c) => c.charCodeAt(0)).buffer)).length > 180000, got.toString("base64")), "and it plays");
    // Each of these can't be taken apart, or says something about itself that can't be true.
    const table = (v, from, name) => v.indexOf(name, from) + 4, stuck = {
      "pieces.mp4": more(box("mvex", box("trex", Buffer.alloc(24)))), "codec.mp4": edit((v, s) => v.write("ec-3", v.indexOf("mp4a", s), "latin1")), "cut.mov": video.subarray(0, video.length - 2000),
      "past the end.mov": edit((v, s) => v.writeUInt32BE(0x7fffffff, table(v, s, "stco") + 8)), "long list.mov": edit((v, s) => { const at = table(v, s, "stsz") + 8; v.writeUInt32BE(v.readUInt32BE(at) + 1, at); const c = table(v, s, "stsc") + 4, last = c + 12 * v.readUInt32BE(c) - 4; v.writeUInt32BE(v.readUInt32BE(last) + 1, last); }),
      "in the picture.mov": edit((v, s) => v.writeUInt32BE(v.readUInt32BE(table(v, 0, "stco") + 8), table(v, s, "stco") + 8)), "screen.webm": Buffer.concat([Buffer.from([0x1a, 0x45, 0xdf, 0xa3, 0x80, 0x83, 0x81, 1, 0x83, 0x81, 2]), Buffer.from("PICTURE")]), "old.mkv": Buffer.from("PICTURE"),
    };
    for (const [name, file] of Object.entries(stuck)) {
      const n = sent.length; await put(name, file, name.endsWith("webm") ? "video/webm" : name.endsWith("mkv") ? "" : "video/mp4"); await p.waitForSelector("#with-picture:not([hidden])"); assert.match(await p.textContent("#with-picture"), /couldn't be taken out.*its picture too, and the place/s);
      assert.equal(await p.textContent("#file-name"), name); assert.match(await p.textContent("#file-note"), /Not used yet/); await p.click("#submit"); assert.match(await p.textContent("#form-error"), /Choose a recording first/, name); assert.equal(sent.length, n, name);
          }
    await p.click("#use-whole"); await heard(2); assert.ok(sent[1].equals(stuck["old.mkv"]), "only when the person says so"); assert.ok(await p.isHidden("#with-picture")); assert.match(await p.textContent("#file-note"), /with its picture/);
    await put("codec.mp4", stuck["codec.mp4"]); await p.waitForSelector("#with-picture:not([hidden])"); await put("walk.mp3", mp3, "audio/mpeg"); await heard(3); assert.ok(await p.isHidden("#with-picture"), "the question goes with its file");
    const silent = edit((v, s) => v.write("text", s, "latin1")); await put("silent.mov", silent); await p.waitForFunction(() => /no sound/.test(document.querySelector("#form-error").textContent)); assert.ok(await p.isHidden("#with-picture")); assert.equal(sent.length, 3);
    // Sound alone in a file that could hold a video goes without a question.
    const sound = fs.readFileSync(path.join(data, "tone250.webm")); await put("memo.webm", sound, "video/webm"); await heard(4); assert.equal(sent[3].length, sound.length);
    const opus = fs.readFileSync(path.join(data, "tone250-opus.mp4")); await put("memo.mp4", opus, "video/mp4"); await heard(5); assert.ok(sent[4].includes("Opus") && !sent[4].includes("skip"));
    // Several at once: left out and named. For a plane: not taken.
    await go(p, base, "several"); await p.setInputFiles("#several-files", [["codec.mp4", stuck["codec.mp4"]], ["silent.mov", silent], ["home.mov", told]].map(([name, buffer]) => ({ name, mimeType: "video/mp4", buffer }))); await heard(6);
    assert.ok(sent[5].equals(got)); assert.match(await p.textContent("#page"), /no sound: silent\.mov\..*couldn't be taken out of the video: codec\.mp4\./s); assert.equal(await p.locator(".several-table tbody tr").count(), 1);
    let body = null; await p.route("**/api/plane", (r) => { body = r.request().postDataBuffer(); return r.fulfill({ json: { status: "unknown", message: "No.", flights: [] } }); });
    await go(p, base, "plane"); await put2(1, "codec.mp4", stuck["codec.mp4"]); await p.waitForFunction(() => /couldn't be taken out of codec\.mp4/.test(document.querySelector("#plane-error").textContent));
    for (const n of [1, 2]) { await put2(n, "home.mov", told); await p.fill(`#plane-place-${n}`, n === 1 ? "40.4223, -83.2158" : "40.4323, -83.2158"); await p.fill(`#plane-when-${n}`, "0:01"); }
    await p.waitForFunction(() => document.querySelectorAll(".plane-mic audio:not([hidden])").length === 2); await p.click("#plane-go"); await p.waitForSelector("text=Can't tell where the plane was"); assert.ok(body.equals(Buffer.concat([got, got])));
    assert.deepEqual(p.problems, []);
    function put2(n, name, buffer) { return p.setInputFiles(`#plane-file-${n}`, { name, mimeType: "video/mp4", buffer }); }
  },

  async "BUG-20261226-83 to 86: sound alone goes without its notes, a hidden picture is noticed, and an empty sound track is no sound"(b, base) {
    const data = path.join(WEB, "../../../dp-core/src/audio/testdata"), read = (n) => fs.readFileSync(path.join(data, n)), video = read("tone250-video.mov"), webm = read("tone250.webm"), SECRET = /40\.7128|THUMBNAIL/;
    const box = (kind, ...parts) => { const body = Buffer.concat(parts.map((x) => Buffer.from(x))), head = Buffer.alloc(8); head.writeUInt32BE(body.length + 8); head.write(kind, 4, "latin1"); return Buffer.concat([head, body]); };
    // Puts `x` at the end of the box named by the last of `names`, and makes every box around it longer. Nothing after the index moves, since it comes last or `late` moves it.
    const into = (file, names, x) => { let at = 0; const sizes = []; for (const n of names) { at = n === "moov" ? file.lastIndexOf(n) - 4 : file.indexOf(n, at + 8) - 4; sizes.push(at); } const end = at + file.readUInt32BE(at), out = Buffer.concat([file.subarray(0, end), x, file.subarray(end)]); for (const s of sizes) out.writeUInt32BE(out.readUInt32BE(s) + x.length, s); return out; };
    const p = await open(b, base); await go(p, base, "new");
    const take = (name, buffer) => soundOf(p, name, buffer);
    const clean = (r, what) => { assert.ok(!r.no, `${what}: ${r.no}`); assert.doesNotMatch(r.bytes, SECRET, what); assert.ok(r.sound > 180000, `${what} plays: ${r.sound}`); };
    const gps = box("udta", box("meta", "+40.7128-074.0060 THUMBNAIL"));
    // 83: no picture, but notes beside the sound.
    const opus = read("tone250-opus.mp4"), last = opus.lastIndexOf("moov") > opus.lastIndexOf("mdat"), told = last ? into(opus, ["moov"], gps) : Buffer.concat([opus, box("free", "+40.7128 THUMBNAIL")]);
    clean(await take("memo.mp4", told), "sound with a place"); const sent = await take("memo.mp4", told); assert.ok(!sent.same && !sent.bytes.includes("skip"), "it was no video");
    const pieces = read("tone250-pieces.m4a"), loose = await take("pieces.mp4", Buffer.concat([pieces, gps])); assert.match(loose.no, /fragments/);
    // 83 and 84: WebM. An element the page doesn't know is blanked, and nothing else moves.
    const segment = webm.indexOf(Buffer.from([0x18, 0x53, 0x80, 0x67])), size = Buffer.from([1, 0, 0, 0, 0, 0, 0, 0]), open8 = webm[segment + 4] === 1; assert.ok(open8, "the sample gives the segment's length in 8 bytes");
    const longer = (x) => { const out = Buffer.concat([webm, x]); size.copy(out, segment + 4); out.writeUIntBE(out.length - segment - 12, segment + 6, 6); return out; };
    const tags = (n) => { const text = Buffer.from("+40.7128 THUMBNAIL".padEnd(n)); return Buffer.concat([Buffer.from([0x12, 0x54, 0xc3, 0x67, 0x40 | (text.length >> 8), text.length & 255]), text]); };
    for (const n of [18, 100, 119, 120, 121, 130, 700]) { const f = longer(tags(n)), r = await take("memo.webm", f); clean(r, `WebM with ${n} bytes of notes`); assert.equal(r.bytes.length, f.length); }
    clean(await take("memo.webm", Buffer.concat([webm, Buffer.from([0xec, 0x92]), Buffer.from("40.7128 THUMBNAIL ")])), "notes behind a WebM");
    const type = webm.indexOf(Buffer.from([0x83, 0x81, 2])); assert.ok(type > 0); const picture = Buffer.from(webm); picture[type + 2] = 1; assert.match((await take("a.webm", picture)).no, /sound alone/);
    const track = (kind) => Buffer.from([0x16, 0x54, 0xae, 0x6b, 0x86, 0xae, 0x84, 0x83, 0x82, 0, kind]); assert.match((await take("late.webm", longer(track(1)))).no, /sound alone/); clean(await take("wide.webm", longer(track(2))), "a sound track written wide");
    assert.ok((await take("cut.webm", webm.subarray(0, webm.length - 50))).no); assert.ok((await take("a.avi", Buffer.from("RIFF"))).no);
    // A live recording doesn't say how long its segment is.
    const live = Buffer.from(webm); live.fill(255, segment + 5, segment + 12); clean(await take("live.webm", live), "a live recording");
    // 85: notes inside the sound track itself, and a date that is something else.
    const at = video.indexOf("soun"), moov = video.lastIndexOf("moov"), trak = video.lastIndexOf("trak", at), stbl = video.indexOf("stbl", at), minf = video.lastIndexOf("minf", stbl), mdia = video.lastIndexOf("mdia", at), stsd = video.indexOf("stsd", stbl), codec = video.indexOf("mp4a", stsd);
    for (const [name, chain] of Object.entries({ trak: [moov, trak], mdia: [moov, trak, mdia], minf: [moov, trak, mdia, minf], stbl: [moov, trak, mdia, minf, stbl], codec: [moov, trak, mdia, minf, stbl, stsd, codec] })) {
      const start = chain.at(-1) - 4, end = start + video.readUInt32BE(start), out = Buffer.concat([video.subarray(0, end), gps, video.subarray(end)]); for (const s of chain) out.writeUInt32BE(out.readUInt32BE(s - 4) + gps.length, s - 4);
      const r = await take("home.mov", out); clean(r, `notes in ${name}`); assert.ok(r.bytes.includes("2026-05-14T10:02:00-0700"));
    }
    const dated = Buffer.from(video), day = dated.indexOf("2026-05-14T10:02:00-0700"); dated.write("+40.7128-074.0060/ NYC st", day, 24, "latin1"); clean(await take("home.mov", dated), "a place for a date");
    // 86: nothing in the sound track.
    const stsz = video.indexOf("stsz", stbl) + 4, none = Buffer.from(video); none.fill(0, stsz + 12, stsz + 12 + 4 * none.readUInt32BE(stsz + 8)); assert.equal((await take("mute.mov", none)).silent, true);
    assert.deepEqual(p.problems, []);
  },

  async "BUG-20261227-05: sound alone that can't be rewritten is never sent unasked"(b, base) {
    const data = path.join(WEB, "../../../dp-core/src/audio/testdata"), pieces = fs.readFileSync(path.join(data, "tone250-pieces.m4a")), p = await open(b, base); await go(p, base, "new");
    const names = ["moov", "trak", "mdia", "minf", "stbl"], put = (names, x) => { let at = 0; const sizes = names.map((n) => (at = pieces.indexOf(n, at) - 4)), end = at + pieces.readUInt32BE(at), out = Buffer.concat([pieces.subarray(0, end), x, pieces.subarray(end)]); for (const s of sizes) out.writeUInt32BE(out.readUInt32BE(s) + x.length, s); return out; };
    for (const [what, file] of [["as it is", pieces], ["notes in stbl", put(names, mp4Box("udta", "+40.7128 THUMBNAIL"))], ["notes in minf", put(names.slice(0, 4), mp4Box("dinf", "+40.7128"))]]) assert.match((await soundOf(p, "memo.mp4", file)).no, /fragments/, what);
    await p.close();
  },

  async "BUG-20261227-06: what stands behind the lists of a sound track stays behind"(b, base) {
    const data = path.join(WEB, "../../../dp-core/src/audio/testdata"), p = await open(b, base); await go(p, base, "new"); const NOTE = Buffer.from("+40.7128 THUMBNAIL");
    for (const [name, last] of [["tone250-video.mov", ["elst"]], ["tone250-video.mov", ["stts"]], ["tone250-video.mov", ["stsc"]], ["tone250-video.mov", ["stsz"]], ["tone250-video.mov", ["mp4a", "wave", "esds"]], ["tone250-video.mov", ["smhd"]], ["tone250-opus.mp4", ["dOps"]], ["tone250-alac.m4a", ["alac", "alac"]]]) {
      const file = fs.readFileSync(path.join(data, name)), from = file.lastIndexOf("trak", file.indexOf("soun", file.lastIndexOf("moov"))), chain = [file.lastIndexOf("moov"), from];
      const inner = last[0] === "elst" ? ["edts", "elst"] : last[0] === "smhd" ? ["mdia", "minf", "smhd"] : ["mdia", "minf", "stbl", ...(/^st/.test(last[0]) ? last : ["stsd", ...(last.length > 1 ? last : ["Opus", ...last])])]; let at = from;
      for (const n of inner) { at = file.indexOf(n, at + 4); assert.ok(at > 0, `${name} has ${n}`); chain.push(at); }
      const start = at - 4, end = start + file.readUInt32BE(start), out = Buffer.concat([file.subarray(0, end), NOTE, file.subarray(end)]); for (const s of chain) out.writeUInt32BE(out.readUInt32BE(s - 4) + NOTE.length, s - 4);
      // The index comes last in these files, so nothing it points to has moved.
      assert.ok(file.lastIndexOf("moov") > file.lastIndexOf("mdat"), name);
      const r = await soundOf(p, "home.mov", out); assert.ok(!r.no, `${last}: ${r.no}`); assert.doesNotMatch(r.bytes, /40\.7128|THUMBNAIL/, `behind ${last}`); if (!last.includes("alac")) assert.ok(r.sound > 180000, `${last} plays`); // Chromium has no decoder for Apple Lossless
    }
    const video = fs.readFileSync(path.join(data, "tone250-video.mov")); video.write("2026-13-40T25:61:61-0700", video.indexOf("2026-05-14T10:02:00-0700"), "latin1"); assert.doesNotMatch((await soundOf(p, "home.mov", video)).bytes, /2026-13-40/, "no such day");
    video.write("2026-02-31T10:02:00-0700", video.indexOf("2026-13-40"), "latin1"); assert.doesNotMatch((await soundOf(p, "home.mov", video)).bytes, /2026-02-31/, "nor this one");
    await p.close();
  },

  async "BUG-20261227-07: a track that says twice what it holds is refused"(b, base) {
    const p = await open(b, base); await go(p, base, "new"); const tracks = (...types) => [0x16, 0x54, 0xae, 0x6b, 0x82 + 3 * types.length, 0xae, 0x80 + 3 * types.length, ...types.flatMap((t) => [0x83, 0x81, t])];
    assert.ok(!(await soundOf(p, "a.webm", webmWith(tracks(2)))).no); for (const types of [[1, 2], [2, 1], [2, 2]]) assert.match((await soundOf(p, "a.webm", webmWith(tracks(...types)))).no, /twice/, String(types));
    await p.close();
  },

  async "BUG-20261227-17: sound for a track that isn't there is no sound"(b, base) {
    const p = await open(b, base); await go(p, base, "new"); const plain = webmWith(), at = plain.indexOf(Buffer.from([0xd7, 0x81, 1])); assert.ok(at > 0);
    assert.ok(!(await soundOf(p, "a.webm", plain)).no); const other = Buffer.from(plain); other[at + 2] = 2; const r = await soundOf(p, "a.webm", other); assert.ok(r.no && r.silent, JSON.stringify({ ...r, bytes: "" }));
    await p.close();
  },

  async "BUG-20261227-08: a WebM goes without the app that made it and without anything in its filler"(b, base) {
    const p = await open(b, base); await go(p, base, "new"); const NOTE = "+40.7128 THUMBNAIL", filled = [0xec, 0x80 | NOTE.length, ...Buffer.from(NOTE)], cluster = (open, ...x) => { const body = Buffer.concat([[0xe7, 0x81, 0], ...x].map((y) => Buffer.from(y))); return Buffer.concat([Buffer.from([0x1f, 0x43, 0xb6, 0x75, open ? 0xff : 0x80 | body.length]), body]); };
    const plain = webmWith(), headed = Buffer.concat([plain.subarray(0, 5 + (plain[4] === 1 ? 7 : 0)), Buffer.from(filled), plain.subarray(5 + (plain[4] === 1 ? 7 : 0))]); if (plain[4] === 1) headed[11] += filled.length; else headed[4] += filled.length;
    const named = Buffer.from(plain), app = named.indexOf("Lavf"); assert.ok(app > 0); named.write("40.7", app, "latin1");
    const group = [0xa0, 0x80 | filled.length, ...filled];
    for (const [what, file] of [["as it is", plain], ["the app's name", named], ["the file's head", headed], ["a cluster", webmWith(cluster(false, filled))], ["an open cluster", webmWith(cluster(true, filled))], ["behind an open cluster", webmWith(cluster(true), filled, [0x12, 0x54, 0xc3, 0x67, 0x80 | NOTE.length], NOTE)], ["a group", webmWith(cluster(false, group))]]) {
      const r = await soundOf(p, "memo.webm", file); assert.ok(!r.no, `${what}: ${r.no}`); assert.doesNotMatch(r.bytes, /40\.7|THUMBNAIL|Lavf/, what); assert.ok(r.sound > 180000, `${what} plays`); assert.equal(r.bytes.length, file.length);
    }
    await p.close();
  },

  async "BUG-20261227-09: a file with a sound track but no sound in it has no sound"(b, base) {
    const p = await open(b, base); await go(p, base, "new"); const pieces = fs.readFileSync(path.join(WEB, "../../../dp-core/src/audio/testdata/tone250-pieces.m4a"));
    const el = (id, ...x) => { const body = x.flat(); return [...id, 0x80 | body.length, ...body]; }, CLUSTER = [0x1f, 0x43, 0xb6, 0x75], webm = (...x) => Buffer.from([...el([0x1a, 0x45, 0xdf, 0xa3]), ...el([0x18, 0x53, 0x80, 0x67], el([0x16, 0x54, 0xae, 0x6b], el([0xae], [0x83, 0x81, 2])), ...x)]);
    const only = pieces.subarray(0, pieces.indexOf("moov") - 4 + pieces.readUInt32BE(pieces.indexOf("moov") - 4));
    for (const [name, file] of [["start.mp4", only], ["empty.mp4", Buffer.concat([only, mp4Box("mdat")])], ["none.webm", webm()], ["cluster.webm", webm(el(CLUSTER, [0xe7, 0x81, 0]))], ["block.webm", webm(el(CLUSTER, el([0xa3], [0x81, 0, 0, 0x80])))]]) assert.equal((await soundOf(p, name, file)).silent, true, name);
    assert.ok(!(await soundOf(p, "one.webm", webm(el(CLUSTER, el([0xa3], [0x81, 0, 0, 0x80, 1]))))).no);
    await p.setInputFiles("#file", { name: "none.webm", mimeType: "video/webm", buffer: webm() }); await p.waitForFunction(() => /no sound/.test(document.querySelector("#form-error").textContent)); assert.ok(await p.isHidden("#with-picture"));
    await p.close();
  },

  async "FEAT-20261225-15 a file just chosen is checked for a usable plane, and can be sent whatever the check says"(b, base) {
    let answer, wait = 0;
    const p = await open(b, base, { "POST /api/look": async () => { const a = answer; await sleep(wait); return a; } });
    const say = async (heard, error = null) => { answer = { saved: null, heard: heard && { duration_s: 120, passes_s: [], why: null, ...heard }, error }; await p.setInputFiles("#file", { name: "walk.mp3", mimeType: "audio/mpeg", buffer: mp3 }); await p.waitForSelector("#heard strong"); return p.textContent("#heard"); };
    await go(p, base, "new"); assert.ok(!(await p.isVisible("#heard")));
    assert.match(await say({ verdict: "usable", passes_s: [62.1] }), /^This recording looks usable\. .* goes by at 1:02\. With only one, .* not a promise/);
    assert.match(await say({ verdict: "usable", passes_s: [62.1, 118] }), /goes by at 1:02 and 1:58\. This is a quick check/);
    assert.match(await say({ verdict: "usable", passes_s: [62.1, 118], noisy: true }), /1:58\. It is hard to make out over the noise\. Wind, .* can change the answer\. This is/);
    assert.match(await say({ verdict: "doubtful" }), /^This recording probably won't work\. /);
    assert.match(await say({ verdict: "nothing", why: "The recording is silent." }), /^This recording probably won't work\. The recording is silent\. You can still try\.$/);
    assert.ok(await p.isEnabled("#submit"));
    assert.match(await say(null, "No sound in it."), /^This recording couldn't be checked\. No sound in it\.$/);
    // The answer for a file that was replaced meanwhile is dropped.
    wait = 1200; answer = { saved: null, heard: { duration_s: 1, verdict: "nothing", passes_s: [], why: "Old." }, error: null }; await p.setInputFiles("#file", { name: "old.mp3", mimeType: "audio/mpeg", buffer: mp3 }); await sleep(300); wait = 0;
    await say({ verdict: "usable", passes_s: [5] }); await sleep(1300); assert.match(await p.textContent("#heard"), /looks usable/); assert.deepEqual(p.problems, []);
  },

  async "BUG-20261226-01 a time from the metadata keeps its moment in the hour that comes twice"(b, base) {
    let sent, t = Date.UTC(2026, 10, 1, 7, 30) / 1000;
    const p = await open(b, base, { "POST /api/look": () => ({ saved: { t, wall: null, is_start: true }, heard: null, error: null }), "POST /api/jobs": (q) => { sent = JSON.parse(decodeURIComponent(q.headers()["x-locate"])).start; return { status: 500, json: { error: "stop" } }; } });
    await go(p, base, "new"); await p.selectOption("#tz", "America/Chicago");
    await p.setInputFiles("#file", { name: "a.mp3", mimeType: "audio/mpeg", buffer: mp3 }); await p.waitForSelector("#from-file:not([hidden])");
    const send = async () => { sent = null; await p.click("#submit"); await p.waitForFunction(() => document.querySelector("#form-error").textContent === "stop"); return sent; };
    assert.equal(await send(), "2026-11-01T01:30:00-06:00");
    await p.selectOption("#tz", "Europe/London"); assert.equal(await send(), "2026-11-01T07:30:00+00:00");
    await p.selectOption("#tz", "America/Chicago"); assert.equal(await startOf(p), "2026-11-01T01:30:00");
    t = Date.UTC(2026, 9, 25, 0, 30) / 1000; await p.selectOption("#tz", "Europe/London"); await p.setInputFiles("#file", { name: "b.mp3", mimeType: "audio/mpeg", buffer: mp3 });
    await p.waitForFunction(() => document.querySelector("#start").value.startsWith("2026-10-25")); assert.equal(await send(), "2026-10-25T01:30:00+01:00"); assert.deepEqual(p.problems, []);
  },

  async "BUG-20261226-02 without a length the page doesn't say that both cases are covered"(b, base) {
    const p = await open(b, base, { "POST /api/look": { saved: { t: 1788873920, wall: null, is_start: false }, heard: null, error: "Can't listen." } });
    await go(p, base, "new");
    // The browser can't read this one either.
    await p.setInputFiles("#file", { name: "a.mp3", mimeType: "audio/mpeg", buffer: Buffer.from("nothing to hear") }); await p.waitForSelector("#from-file:not([hidden])");
    assert.match(await p.textContent("#from-file"), /the length of this file isn't known/); assert.doesNotMatch(await p.textContent("#from-file"), /covers both/); assert.ok(!(await p.$("#file-end")));
    // The browser's own length stands in for the engine's.
    await p.setInputFiles("#file", { name: "b.mp3", mimeType: "audio/mpeg", buffer: mp3 }); await p.waitForFunction(() => /covers both/.test(document.querySelector("#from-file").textContent));
    assert.deepEqual([await startOf(p), await p.inputValue("#tol")], ["2026-09-08T09:24:20", "180"]); assert.deepEqual(p.problems, []);
  },

  async "BUG-20261226-03 the check of a file that was replaced is called off"(b, base) {
    const pages = [], off = [];
    const p = await open(b, base, { "POST /api/look": async (q) => { pages.push(q.headers()["x-page"]); await sleep(pages.length === 1 ? 1500 : 0); return { saved: null, heard: null, error: "x" }; } });
    p.on("requestfailed", (q) => { if (q.url().endsWith("/api/look")) off.push(q.failure().errorText); });
    await go(p, base, "new"); for (const name of ["a.mp3", "b.mp3"]) { await p.setInputFiles("#file", { name, mimeType: "audio/mpeg", buffer: mp3 }); await sleep(300); }
    assert.deepEqual(off, ["net::ERR_ABORTED"]); assert.ok(pages[0] && pages[0] === pages[1]); assert.deepEqual(p.problems, []);
  },

  async "BUG-20261226-07 a file chosen while others are checked gets its turn, and a full disk is told"(b, base) {
    let n = 0;
    const p = await open(b, base, { "POST /api/look": () => (++n < 3 ? { status: 503, json: { error: "Other recordings are being checked." } } : n === 3 ? { saved: { t: 1788873800, wall: null, is_start: true }, heard: { duration_s: 40, verdict: "usable", passes_s: [20], why: null }, error: null }
      : { status: 507, json: { error: "The disk is full." } }) });
    await go(p, base, "new"); await p.setInputFiles("#file", { name: "a.mp3", mimeType: "audio/mpeg", buffer: mp3 });
    await p.waitForFunction(() => /Waiting for other/.test(document.querySelector("#heard").textContent));
    await p.waitForFunction(() => /looks usable/.test(document.querySelector("#heard").textContent)); assert.equal(n, 3); assert.ok(await p.isVisible("#from-file"));
    await p.setInputFiles("#file", { name: "b.mp3", mimeType: "audio/mpeg", buffer: mp3 });
    await p.waitForFunction(() => /couldn't be checked. The disk is full/.test(document.querySelector("#heard").textContent));
  },

  async "without an engine nothing is said about a file"(b, base) {
    const p = await open(b, base); await go(p, base, "new");
    await p.setInputFiles("#file", { name: "walk.mp3", mimeType: "audio/mpeg", buffer: mp3 }); await p.waitForFunction(() => document.querySelector("#heard").hidden);
    assert.ok(!(await p.isVisible("#from-file"))); assert.deepEqual(p.problems, []);
  },

  async "Locate offers the time the file was saved"(b, base) {
    const p = await open(b, base);
    await go(p, base, "new");
    await p.evaluate((x) => { const d = new DataTransfer(); d.items.add(new File([Uint8Array.from(atob(x), (c) => c.charCodeAt(0))], "walk.mp3", { type: "audio/mpeg", lastModified: Date.UTC(2026, 8, 8, 13, 25, 20) })); const f = document.querySelector("#file"); f.files = d.files; f.dispatchEvent(new Event("change", { bubbles: true })); }, mp3.toString("base64"));
    await p.click("#use-saved");
    assert.match(await startOf(p), /^2026-09-08T09:23:(19|20)$/);
  },

  async "My recordings: located ones are on the map, and the list can be searched"(b, base) {
    const at = (id, name, status, best, label) => job(status, { id: `0123456789ab-cdef0${id}`, file_name: name, outcome: { status, message: "", needs: [], summary: { best, confidence: best ? "high" : null, aircraft: label ? [{ label }] : [] } } });
    const jobs = [at(1, "creek.wav", "found", { lat: 40.41, lon: -83.2 }, "N1134F"), at(2, "roof.wav", "found", { lat: 37.69, lon: -121.8 }, "N20AB"),
      // An engine may leave its turned-down candidate in the summary; that is not a place.
      at(3, "wind.wav", "inconclusive", { lat: 39, lon: -90 }), at(4, "park.wav", "error", null)];
    const p = await open(b, base, { "GET /api/jobs": { jobs }, [`GET /api/jobs/${jobs[1].id}`]: { ...jobs[1], files: {} } });
    await go(p, base, "recordings"); await p.waitForSelector(".pin-job");
    const n = async () => [(await p.$$(".jobs li")).length, (await p.$$(".pin-job")).length];
    assert.deepEqual(await n(), [4, 2]);
    await p.fill("#find", "n20ab"); assert.deepEqual(await n(), [1, 1]);
    await p.fill("#find", "zebra"); assert.match(await p.textContent("#panel"), /Nothing matches/);
    await p.fill("#find", ""); await p.click("[data-show=other]"); assert.deepEqual(await n(), [2, 0]);
    await p.click("[data-show=all]"); await p.evaluate(() => [...document.querySelectorAll(".pin-job")].find((x) => /roof/.test(x.textContent)).click());
    await p.waitForFunction((id) => location.hash === `#job-${id}`, jobs[1].id);
    await p.waitForSelector(".pin-best"); assert.equal(await p.$(".pin-job"), null);
    assert.deepEqual(p.problems, []);
  },

  async "3D: broken ground heights are mended and steep ground is left alone"(b, base) {
    const p = await open(b, base);
    await go(p, base, "new");
    const r = await p.evaluate(async () => {
      const { mend } = await import("./relief.js"), N = 64;
      const tile = (f) => { const d = new Uint8ClampedArray(N * N * 4); for (let i = 0; i < N * N; i++) { const v = f(i % N, Math.floor(i / N)) + 32768; d.set([v >> 8, v & 255, (v * 256) & 255, 255], i * 4); } return d; };
      const range = (d) => { let a = 1e9, b = -1e9; for (let i = 0; i < N * N; i++) { const v = d[i * 4] * 256 + d[i * 4 + 1] + d[i * 4 + 2] / 256 - 32768; a = Math.min(a, v); b = Math.max(b, v); } return [a, b]; };
      const holes = { "20,20": -32768, "21,20": 32767, "19,20": 40, "18,20": 200, "50,1": 60 }, flat = tile((x, y) => holes[`${x},${y}`] ?? 280), cliff = tile((x) => (x < 30 ? 300 : 1200));
      // BUG-20261225-12 and 18: real ground that is rare in its tile, or steep, must stay. `px` is metres per point.
      const box = (x, y, x0, y0, w, h) => x >= x0 && x < x0 + w && y >= y0 && y < y0 + h, wildAt = (x, y, v) => (x === 60 && y === 60 ? 32767 : v);
      const kept = {
        island: [tile((x, y) => wildAt(x, y, box(x, y, 10, 10, 10, 5) ? 800 : 0)), 29],
        canyon: [tile((x, y) => wildAt(x, y, box(x, y, 10, 10, 10, 5) ? 700 : 2000)), 29],
        lake: [tile((x, y) => wildAt(x, y, y < 5 ? 0 : 1000)), 29],
        shore: [tile((x, y) => (x === 30 && y === 2 ? 32767 : y < 5 ? 0 : 1000)), 29],
        river: [tile((x, y) => (x === 60 && y === 10 ? 32767 : y === 20 ? 0 : 1000)), 29],
        peak: [tile((x, y) => Math.max(0, 1080 - 154 * Math.hypot(x - 30, y - 30))), 115],
        butte: [tile((x, y) => (box(x, y, 30, 30, 3, 3) ? 1800 : 1500)), 115],
      };
      return { flat: [mend(flat, N, 29) > 0, ...range(flat)], cliff: [mend(cliff, N, 29), ...range(cliff)], ...Object.fromEntries(Object.entries(kept).map(([k, [d, px]]) => { mend(d, N, px); return [k, range(d)]; })) };
    });
    assert.deepEqual(r, { flat: [true, 280, 280], cliff: [0, 300, 1200], island: [0, 800], canyon: [700, 2000], lake: [0, 1000], shore: [0, 1000], river: [0, 1000], peak: [0, 1080], butte: [1500, 1800] });
  },

  async "Save: a picture and a film come out with something in them"(b, base) {
    const p = await open(b, base);
    await go(p, base, "example-one-pass"); await p.waitForSelector("#hud:not([hidden])"); await sleep(1200);
    await p.click("[data-tool=save]");
    const [shot] = await Promise.all([p.waitForEvent("download"), p.click("#save-picture")]);
    const png = fs.readFileSync(await shot.path());
    const colours = await p.evaluate(async (x) => {
      const img = await createImageBitmap(await (await fetch(`data:image/png;base64,${x}`)).blob()), cv = new OffscreenCanvas(img.width, img.height), g = cv.getContext("2d");
      g.drawImage(img, 0, 0); const d = g.getImageData(0, 0, img.width, img.height - 80).data, seen = new Set();
      for (let i = 0; i < d.length; i += 404) seen.add((d[i] << 16) | (d[i + 1] << 8) | d[i + 2]);
      return seen.size;
    }, png.toString("base64"));
    assert.ok(colours > 50, `the picture has ${colours} colours, so the map isn't in it`);
    await p.click("#film"); await p.waitForSelector("#film-on"); await sleep(1500);
    const [clip] = await Promise.all([p.waitForEvent("download"), p.click("#film")]);
    assert.ok(fs.statSync(await clip.path()).size > 2e4, "the film is empty");
    assert.deepEqual(p.problems, []);
  },

  async "BUG-20261226-R11 channels that cancel each other out leave the louder one"(b, base) {
    const p = await open(b, base); await go(p, base, "new");
    const most = await p.evaluate(async () => {
      const { mono } = await import("./trim.js"), l = Float32Array.from({ length: 800 }, (_, i) => 0.4 * Math.sin(i / 5));
      const loud = (...all) => { const buf = new AudioBuffer({ numberOfChannels: all.length, length: 800, sampleRate: 8000 }); all.forEach((c, i) => buf.copyToChannel(c, i)); return mono(buf, 100, 700).reduce((m, v) => Math.max(m, Math.abs(v)), 0); };
      return [loud(l), loud(l, l), loud(l, l.map((v) => -v)), loud(l, l.map(() => 0))].map((v) => +v.toFixed(2));
    });
    assert.deepEqual(most, [0.4, 0.4, 0.4, 0.2]); assert.deepEqual(p.problems, []);
  },

  async "Locate can use only part of a recording, with the start time moved along"(b, base) {
    let sent;
    const p = await open(b, base, { "POST /api/jobs": (q) => { sent = { form: JSON.parse(decodeURIComponent(q.headers()["x-locate"])), name: decodeURIComponent(q.headers()["x-filename"]), wav: q.postDataBuffer() }; return { status: 202, json: job("inconclusive", { files: {} }) }; }, [`GET /api/jobs/${ID}`]: job("inconclusive", { files: {} }) });
    await go(p, base, "new");
    await p.setInputFiles("#file", { name: "walk.mp3", mimeType: "audio/mpeg", buffer: mp3 });
    await p.check("#part-on"); await p.click("#submit");
    assert.match(await p.textContent("#form-error"), /start time of the whole recording/);
    await setStart(p, "2026-09-08T09:23:20"); await p.selectOption("#tz", "America/New_York");
    // Drag the left edge from 0:06 to 0:30 of the 2:00.
    const c = await (await p.$("#spectrum")).boundingBox(), X = (t) => c.x + 58 + t / 120 * (c.width - 58);
    await p.mouse.move(X(6), c.y + 60); await p.mouse.down(); await p.mouse.move(X(20), c.y + 60); await p.mouse.move(X(30), c.y + 60); await p.mouse.up();
    assert.match(await p.textContent("#part-note"), /^0:(29|30) to 1:5[34]\./);
    // The end edge again, without dragging.
    await p.evaluate(() => globalThis.dopplerprint.player.seek(90)); await p.click('#part-set button:has-text("End")');
    assert.match(await p.textContent("#part-note"), /to 1:30\./);
    await p.click("#submit"); await p.waitForFunction(() => location.hash.startsWith("#job"));
    assert.match(sent.form.start, /^2026-09-08T09:23:(49|50|51)-04:00$/); assert.equal(sent.name, "walk (part).wav");
    const seconds = sent.wav.readUInt32LE(40) / 96000; assert.ok(Math.abs(seconds - 60) < 1.5, `${seconds} s`); assert.equal(sent.wav.toString("latin1", 0, 4), "RIFF");
    let loud = 0; for (let i = 44; i < sent.wav.length - 1; i += 1000) loud = Math.max(loud, Math.abs(sent.wav.readInt16LE(i & ~1))); assert.ok(loud > 100, "the part is silent");
    assert.deepEqual(p.problems, []);
  },

  async "Record here fills in the file and its start, and a kept spot is shown but not sent"(b, base) {
    let sent;
    const d = sample("one-pass"), ctx = { permissions: ["microphone", "geolocation"], geolocation: { latitude: 40.42, longitude: -83.2, accuracy: 8 } };
    const p = await open(b, base, { "POST /api/jobs": (q) => { sent = { form: JSON.parse(decodeURIComponent(q.headers()["x-locate"])), name: decodeURIComponent(q.headers()["x-filename"]), wav: q.postDataBuffer() }; return { status: 202, json: job("found") }; }, [`GET /api/jobs/${ID}`]: job("found"), ...files(d) }, ctx);
    await go(p, base, "new"); const before = Date.now();
    await p.click("#rec"); await p.waitForFunction(() => document.querySelector("#rec-note").textContent === "0:03");
    // Looking at another page doesn't lose the recording.
    await p.click('nav a:has-text("My recordings")'); await sleep(500); await p.click('nav a:has-text("Locate")');
    await p.click("#rec"); await p.waitForFunction(() => /^Recorded \d{4}-\d\d-\d\d /.test(document.querySelector("#file-name").textContent));
    const seen = await p.evaluate(() => ({ start: document.querySelector("#start").value, tol: document.querySelector("#tol").value }));
    assert.equal(seen.tol, "10");
    await p.check("#spot-on"); await p.waitForFunction(() => /Known to about/.test(document.querySelector("#spot-note").textContent));
    await p.fill("#near", "40.41, -83.2"); await p.click("#submit"); await p.waitForSelector(".truth");
    assert.ok(Math.abs(new Date(sent.form.start) - before) < 2500, `${sent.form.start} against ${new Date(before).toISOString()}`);
    assert.match(sent.name, /^Recorded .*\.wav$/); assert.ok(!JSON.stringify(sent.form).includes("40.42"), "the kept spot was sent");
    const seconds = sent.wav.readUInt32LE(40) / 96000; assert.ok(seconds > 2.5 && seconds < 20, `${seconds} s`);
    let loud = 0; for (let i = 44; i < sent.wav.length - 1; i += 100) loud = Math.max(loud, Math.abs(sent.wav.readInt16LE(i & ~1))); assert.ok(loud > 100, "the recording is silent");
    assert.match(await p.textContent(".truth"), /You were .* from here/); assert.equal(await p.$$eval(".pin-truth", (x) => x.length), 1);
    assert.deepEqual(p.problems, []);
    const q = await open(b, base); await q.addInitScript(() => Object.defineProperty(globalThis, "isSecureContext", { value: false }));
    await go(q, base, "new"); assert.ok(await q.isDisabled("#rec")); assert.match(await q.textContent("#rec-note"), /another app/);
  },

  async "BUG-20261225-43 a map that never rested still finds the ground later"(b, base) {
    const d = sample("one-pass"), p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("found"), ...files(d) }, { outside: { "s3.amazonaws.com": () => ground(300) } });
    await go(p, base, `job-${ID}`); await p.waitForFunction(() => globalThis.dopplerprint.map.landed, null, { timeout: 60000 });
    // As it stands once the retries have run out.
    await p.evaluate(() => { const { map } = globalThis.dopplerprint; clearTimeout(map.landing); map.landed = false; map.map.panBy([4, 0], { duration: 200 }); });
    await p.waitForFunction(() => globalThis.dopplerprint.map.landed, null, { timeout: 60000 }); assert.deepEqual(p.problems, []);
  },

  async "BUG-20261225-45 to 47 other searches, late answers and engine only"(b, base) {
    const src = "0123456789ab-000001", at = (lat) => ({ status: "found", summary: { best: { lat, lon: -83.2 } } }), mine = { ...job("inconclusive"), source: src, attempt: 3 };
    const rest = [{ ...job("found"), id: src, source: src, attempt: 1, outcome: at(40.4) }, { ...job("found"), id: "0123456789ab-000002", source: src, attempt: 2, outcome: at(40.5) }], filler = Array.from({ length: 200 }, (_, i) => ({ ...job("found"), id: `ffffffffffff-${String(999 - i).padStart(6, "0")}`, source: "x", outcome: at(41) }));
    let hold = null;
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: mine, ...files(sample("wrong-hour")), "GET /api/jobs": async (q) => { await hold; return new URL(q.url()).searchParams.has("before") ? { jobs: rest.toReversed(), total: 202 } : { jobs: filler, total: 202 }; } });
    await go(p, base, `job-${ID}`); await p.waitForSelector("#others", { timeout: 5000 }).catch(async () => { throw new Error(`${p.problems} ${await p.textContent("#panel")}`); }); assert.match(await p.textContent("#others"), /different places/); assert.equal(await p.$$eval("#others li", (x) => x.length), 2);
    assert.ok(await p.isHidden("#only"), "nothing was matched, so there is no engine note to follow");
    let release; hold = new Promise((r) => { release = r; });
    await p.goto(`${base}#new`); await p.goto(`${base}#job-${ID}`); await p.waitForSelector('h1:has-text("Can\'t tell")'); await p.goto(`${base}#new`); await p.waitForSelector("#submit"); release(); await sleep(400);
    assert.ok(await p.isVisible("#submit")); await p.evaluate(async () => { (await import("./prefs.js")).prefs.set("units", "us"); }); await sleep(200); assert.ok(await p.isVisible("#submit")); assert.deepEqual(p.problems, []);
  },

  async "A search that broke off gives advice about that, not about the time zone"(b, base) {
    for (const [message, tip] of [["locking D:\\x\\lock: Access is denied. (os error 5)", /file on this computer/], ["GET https://x: Connection refused (os error 10061)", /internet connection/], ["processing the flights", /something is wrong in the program/], ["You stopped this search.", /then search again/]]) {
      const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("error", { files: {}, outcome: { status: "error", message, needs: [], summary: {} } }) });
      await go(p, base, `job-${ID}`); await p.waitForSelector('h1:has-text("The search didn\'t finish")'); const said = await p.textContent("#panel");
      assert.match(said, tip); assert.doesNotMatch(said, /time zone|give or take|broadcasting/); assert.deepEqual(p.problems, []); await p.close();
    }
  },

  async "FEAT-20261225-02 a plane about to pass is announced, and looking stops when told"(b, base) {
    let last, asked = 0, reply = { area: { label: "Marion, OH" }, planes: [{ icao24: "a", name: "N1<b>", type_code: "C172", engine: "piston", in_s: 78, distance_m: 800, altitude_m: 600 }, { icao24: "b", name: null, type_code: null, engine: "helicopter", in_s: 250, distance_m: 2000, altitude_m: 300 }] };
    const p = await open(b, base, { "POST /api/overhead": (q) => { asked++; last = q.postDataJSON(); return reply; } });
    await go(p, base, "new"); await p.click("#coming"); assert.match(await p.textContent("#coming-note"), /where you are first/); assert.equal(asked, 0, "asked without a place");
    await p.fill("#near", "40.58, -83.13"); await p.click("#coming"); await p.waitForFunction(() => document.querySelectorAll("#coming-list li").length === 2);
    const [a, c] = await p.$$eval("#coming-list li", (x) => x.map((y) => y.textContent));
    assert.match(a, /N1<b>, propeller plane \(C172\), should pass about 800 m away in 1:1\d/); assert.match(c, /without a name, helicopter, may pass/);
    await p.waitForFunction(() => /^Record now/.test(document.querySelector("#coming-list li").textContent), null, { timeout: 8000 });
    reply = { status: 422, contentType: "application/json", body: '{"error":"asking adsb.lol which planes are flying now: no answer"}' };
    await p.click("#coming"); assert.equal(await p.$$eval("#coming-list li", (x) => x.length), 0); assert.equal(asked, 1);
    await p.click("#coming"); await p.waitForFunction(() => /no answer/.test(document.querySelector("#coming-note").textContent)); assert.match(await p.textContent("#coming-note"), /Trying again/); assert.equal(await p.textContent("#coming"), "Stop looking");
    await p.fill("#near", "Marion"); reply = { status: 422, contentType: "application/json", body: '{"error":"asking adsb.fi which planes are flying now: no answer"}' }; await p.click("#coming-fi"); await p.waitForSelector("#coming-lol"); assert.deepEqual(last, { near: "Marion", ground_m: null, source: "adsb.fi" });
    reply = { area: { label: "Marion, OH" }, planes: [] }; await p.click("#coming-lol"); await p.waitForFunction(() => /Flights: adsb.lol/.test(document.querySelector("#coming-note").textContent)); await p.click("#coming"); reply = { status: 422, contentType: "application/json", body: '{"error":"asking adsb.lol which planes are flying now: no answer"}' }; await p.click("#coming"); await p.waitForSelector("#coming-fi"); reply = { area: { label: "Marion, OH" }, planes: [] }; await p.click("#coming-fi"); await p.waitForFunction(() => /Flights: adsb.fi/.test(document.querySelector("#coming-note").textContent)); assert.equal(await p.getAttribute("#coming-note a", "href"), "https://adsb.fi");
    assert.deepEqual(p.problems, []);
  },

  async "BUG-20261225-78 a passing plane stays listed, and a changed place is asked about"(b, base) {
    const sent = [], plane = { icao24: "a", name: "N1", type_code: "C172", engine: "piston", in_s: 2, distance_m: 800, altitude_m: 600 };
    const p = await open(b, base, { "POST /api/overhead": (q) => { const { near } = q.postDataJSON(); sent.push(near); return { area: { label: near, lat: 40, lon: -83 }, planes: near === "Marion" && sent.length === 1 ? [plane] : [] }; } });
    await go(p, base, "new"); await p.fill("#near", "Marion"); await p.click("#coming"); await p.waitForFunction(() => /^Keep recording for another 0:5\d\. N1/.test(document.querySelector("#coming-list li")?.textContent), null, { timeout: 8000 });
    await p.fill("#near", "Akron"); await p.waitForFunction(() => /near Akron/.test(document.querySelector("#coming-note").textContent), null, { timeout: 20000 });
    assert.deepEqual(sent, ["Marion", "Akron"]); await p.waitForFunction(() => !document.querySelector("#coming-list li")); assert.deepEqual(p.problems, []);
  },

  async "BUG-20261225-87 a plane still being recorded isn't contradicted, and an ended look isn't offered for an old recording"(b, base) {
    let asked = 0; const plane = { icao24: "a", name: "N1", type_code: "C172", engine: "piston", in_s: 1, distance_m: 800, altitude_m: 600 };
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("found"), "POST /api/overhead": () => ({ area: { label: "Marion", lat: 40, lon: -83 }, planes: asked++ ? [] : [plane] }) });
    const later = (s) => p.evaluate((ms) => { const now = Date.now.bind(Date); Date.now = () => now() + ms; }, s * 1000), note = (re) => p.waitForFunction((t) => new RegExp(t).test(document.querySelector("#coming-note").textContent), re, { timeout: 8000 });
    await go(p, base, "new"); await p.fill("#near", "Marion"); await p.click("#coming"); await p.waitForSelector("#coming-list li");
    await later(20); await note("^No other plane in the next 5 minutes near Marion"); assert.match(await p.textContent("#coming-list li"), /^Keep recording/);
    await later(60); await note("^None in the next 5 minutes near Marion"); assert.equal(await p.$("#coming-list li"), null);
    await go(p, base, `again-${ID}`); assert.ok(await p.isVisible("#coming"), "it is still looking");
    await p.click("#coming"); assert.ok(await p.isHidden("#coming")); await go(p, base, "new");
    // It ends by itself after half an hour, while an old recording is being changed.
    await p.fill("#near", "Marion"); await p.click("#coming"); await go(p, base, `again-${ID}`); assert.ok(await p.isVisible("#coming"));
    await later(1801); await p.waitForFunction(() => document.querySelector("#coming-row").hidden, null, { timeout: 8000 });
    await go(p, base, "new"); assert.match(await p.textContent("#coming-note"), /half an hour/, "why it ended can still be read"); assert.deepEqual(p.problems, []);
  },

  async "The map shows the circle that will be searched, for every way of writing a place"(b, base) {
    const p = await open(b, base); await go(p, base, "new");
    const got = await p.evaluate(async () => { const { searched } = await import("./form.js"); return [{ near: "40, -83" }, { near: "40,-83,3" }, { near: "40,-83,3", radius_km: 5 }, { near: "-83.1,40,-82.9,40.2" }, { claim: "40,-83,3" }, { claim: "40,-83,20" }, { near: "Marion, OH", claim: "40,-83" }, { near: "40," }, {},
      { claim: "40,-83,60" }, { claim: "-85,39,-81,42" }, { near: "40,-83,60" }, { near: "40,-83,-5" }, { claim: "40,-83,-5", radius_km: 5 }, { claim: "40,-83,700" }, { near: "140,-83" }, { near: "-82,40,-83,41" }, { near: "48.85,2.35" }, { near: "40,-83,60", radius_km: 25 },
      { near: "40.4 -83.2" }, { near: "40.4° N, 83.2° W" }, { claim: "40°24'N 83°12'0\"W" }, { near: "N 40 24.0 W 83 12.0" }, { claim: "83.2w 40.4n" }, { near: "0x28,-83" }, { near: "40,-83,0x5" }, { near: "40.4N -83.2E" }, { near: "Newark" }, { near: "40.4 N" }].map((f) => { const s = searched(f); return s && [...s.center.map((x) => +x.toFixed(2)), Math.round(s.km)]; }); });
    assert.deepEqual(got, [[-83, 40, 10], [-83, 40, 3], [-83, 40, 5], [-83, 40.1, 14], [-83, 40, 10], [-83, 40, 20], null, null, null,
      [-83, 40, 50], [-83, 40.5, 50], null, null, null, null, null, null, null, [-83, 40, 25],
      ...Array(5).fill([-83.2, 40.4, 10]), null, null, null, null, null], "no circle where the engine turns the place down");
    await p.click("#f-claim summary");
    for (const [claim, hint] of [["40,-83,30", /the 30 km around/], ["Marion, OH", /the 10 km around/], ["48.85,2.35", /outside the covered area/]]) { await p.fill("#claim", claim); assert.match(await p.textContent("#near-hint"), hint); }
    assert.deepEqual(p.problems, []);
  },

  async "Planes low over high ground are asked for with the height of the ground"(b, base) {
    const sent = [], p = await open(b, base, { "POST /api/overhead": (q) => { sent.push(q.postDataJSON()); return { area: { label: "Denver", lat: 39.74, lon: -104.99 }, planes: [] }; } });
    // A tile that is 1600 m high everywhere: 32768 + 1600 = 134 * 256 + 64.
    const png = await p.evaluate(async () => { const c = new OffscreenCanvas(256, 256), g = c.getContext("2d"); g.fillStyle = "rgb(134,64,0)"; g.fillRect(0, 0, 256, 256); return [...new Uint8Array(await (await c.convertToBlob()).arrayBuffer())]; });
    const tiles = []; let down = true; await p.route("https://s3.amazonaws.com/**", (r) => { tiles.push(r.request().url()); if (down && r.request().url().endsWith("/10/213/388.png")) { down = false; return r.abort(); } return r.fulfill({ contentType: "image/png", headers: { "Access-Control-Allow-Origin": "*" }, body: Buffer.from(png) }); });
    await go(p, base, "new"); await p.fill("#near", "Denver"); await p.click("#coming"); await p.waitForFunction(() => /Still looking/.test(document.querySelector("#coming-note").textContent));
    for (let i = 0; i < 90 && sent.length < 3; i++) await sleep(250); // the first tile was lost, so the height is asked for again
   
    assert.deepEqual(sent, [null, null, 1600].map((ground_m) => ({ near: "Denver", ground_m, source: "adsb.lol" }))); assert.ok(tiles.some((t) => t.endsWith("/10/213/388.png")), tiles.join()); assert.deepEqual(p.problems, []);
  },

  async "Looking for planes goes on while another page is open"(b, base) {
    let asked = 0; const p = await open(b, base, { "POST /api/overhead": () => { asked++; return { area: { label: "Marion, OH", lat: 40.58, lon: -83.13 }, planes: [] }; } });
    await go(p, base, "new"); await p.fill("#near", "40.58, -83.13"); await p.click("#coming"); await p.waitForFunction(() => /Still looking/.test(document.querySelector("#coming-note").textContent));
    await p.click('nav a:has-text("My recordings")'); await p.waitForFunction(() => !document.querySelector("#coming")); const before = asked;
    await p.evaluate(() => { const now = Date.now.bind(Date); Date.now = () => now() + 20000; }); for (let i = 0; i < 40 && asked === before; i++) await sleep(100);
    assert.ok(asked > before, "it stopped asking"); await p.click('nav a:has-text("Locate")'); assert.equal(await p.textContent("#coming"), "Stop looking"); assert.deepEqual(p.problems, []);
  },

  async "Older recordings can be loaded and searched"(b, base) {
    const one = (i) => ({ ...job("found"), id: `aaaaaaaaaaaa-${String(999 - i).padStart(6, "0")}`, file_name: `walk ${i}.wav`, outcome: { status: "found", summary: { best: { lat: 40 + i / 1000, lon: -83 } } } }), all = Array.from({ length: 250 }, (_, i) => one(i)), asked = [];
    const p = await open(b, base, { "GET /api/jobs": (q) => { const last = new URL(q.url()).searchParams.get("before"); asked.push(last); const from = last ? all.findIndex((j) => j.id === last) + 1 : 0; return { jobs: all.slice(from, from + 200), total: 250 }; } });
    await go(p, base, "recordings"); await p.fill("#find", "249"); assert.match(await p.textContent("#panel"), /Nothing matches/); assert.match(await p.textContent("#panel"), /newest 200 of 250/);
    await p.click("#older"); await p.waitForFunction(() => !document.querySelector("#older"));
    assert.equal(await p.inputValue("#find"), "249"); assert.deepEqual(await p.$$eval(".jobs strong", (x) => x.map((y) => y.textContent)), ["walk 249.wav"]);
    assert.deepEqual(asked, [null, all[199].id]); assert.deepEqual(p.problems, []);
  },

  async "BUG-20261225-59 a recorder that can't start lets go of the microphone"(b, base) {
    for (const broken of ["MediaRecorder", "AudioContext"]) {
      const p = await open(b, base, {}, { permissions: ["microphone"] });
      await p.addInitScript((name) => {
        const get = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices); navigator.mediaDevices.getUserMedia = async (c) => (globalThis.mic = await get(c));
        const old = globalThis[name]; globalThis[name] = class { static isTypeSupported(t) { return old.isTypeSupported?.(t); } constructor() { throw new DOMException("no", "NotSupportedError"); } };
      }, broken);
      await go(p, base, "new"); await p.click("#rec"); await p.waitForFunction(() => /couldn't record/.test(document.querySelector("#rec-note").textContent));
      assert.deepEqual(await p.evaluate(() => globalThis.mic.getTracks().map((t) => t.readyState)), ["ended"], broken);
      assert.ok(await p.isEnabled("#rec")); assert.deepEqual(p.problems, []); await p.close();
    }
  },

  // The first request only asks whether the service can be reached.
  async "BUG-20261225-60 ground tiles that failed are asked for again, so land at 0 m is found"(b, base) {
    let failed = 0;
    const seen = new Set(), d = sample("one-pass");
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("found"), ...files(d) }, { outside: { "s3.amazonaws.com": (u) => { const again = seen.has(u.pathname); seen.add(u.pathname); if (again || seen.size === 1) return ground(0); failed++; return { status: 503, headers: { "Access-Control-Allow-Origin": "*" }, body: "" }; } } });
    await go(p, base, `job-${ID}`); await p.waitForFunction(() => globalThis.dopplerprint.map.landed, null, { timeout: 60000 });
    assert.ok(failed > 0); assert.deepEqual(p.problems, []);
  },

  async "BUG-20261225-86 ground tiles are still asked for after a long failure"(b, base) {
    let back = false, first = true;
    const down = { status: 503, headers: { "Access-Control-Allow-Origin": "*" }, body: "" }, d = sample("one-pass");
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("found"), ...files(d) }, { outside: { "s3.amazonaws.com": () => { if (first || back) { first = false; return ground(0); } return down; } } });
    await go(p, base, `job-${ID}`); await p.waitForFunction(() => globalThis.dopplerprint.map.torn.size > 0, null, { timeout: 30000 });
    // As after many tries, with a short longest wait so that the check is quick.
    await p.evaluate(() => { const { map } = globalThis.dopplerprint; map.asks = 30; map.slowest = 800; }); await sleep(6000);
    assert.equal(await p.evaluate(() => globalThis.dopplerprint.map.landed), false); back = true;
    await p.waitForFunction(() => globalThis.dopplerprint.map.landed, null, { timeout: 30000 }); assert.deepEqual(p.problems, []);
  },

  async "BUG-20261225-61 loading older recordings keeps the filter, the words and the place in the list"(b, base) {
    const all = Array.from({ length: 250 }, (_, i) => ({ ...job(i % 2 ? "found" : "inconclusive"), id: `aaaaaaaaaaaa-${String(999 - i).padStart(6, "0")}`, file_name: `walk ${i}.wav`, outcome: i % 2 ? { status: "found", summary: { best: { lat: 40, lon: -83 } } } : { status: "inconclusive" } }));
    const p = await open(b, base, { "GET /api/jobs": (q) => { const last = new URL(q.url()).searchParams.get("before"), from = last ? all.findIndex((j) => j.id === last) + 1 : 0; return { jobs: all.slice(from, from + 100), total: 250 }; } });
    await go(p, base, "recordings"); await p.click("[data-show=other]"); await p.fill("#find", "Walk "); await p.locator("#older").scrollIntoViewIfNeeded();
    const top = await p.evaluate(() => document.querySelector("#panel").scrollTop); assert.ok(top > 0);
    await p.click("#older"); await p.waitForFunction(() => document.querySelectorAll(".jobs li").length === 100);
    assert.deepEqual(await p.evaluate(() => [document.querySelector("[data-show=other]").getAttribute("aria-pressed"), document.querySelector("#find").value, Math.abs(document.querySelector("#panel").scrollTop), document.activeElement.id]), ["true", "Walk ", top, "older"]);
    assert.deepEqual(p.problems, []);
  },

  async "Every page has its tab and a way back, and samples say what they are"(b, base) {
    const p = await open(b, base, { "GET /api/jobs": { jobs: [job("inconclusive")], total: 1 }, [`GET /api/jobs/${ID}`]: job("inconclusive", { files: {} }) });
    const at = () => p.evaluate(() => ({ tab: document.querySelector("nav [aria-current]")?.textContent, back: document.querySelector("#strip:not([hidden]) .back")?.textContent, sample: document.querySelector("#strip").textContent.includes("Sample, not your recording") }));
    await go(p, base, "home"); assert.deepEqual(await at(), { tab: "Home", back: undefined, sample: false });
    assert.deepEqual(await p.$$eval(".way strong", (x) => x.map((e) => e.textContent)), ["Locate a recording", "See samples", "How to use it"]); assert.match(await p.textContent("#latest"), /walk\.wav/);
    await p.click('.way:has-text("See samples")'); await p.waitForSelector(".samples"); assert.deepEqual(await at(), { tab: "Samples", back: "Back to home", sample: false });
    assert.deepEqual(await p.$$eval(".samples img", async (x) => { await Promise.all(x.map((i) => i.decode())); return x.map((i) => i.naturalWidth); }), [640, 640, 640]);
    await p.click('.samples a:has-text("One straight pass")'); await p.waitForSelector('h1:has-text("Recorded near")'); assert.deepEqual(await at(), { tab: "Samples", back: "Back to samples", sample: true });
    await p.click("text=See how they were found"); await p.waitForSelector(".how-steps"); assert.deepEqual(await at(), { tab: "Samples", back: "Back to the result", sample: true });
    await p.click(".back"); await p.waitForSelector('h1:has-text("Recorded near")'); await p.click(".back"); await p.waitForSelector(".samples"); await p.click(".back"); await p.waitForSelector(".ways");
    await p.click('nav a:has-text("My recordings")'); await p.waitForSelector(".jobs"); await p.click(".jobs a"); await p.waitForSelector('h1:has-text("Can\'t tell")'); assert.deepEqual(await at(), { tab: "My recordings", back: "Back to my recordings", sample: false });
    await p.click('nav a:has-text("Guide")'); await p.waitForSelector("#page .sheet"); assert.deepEqual(await at(), { tab: "Guide", back: "Back to home", sample: false }); assert.match(await p.textContent("#page"), /Make a recording.*Fill in the form.*Read the answer/s);
    await p.keyboard.press("Escape"); await p.waitForSelector(".ways"); assert.deepEqual(p.problems, []);
  },

  async "On a phone the tabs stay in reach and the welcome page leads with its choices"(b, base) {
    const p = await open(b, base, {}, { viewport: { width: 360, height: 700 } });
    await go(p, base, "home"); const y = (s) => p.$eval(s, (e) => { const r = e.getBoundingClientRect(); return [r.top, r.bottom]; });
    assert.ok((await y(".way:last-child"))[1] < (await y("nav"))[0], "all three choices are in sight");
    for (const v of ["samples", "guide", "new", "recordings", "example-one-pass"]) {
      await go(p, base, v); await sleep(300); await p.evaluate(() => scrollTo(0, 400)); await sleep(100);
      assert.equal(Math.round((await y("nav"))[1]), 700, v); assert.ok((await y(".back"))[0] >= 0, `${v}: the way back stays`); assert.equal(await p.evaluate(() => document.documentElement.scrollWidth), 360, `${v} fits`);
    }
    await go(p, base, "recordings"); await p.click('#panel a:has-text("See samples")'); await p.waitForSelector(".samples"); assert.deepEqual(p.problems, []);
  },

  async "The guided look goes from a found example to one that can't be told"(b, base) {
    const p = await open(b, base);
    await go(p, base, "samples"); await p.click('a:has-text("Take the guided tour")');
    await p.waitForSelector("#tour"); await p.waitForSelector('h1:has-text("Recorded near")'); assert.match(await p.textContent("#tour"), /Step 1 of 3/);
    await p.click('#tour a:has-text("Next")'); await p.waitForSelector('#tour:has-text("Step 2 of 3")'); assert.match(await p.textContent("#panel"), /Recorded near/);
    await p.click('#tour a:has-text("Next")'); await p.waitForSelector('#tour:has-text("Step 3 of 3")'); assert.match(await p.textContent("#panel"), /Can't tell/); assert.doesNotMatch(await p.textContent("#panel"), /Recorded near/);
    await p.click('#tour a:has-text("Locate your own")'); await p.waitForSelector("#submit"); assert.deepEqual(p.problems, []);
  },

  async "Engine only follows the note, and can be turned off"(b, base) {
    const p = await open(b, base);
    await go(p, base, "example-one-pass"); await p.waitForSelector("#only:not([hidden])");
    await p.click("#only"); await p.click("#play"); await p.waitForFunction(() => globalThis.dopplerprint.player.t > 0.5); await sleep(300);
    const notes = () => p.evaluate(() => { const { player } = globalThis.dopplerprint; return { t: player.t, f: player.bands.slice(0, 2).map((x) => x[0].frequency.value), dry: player.dry.gain.value, tone: player.tone(player.t) }; });
    const n = await notes();
    assert.ok(n.t > 0.2 && n.dry === 0); assert.ok(Math.abs(n.f[0] - n.tone) < 1 && Math.abs(n.f[1] - 2 * n.tone) < 2, JSON.stringify(n)); assert.ok(n.tone > 75 && n.tone < 105, `lowest note ${n.tone}`);
    await p.click("#only"); assert.equal((await notes()).dry, 1);
    await p.click('nav a:has-text("Locate")'); await p.waitForSelector("#only", { state: "hidden", timeout: 5000 });
    assert.deepEqual(p.problems, []);
  },

  async "A result lists the other searches of the same recording, and says when they disagree"(b, base) {
    const at = (lat, lon) => ({ status: "found", message: "", needs: [], summary: { best: { lat, lon }, confidence: "high" } });
    const d = sample("one-pass"), a = d.result.posterior?.answer || d.result.location;
    const me = job("found", { source: "s", attempt: 2, outcome: at(a.lat, a.lon) }), first = { ...me, id: "aaaaaaaaaaaa-000001", attempt: 1, outcome: at(a.lat + 0.1, a.lon) };
    const list = [me, first, { ...first, id: "aaaaaaaaaaaa-000002", source: "other" }, { ...first, id: "aaaaaaaaaaaa-000003", attempt: 3, outcome: job("inconclusive").outcome }];
    const p = await open(b, base, { "GET /api/jobs": { jobs: list }, [`GET /api/jobs/${ID}`]: me, ...files(d) });
    await go(p, base, `job-${ID}`); await p.waitForSelector("#others");
    const rows = await p.$$eval("#others li", (x) => x.map((e) => e.innerText.replace(/\s+/g, " ")));
    assert.equal(rows.length, 2); assert.match(rows[0], /^Search 3 .*Can't tell/); assert.match(rows[1], /^Search 1 .*11(\.\d)? km from this answer/);
    assert.match(await p.textContent("#others .note"), /different places/);
    assert.deepEqual(p.problems, []);
  },

  async "FEAT-20261225-01 another program's answer is compared, and only an answer is shown as one"(b, base) {
    const d = sample("one-pass"), a = d.result.posterior?.answer || d.result.location;
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("found"), ...files(d) });
    await go(p, base, `job-${ID}`); await p.waitForSelector("#compare"); await p.click("#compare summary");
    const say = () => p.evaluate(() => document.querySelector("#compared").innerText.replace(/\s+/g, " ")), pin = () => p.locator(".pin-other").count();
    const load = async (name, o) => { await p.evaluate(() => document.querySelector("#compared").replaceChildren()); await p.setInputFiles("#other-file", { name, mimeType: "application/json", buffer: Buffer.from(typeof o === "string" ? o : JSON.stringify(o)) }); await p.waitForFunction(() => document.querySelector("#compared").childElementCount); };
    await load("geodoppler.json", { lat: a.lat, lon: a.lon, confidence: "high", score: 3 });
    assert.match(await say(), /^They agree\. .*90% region/); assert.match(await say(), /isn't proof/); assert.doesNotMatch(await say(), /high/); assert.equal(await pin(), 1);
    assert.equal(await p.inputValue("#other-name"), "geodoppler");
    await load("far.json", { location: { latitude: a.lat + 0.2, longitude: a.lon }, radius_km: 1 });
    assert.match(await say(), /^They disagree\. The two spots are 22 km apart/); assert.equal(await pin(), 1);
    for (const [o, want] of [[{ status: "inconclusive", location: null, rejected: { lat: a.lat, lon: a.lon } }, /^Can't tell\. .*inconclusive/], ["not json", /coordinates as latitude/], [{ lat: null, lon: null }, /No latitude/]]) {
      await load("x.json", o); assert.match(await say(), want); assert.equal(await pin(), 0);
    }
    await p.fill("#other-at", `${a.lat}, ${a.lon}`); await p.click("#compare button");
    assert.match(await say(), /^They agree/);
    assert.deepEqual(p.problems, []);
  },

  async "FEAT-20261225-01 the other engine is one click away, and agreement between engines is stated"(b, base) {
    const d = sample("one-pass"), a = d.result.posterior?.answer || d.result.location;
    const at = (lat, lon) => ({ status: "found", message: "", needs: [], summary: { best: { lat, lon }, confidence: "high" } });
    const me = job("found", { source: "s", attempt: 1, outcome: at(a.lat, a.lon) }), two = { ...me, id: "aaaaaaaaaaaa-000001", attempt: 2, form: { ...me.form, engine: "geodoppler" }, outcome: at(a.lat + 0.002, a.lon) };
    const p = await open(b, base, { "GET /api/jobs": { jobs: [me, two] }, [`GET /api/jobs/${ID}`]: me, ...files(d) });
    await go(p, base, `job-${ID}`); await p.waitForSelector("#second");
    assert.match(await p.textContent("#second"), /geodoppler engine found a spot 2\d0 m from this one/);
    assert.match(await p.textContent("#others li"), /geodoppler engine/);
    await p.click("#swap"); await p.waitForFunction(() => document.querySelector("#method")?.value === "geodoppler");
    assert.ok(await p.isVisible("#method"));
    assert.deepEqual(p.problems, []);
  },

  async "Two spots that fit about equally are both named at the top"(b, base) {
    const d = sample("one-pass"), modes = structuredClone(d.result.posterior.modes), id = `GET /api/jobs/${ID}`;
    assert.ok(modes.length > 1);
    const show = async (share) => {
      modes[0].probability = 1 - share; modes[1].probability = share;
      const p = await open(b, base, { [id]: job("found"), ...files({ ...d, result: { ...d.result, posterior: { ...d.result.posterior, modes } } }) });
      await go(p, base, `job-${ID}`); await p.waitForSelector(".coords");
      const t = await p.evaluate(() => document.querySelector("#even")?.textContent || null); assert.deepEqual(p.problems, []); await p.close(); return t;
    };
    assert.match(await show(0.49), /51% here, 49% there/); assert.equal(await show(0.1), null);
  },

  async "BUG-20261225-11 heights belong to the place on show"(b, base) {
    const d = sample("one-pass"), far = moved(d, 3), id2 = "0123456789ab-cdef02", as = (x, id) => Object.fromEntries(Object.entries(files(x)).map(([k, v]) => [k.replace(ID, id), v]));
    let gate = null, asked = 0; const tiles = []; // the first tile asked for only tests whether the service can be reached
    const j2 = JSON.parse(JSON.stringify(job("found")).replaceAll(ID, id2));
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("found"), [`GET /api/jobs/${id2}`]: j2, ...files(d), ...as(far, id2), [`GET /api/jobs/${id2}/audio`]: { status: 200, body: mp3 } },
      { outside: { "s3.amazonaws.com": async (u) => { const [z, x] = u.pathname.split("/").slice(-3).map((n) => parseInt(n)), lng = (x + 0.5) / 2 ** z * 360 - 180; tiles.push([z, +lng.toFixed(2)]); if (z < 9) return asked++ ? null : ground(300); if (lng > -81.7) await gate; return ground(lng > -81.7 ? 500 : 300); } } });
    // Coarse tiles would hold both places, so there are none here.
    const read = (settled) => { const { map } = globalThis.dopplerprint; if (settled && !(map.landed && document.querySelector("#hud dt").textContent === "Above ground")) return null; return { up: map.scene.live?.at[2], land: map.landed, base: map.scene.base, label: document.querySelector("#hud dt").textContent, height: +document.querySelector("#hud dd").textContent.replace(/\D/g, "") }; }, now = () => p.evaluate(read, false);
    // Read in the same step as the wait, since the heights are looked up again when a map service answers late. Drawing without a graphics card takes long.
    const landed = async () => { try { return await (await p.waitForFunction(read, true, { timeout: 60000 })).jsonValue(); }
      catch { throw new Error(`never landed: ${p.problems} ${JSON.stringify(tiles)} ${JSON.stringify(await p.evaluate(() => { const { map } = globalThis.dopplerprint, at = map.scene.origin; return { landed: map.landed, at, q: at && map.map.queryTerrainElevation(at), moving: map.map.isMoving(), in: at && map.map.getBounds().contains(at), loaded: map.map.isSourceLoaded("relief"), terrain: map.map.getTerrain(), label: document.querySelector("#hud dt").textContent }; }))}`); } };
    await go(p, base, `job-${ID}`); const one = await landed(); assert.ok(Math.abs(one.up - 300 - one.height) < 6, JSON.stringify(one));
    let release; gate = new Promise((r) => { release = r; });
    await p.evaluate((h) => { location.hash = h; }, `job-${id2}`); await p.waitForFunction(() => globalThis.dopplerprint.map.scene.origin?.[0] > -81);
    await p.waitForFunction(() => document.querySelector("#hud dt").textContent === "Above sea level", null, { timeout: 30000 }); await sleep(1800);
    const between = await now(); assert.equal(between.label, "Above sea level", JSON.stringify(between));
    release(); const two = await landed(); assert.ok(Math.abs(two.up - 500 - two.height) < 6, JSON.stringify(two));
    assert.deepEqual(p.problems, []);
  },

  async "BUG-20261225-13 and 14: a hand on the map keeps its place, and circling starts at the spot"(b, base) {
    const p = await open(b, base);
    await go(p, base, "example-one-pass"); await p.waitForSelector("#cams:not([hidden])"); await p.waitForFunction(() => !globalThis.dopplerprint.map.map.isMoving());
    const where = () => p.evaluate(() => { const { map } = globalThis.dopplerprint, c = map.map.getCenter(); return { cam: map.camera, zoom: map.map.getZoom(), at: [c.lng, c.lat], pitch: map.map.getPitch(), max: map.map.getMaxPitch() }; });
    for (const cam of ["follow", "listen"]) {
      await p.click(`#cams [data-cam=${cam}]`); await sleep(400); const was = await where();
      await p.mouse.move(700, 350); await p.mouse.down(); await p.mouse.move(712, 354, { steps: 4 }); await p.mouse.up(); await sleep(1500);
      const s = await where(); assert.equal(s.cam, "free"); assert.equal(s.max, 85);
      if (cam === "follow") assert.ok(Math.abs(s.zoom - was.zoom) < 0.3, `zoom went from ${was.zoom} to ${s.zoom}`);
      await p.click('#tools [data-tool="recentre"]'); await sleep(1300);
    }
    const spot = await p.evaluate(() => globalThis.dopplerprint.map.map.getCenter().toArray());
    await p.evaluate(() => globalThis.dopplerprint.map.map.jumpTo({ center: [-83, 40.7], zoom: 9 }));
    await p.click("#cams [data-cam=circle]"); await sleep(3000);
    const a = await where(), turn = await p.evaluate(async () => { const { map } = globalThis.dopplerprint.map, x = map.getBearing(); await new Promise((r) => setTimeout(r, 1500)); return Math.abs(map.getBearing() - x); });
    assert.ok(Math.hypot(a.at[0] - spot[0], a.at[1] - spot[1]) < 0.03 && a.zoom > 11, JSON.stringify([a, spot])); assert.ok(turn > 1, `turned ${turn}`);
    assert.deepEqual(p.problems, []);
  },

  async "BUG-20261225-15 without WebGL 2, or when a shader fails, the flat map is used"(b, base) {
    for (const how of ["shader", "webgl2"]) {
      const p = await open(b, base);
      await p.addInitScript((kind) => {
        if (kind === "webgl2") delete globalThis.WebGL2RenderingContext;
        else { const real = WebGL2RenderingContext.prototype.getProgramParameter, src = WebGL2RenderingContext.prototype.shaderSource, mine = new WeakSet(), at = WebGL2RenderingContext.prototype.attachShader, bad = new WeakSet();
          WebGL2RenderingContext.prototype.shaderSource = function (x, t) { if (/uniform float dash/.test(t)) mine.add(x); return src.call(this, x, t); };
          WebGL2RenderingContext.prototype.attachShader = function (q, x) { if (mine.has(x)) bad.add(q); return at.call(this, q, x); };
          WebGL2RenderingContext.prototype.getProgramParameter = function (q, k) { return bad.has(q) && k === this.LINK_STATUS ? false : real.call(this, q, k); }; }
      }, how);
      await go(p, base, "example-one-pass"); await p.waitForSelector(".pin-plane");
      assert.deepEqual(await p.evaluate(() => { const { map } = globalThis.dopplerprint; return [map.scene.ok, map.s.three, map.map.getLayoutProperty("track", "visibility"), document.querySelector('#tools [data-view="3d"]').disabled]; }), [false, false, "visible", true], how);
      assert.deepEqual(p.problems, []); await p.close();
    }
  },

  async "BUG-20261225-16 changing units keeps the place, the open tool and the film"(b, base) {
    const p = await open(b, base);
    await go(p, base, "example-one-pass"); await p.waitForSelector("#cams:not([hidden])"); await p.waitForFunction(() => !globalThis.dopplerprint.map.map.isMoving());
    await p.evaluate(() => { globalThis.dopplerprint.player.seek(40); document.querySelector("#panel details").open = true; }); await p.click("#cams [data-cam=follow]"); await p.click('#tools [data-tool="try"]');
    await p.click("#settings"); await p.click('[data-pref="units-us"]'); await p.click('dialog button:has-text("Done")');
    const s = await p.evaluate(() => ({ t: globalThis.dopplerprint.player.t, cam: globalThis.dopplerprint.map.camera, tool: document.querySelector("#card h2").textContent, open: document.querySelector("#panel details").open, text: document.querySelector("#panel").textContent, scale: document.querySelector(".maplibregl-ctrl-scale").textContent }));
    assert.equal(Math.round(s.t), 40); assert.equal(s.cam, "follow"); assert.equal(s.tool, "Try a spot"); assert.ok(s.open); assert.match(s.text, /sq mi/); assert.doesNotMatch(s.text, /km²/); assert.match(s.scale, /mi|ft/);
    await p.click('nav a:has-text("Locate")'); await p.waitForSelector("#radius"); assert.match(await p.textContent("#radius"), /6\.2 mi, the usual choice/);
    assert.deepEqual(p.problems, []);
  },

  async "BUG-20261225-17 and 21: a film works with any type, holds on pause, and is saved when leaving"(b, base) {
    const p = await open(b, base);
    await p.addInitScript(() => { MediaRecorder.isTypeSupported = () => false; });
    await go(p, base, "example-one-pass"); await p.waitForSelector("#cams:not([hidden])"); await sleep(800);
    const sign = () => p.textContent('#tools [data-tool="save"]');
    await p.click('#tools [data-tool="save"]'); await p.click("#film"); assert.equal(await sign(), "Stop filming"); await sleep(1500);
    await p.click("#play"); await sleep(300); assert.equal(await sign(), "Stop filming", "a pause holds the film"); await p.click("#play"); await sleep(800);
    const [film] = await Promise.all([p.waitForEvent("download"), p.click('nav a:has-text("Locate")')]);
    assert.match(film.suggestedFilename(), /\.(webm|mp4)$/); assert.ok(fs.statSync(await film.path()).size > 5000); assert.equal(await sign(), "Save");
    assert.deepEqual(p.problems, []);
  },

  async "BUG-20261225-18 heights below zero and a hovering helicopter are shown sensibly"(b, base) {
    const p = await open(b, base);
    await go(p, base, "new");
    const r = await p.evaluate(async () => {
      const { axis } = await import("./explain.js"), { Flight } = await import("./flight.js"), { Hud } = await import("./hud.js");
      const T = Array.from({ length: 31 }, (_, i) => i * 4), at = (t) => [-83 + Math.min(t, 40) * 5e-4, 40, 300]; // east for 40 s, then still
      const f = new Flight({ geometry: { coordinates: T.map(at) }, properties: { times: T, id: "x", engine: "helicopter" } }), m = f.motion(80), root = document.createElement("div");
      new Hud(root).show({ ...m, height: 300, range: 500, delay: 1, shift: 1, look: { bearing: 0, up: 40 } });
      return { axes: [0, -30].map((v) => axis(v, true)), heading: m.heading, speed: m.speed, text: root.textContent };
    });
    for (const a of r.axes) assert.ok(a.max >= 1 && a.step > 0 && a.max / a.step < 5, JSON.stringify(a));
    assert.ok(r.speed < 0.1 && Math.abs(r.heading - 90) < 2, JSON.stringify(r)); assert.match(r.text, /hardly moving/); assert.doesNotMatch(r.text, /000°/);
  },

  async "BUG-20261225-19 picture credits fit and name the map's makers"(b, base) {
    const p = await open(b, base, {}, { viewport: { width: 900, height: 700 } });
    await go(p, base, "example-one-pass"); await p.waitForSelector("#hud:not([hidden])"); await sleep(1000);
    const said = await p.evaluate(async () => {
      const { compose } = await import("./picture.js"), { map } = globalThis.dopplerprint, said = [], real = CanvasRenderingContext2D.prototype.fillText;
      map.pin("job-1", "job", map.map.getCenter(), { label: "hidden name", onclick() {} });
      CanvasRenderingContext2D.prototype.fillText = function (t, x, y, most) { said.push([t, y, x + Math.min(most ?? 0, this.measureText(t).width), this.canvas.width]); return real.apply(this, arguments); };
      compose(document.createElement("canvas"), map, { title: "Title", line: "One line", note: "" }); CanvasRenderingContext2D.prototype.fillText = real; return said;
    });
    const at = (r) => said.find(([t]) => r.test(t));
    assert.match(at(/OpenStreetMap/)[0], /Overture Maps, © OpenStreetMap contributors/); assert.ok(at(/OpenStreetMap/)[1] > at(/One line/)[1] + 12, "credits have a line of their own"); assert.ok(at(/OpenStreetMap/)[2] <= at(/OpenStreetMap/)[3]);
    assert.equal(at(/hidden name/), undefined);
    assert.deepEqual(p.problems, []);
  },

  async "BUG-20261225-20 shortcuts work from the map and with Caps Lock, and the list says how many there are"(b, base) {
    const list = Array.from({ length: 5 }, (_, i) => ({ ...job("found"), id: `aaaaaaaaaaaa-00000${i}`, file_name: `walk ${i}.wav`, outcome: { status: "found", summary: { best: { lat: 40 + i / 10, lon: -83 } } } }));
    const p = await open(b, base, { "GET /api/jobs": { jobs: list, total: 5 } });
    await go(p, base, "example-one-pass"); await p.waitForSelector("#cams:not([hidden])");
    const cam = () => p.evaluate(() => globalThis.dopplerprint.map.camera);
    await p.focus(".maplibregl-canvas"); await p.keyboard.press("F"); assert.equal(await cam(), "follow"); await p.keyboard.press("f"); assert.equal(await cam(), "free");
    await p.evaluate(() => document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "f", repeat: true, bubbles: true }))); assert.equal(await cam(), "free");
    await p.goto(`${base}#recordings`); await p.waitForSelector("#find"); assert.doesNotMatch(await p.textContent("#panel"), /Showing the newest/);
    const fits = await p.evaluate(async () => { const { map } = globalThis.dopplerprint, real = map.fit; let n = 0; map.fit = function (...a) { n++; return real.apply(this, a); }; const f = document.querySelector("#find"); await new Promise((r) => setTimeout(r, 700)); n = 0; for (const v of ["w", "wa", "wal", "walk"]) { f.value = v; f.dispatchEvent(new Event("input")); } await new Promise((r) => setTimeout(r, 900)); return n; });
    assert.equal(fits, 1); await p.fill("#find", "walk"); await p.keyboard.press("Escape"); assert.ok(await p.isVisible("#find"));
    assert.deepEqual(p.problems, []);
  },

  async "BUG-20261225-21 kept settings are checked, and hiding flights keeps the plane"(b, base) {
    const p = await open(b, base);
    await p.addInitScript(() => { if (!sessionStorage.seen) { sessionStorage.seen = 1; localStorage.setItem("dopplerprint", JSON.stringify({ units: "furlongs", stretch: "x", view: "3d", dock: "flight" })); } });
    await go(p, base, "example-one-pass"); await p.waitForSelector("#cams:not([hidden])"); assert.ok(await p.isVisible("#profile")); assert.match(await p.textContent("#panel"), /km²/);
    const s = await p.evaluate(async () => { const { map } = globalThis.dopplerprint; map.set({ tracks: false }); await new Promise((r) => setTimeout(r, 500)); return { on: map.scene.on, tracks: map.scene.tracks, live: !!map.scene.live, stretch: map.s.stretch }; });
    assert.deepEqual(s, { on: true, tracks: false, live: true, stretch: 1 });
    await p.evaluate(() => { localStorage.setItem("dopplerprint", JSON.stringify({ units: "us" })); dispatchEvent(new StorageEvent("storage", { key: "dopplerprint" })); });
    assert.match(await p.textContent("#panel"), /sq mi/);
    const freed = await p.evaluate(() => { const { map } = globalThis.dopplerprint, gl = map.map.painter.context.gl; let made = 0, gone = 0; for (const [f, d] of [["createProgram", 1], ["deleteProgram", -1]]) { const real = gl[f]; gl[f] = function (...a) { if (d > 0) made++; else gone++; return real.apply(this, a); }; } map.map.removeLayer("flight3d"); return [made, gone]; });
    assert.equal(freed[1] - freed[0] >= 0 && freed[1] >= 3, true, String(freed));
    assert.deepEqual(p.problems, []);
  },

  async "The details can be hidden for a bigger map"(b, base) {
    const p = await open(b, base);
    await go(p, base, "example-one-pass"); await p.waitForSelector("#hud:not([hidden])");
    const w = () => p.evaluate(() => document.querySelector("#map").clientWidth), before = await w();
    await p.click("#wide"); await sleep(200); assert.ok(await w() > before + 300);
    await p.keyboard.press("d"); await sleep(200); assert.equal(await w(), before);
    await p.click("#wide"); await p.evaluate(() => { location.hash = "new"; }); await p.waitForSelector("#submit"); assert.ok(await p.isVisible("#submit"));
    assert.deepEqual(p.problems, []);
  },

  async "Curves: steps, choosing, adjusting, drawing, undo and searching again"(b, base) {
    const one = sample("two-passes-trace"), asked = [], sent = [];
    const trace = { ...one, passes: [0, 1, 2].map((id) => ({ ...one.passes[0], id, turns: false, fit: one.passes[0].line })) };
    const edited = job("found", { attempt: 3, form: { ...job("found").form, tolerance_s: 60 } });
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: edited,
      [`POST /api/jobs/${ID}/trace`]: (q) => { asked.push(q.postDataJSON().settings); return trace; },
      [`POST /api/jobs/${ID}/fit`]: (q) => { const { points } = q.postDataJSON(); sent.push(points); return points[0][1] > 900 ? { status: 422, json: { error: "No flyby shape fits that curve." } } : { ...trace.passes[1], line: points, fit: points }; },
      [`POST /api/jobs/${ID}/rerun`]: (q) => { sent.rerun = q.postDataJSON(); return { status: 202, json: job("found") }; } });
    await p.goto(`${base}#trace-${ID}`);
    await p.waitForSelector(".curves li");
    const n = () => p.$$eval("#panel .curves:first-of-type > li", (e) => e.length), rows = await n();
    assert.match(await p.textContent("#panel"), /searched 3 times/);
    assert.ok(await p.isDisabled("text=Search again with these curves"), "nothing has changed yet");
    for (let i = 1; i <= 6; i++) { await p.click(`.how-steps li:nth-child(${i}) button`); assert.ok((await p.textContent(".caption")).length > 40); }

    await p.uncheck('[data-act="use-f0"]');
    assert.ok(await p.isEnabled("text=Search again with these curves"));
    await p.click('[data-act="see-f1"]'); await p.click('[data-act="fix-f1"]');
    await p.waitForSelector(".grab");
    await p.focus('.grab[data-i="2"]'); await p.keyboard.press("Shift+ArrowDown"); await sleep(500);
    assert.ok(sent.at(-1)[2][1] < sent[0][2][1], "the arrow key lowered the point");
    assert.equal(await p.evaluate(() => document.activeElement.dataset.i), "2", "focus stays on the point");

    await p.click("text=Whole recording"); await p.click("text=Draw a curve");
    const c = await (await p.$(".chart")).boundingBox();
    await p.mouse.move(c.x + 200, c.y + 200); await p.mouse.down(); await p.mouse.move(c.x + 400, c.y + 240, { steps: 8 }); await p.mouse.up();
    await sleep(400);
    assert.equal(await n(), rows + 1); assert.match(await p.textContent("#panel"), /drawn by you/);
    await p.click("text=Undo"); assert.equal(await n(), rows);

    await p.click("text=Search again with these curves");
    await p.waitForFunction((id) => location.hash === `#job-${id}`, ID);
    const r = sent.rerun;
    assert.deepEqual([r.near, r.tolerance_s, r.settings], ["40.4246, -83.2120", 60, null]);
    assert.deepEqual(r.passes.map((x) => (x.points ? "drawn" : x.found)), trace.passes.filter((x) => x.used && x.id > 0).map((x) => (x.id === 1 ? "drawn" : x.id)));
    assert.deepEqual(p.problems, []);
  },

  async "FEAT-20261226-N1: curves heard only with the background levelled out say so"(b, base) {
    for (const levelled of [true, false]) {
      const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("found"), [`POST /api/jobs/${ID}/trace`]: { ...sample("one-pass-trace"), levelled } });
      await p.goto(`${base}#trace-${ID}`); await p.waitForSelector(".curves li");
      assert.equal(/Nothing usable was heard at first/.test(await p.textContent("#panel")), levelled);
      assert.deepEqual(p.problems, []);
    }
  },

  async "FEAT-20261226-N1: a noisy recording says that noise can change the answer"(b, base) {
    for (const s of ["found", "inconclusive"]) for (const noisy of [true, false]) {
      const d = sample("one-pass"), r = s === "found" ? d.result : { ...d.result, status: s, message: "It may be chance.", location: null, posterior: null };
      const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job(s), ...files({ ...d, result: { ...r, noisy } }) });
      await go(p, base, `job-${ID}`); await p.waitForSelector("#panel h1");
      assert.equal(/Wind, traffic, voices and other noisy sounds can change the answer/.test(await p.textContent("#panel")), noisy, `${s} ${noisy}`);
      if (process.env.SHOTS && noisy) await p.screenshot({ path: `${process.env.SHOTS}/noisy-${s}.png` });
      if (noisy && s === "found") {
        await p.click("#report"); await p.waitForSelector("#report-save:enabled", { timeout: 60000 });
        const [f] = await Promise.all([p.waitForEvent("download"), p.click("#report-save")]); assert.match(fs.readFileSync(await f.path(), "utf8"), /noisy sounds can change the answer/, "the saved report says so too");
      }
      assert.deepEqual(p.problems, []);
    }
  },

  async "Curves: settings trace again, and can be undone"(b, base) {
    const trace = sample("one-pass-trace"), asked = [];
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("found"), [`POST /api/jobs/${ID}/trace`]: (q) => { const { settings } = q.postDataJSON(); asked.push(settings); return settings?.min_snr > 15 ? { ...trace, settings, passes: [] } : { ...trace, settings: settings || trace.settings }; } });
    await p.goto(`${base}#trace-${ID}`); await p.waitForSelector(".curves li");
    await p.click("summary:has-text('Change how it listens')");
    await p.locator("[data-setting=min_snr]").fill("18");
    await p.waitForSelector("text=No aircraft was found");
    assert.equal(asked.length, 2); assert.equal(asked[1].min_snr, 18);
    assert.ok(await p.isDisabled("text=Search again with these curves"));
    await p.click("#trace >> text=Undo");
    await p.waitForSelector('[data-act="see-f0"]');
    assert.equal(await p.inputValue("[data-setting=min_snr]"), String(trace.settings.min_snr));
    assert.deepEqual(p.problems, []);
  },

  async "Curves: an example can be looked at without an engine"(b, base) {
    const p = await open(b, base, { "GET /api/info": { status: 404, json: {} } });
    await p.goto(`${base}#example-one-pass`); await p.click("text=See how they were found");
    await p.waitForSelector(".curves li");
    assert.equal(await p.isVisible("text=Draw a curve"), false); assert.ok(await p.isDisabled('[data-act="use-f0"]'));
    await p.click("text=Play the steps"); assert.match(await p.textContent(".how-steps [aria-current]"), /Raw/);
    await p.click("text=Back to the result"); await p.waitForSelector(".pin-best");
    assert.deepEqual(p.problems, []);
  },

  async "Curves: a turning plane's line is shown whole, not as a straight flyby"(b, base) {
    const p = await open(b, base, { "GET /api/info": { status: 404, json: {} } });
    await p.goto(`${base}#example-two-passes`); await p.click("text=See how they were found");
    await p.waitForSelector(".curves li");
    assert.match(await p.textContent(".curves li"), /not a straight flyby/);
    assert.equal(await p.$$eval(".chart path.fit", (e) => e.length), 1);
    assert.deepEqual(p.problems, []);
  },

  async "Curves: hand-made curves go along when the time is changed"(b, base) {
    const passes = [{ points: [[1, 200], [30, 180], [60, 170]], snap: true }]; let sent;
    const j = job("inconclusive", { files: {}, form: { ...job("found").form, passes } });
    const p = await open(b, base, { [`GET /api/jobs/${ID}`]: j, [`POST /api/jobs/${ID}/rerun`]: (q) => { sent = q.postDataJSON(); return { status: 202, json: j }; } });
    await go(p, base, `again-${ID}`);
    assert.ok(await p.isChecked("#keep-curves"));
    await p.click("#submit"); await p.waitForFunction(() => location.hash.startsWith("#job"));
    assert.deepEqual(sent.passes, passes);
  },

  async "FEAT-20261226-M1 several recordings are checked, searched one after another and listed"(b, base) {
    const looks = { "a.mp3": { saved: { t: 1788873810, wall: null, is_start: false }, heard: { duration_s: 600, verdict: "usable", passes_s: [62.1], why: null }, error: null },
      "b.mp3": { saved: null, heard: { duration_s: 60, verdict: "usable", passes_s: [5, 40], noisy: true, why: null }, error: null }, "c.mp3": { saved: { t: 1788873600, wall: null, is_start: true }, heard: { duration_s: 60, verdict: "nothing", passes_s: [], why: "The recording is silent." }, error: null } };
    const jobs = []; let listening = 0, most = 0;
    const p = await open(b, base, {
      "POST /api/look": async (q) => { most = Math.max(most, ++listening); await sleep(60); listening--; return looks[decodeURIComponent(q.headers()["x-filename"])]; },
      "POST /api/jobs": (q) => { const name = decodeURIComponent(q.headers()["x-filename"]), j = job("found", { id: `0123456789ab-00000${jobs.length}`, state: jobs.length ? "queued" : "running", outcome: null, file_name: name, form: JSON.parse(decodeURIComponent(q.headers()["x-locate"])) }); jobs.push(j); return { status: 202, json: j }; },
      "GET /api/jobs": () => ({ jobs: [...jobs].reverse(), total: jobs.length }),
      ...Object.fromEntries([0, 1].map((i) => [`GET /api/jobs/0123456789ab-00000${i}`, () => ({ ...jobs[i], events: [{ stage: "search", message: "testing spots" }] })])),
    });
    const line = (name) => p.locator(".several tbody tr", { hasText: name }), files = ["b.mp3", "a.mp3", "c.mp3", "notes.txt", "._a.mp3"].map((name) => ({ name, mimeType: name.endsWith("mp3") ? "audio/mpeg" : "text/plain", buffer: mp3 }));
    // More than one file in the ordinary box leads here as well.
    await go(p, base, "new"); await p.setInputFiles("#file", files); await p.waitForSelector(".several tbody tr"); assert.equal(await p.evaluate(() => location.hash), "#several");
    await line("c.mp3").getByText("The recording is silent").waitFor(); await line("b.mp3").getByText("Noisy, which can change the answer").waitFor();
    assert.deepEqual(await p.$$eval(".several .name", (e) => e.map((x) => x.textContent)), ["a.mp3", "b.mp3", "c.mp3"]); assert.equal(most, 1, "one at a time");
    assert.match(await p.textContent("#several-say"), /^1 file left out because it isn't sound\. 2 recordings still need a start time or a place\./);
    assert.ok(await p.isDisabled("#several-go")); assert.ok(!(await line("c.mp3").locator("input[type=checkbox]").isChecked()), "a silent one isn't searched unless asked for");
    // Ten minutes long, start or stop unknown: the middle, with room for both. In another zone the same moment.
    assert.match(await line("a.mp3").textContent(), /Yes, at 1:02.*From the metadata, give or take 7 minutes/); assert.equal(await line("a.mp3").locator("input[id^=clock]").inputValue(), "09:18:30");
    await p.selectOption("#several-tz", "UTC"); assert.equal(await line("a.mp3").locator("input[id^=clock]").inputValue(), "13:18:30");
    await p.fill("#several-near", "40.4246, -83.2120"); assert.equal(await p.textContent("#several-go"), "Search 1 recording");
    assert.match(await line("b.mp3").textContent(), /Not in the file\. Fill in when it started/);
    await line("b.mp3").locator("input[id^=day]").fill("08/09/26"); await line("b.mp3").locator("input[id^=clock]").fill("13:00"); await line("b.mp3").locator("input[aria-label^=Place]").fill("51.5, -0.1"); await line("b.mp3").getByText("Outside the 48").waitFor();
    await line("b.mp3").locator("input[aria-label^=Place]").fill("Livermore, CA"); assert.equal(await p.textContent("#several-go"), "Search 2 recordings");
    await p.click("#several-go"); await line("a.mp3").getByText("Testing spots.").waitFor();
    assert.deepEqual(jobs.map((j) => [j.file_name, j.form.start, j.form.tolerance_s, j.form.near]), [["a.mp3", "2026-09-08T13:18:30+00:00", 420, "40.4246, -83.2120"], ["b.mp3", "2026-09-08T13:00:00+00:00", 120, "Livermore, CA"]]);
    // One is found, the other isn't. Only the found one gets coordinates, on the page and in the file.
    Object.assign(jobs[0], { state: "done", outcome: { status: "found", message: "", needs: [], summary: { best: { lat: 40.42461, lon: -83.21204 }, confidence: "high", aircraft: [{ label: "=N1", t_audio_s: 62 }] } } });
    Object.assign(jobs[1], { state: "done", outcome: { status: "inconclusive", message: "It may be chance.", needs: [], summary: { best: { lat: 1.5, lon: 2.5 }, aircraft: [] } } });
    await line("b.mp3").getByText("Can't tell").waitFor(); assert.match(await line("a.mp3").textContent(), /Located, high confidence40\.42461, -83\.21204Heard =N1/); assert.doesNotMatch(await line("b.mp3").textContent(), /1\.5/);
    assert.match(await p.textContent("#several-say"), /2 of 2 searched, 1 located\./);
    const [got] = await Promise.all([p.waitForEvent("download"), p.click("#several-csv")]), csv = fs.readFileSync(await got.path(), "utf8").split("\r\n");
    assert.equal(csv[1], `"a.mp3","Located","40.42461","-83.21204","high","'=N1","2026-09-08T13:18:30+00:00","40.4246, -83.2120",""`); assert.match(csv[2], /^"b\.mp3","Can't tell","","","","",/);
    // The table comes back after the page was closed.
    await p.reload(); await line("a.mp3").getByText("Located").waitFor(); assert.equal(await line("b.mp3").locator("a").first().getAttribute("href"), "#job-0123456789ab-000001"); assert.equal(await p.$$eval(".several tbody tr", (e) => e.length), 2);
    await p.click("#several-clear"); assert.equal(await p.$$eval(".several tbody tr", (e) => e.length), 0); assert.deepEqual(p.problems, []);
  },

  async "FEAT-20261226-M1 the rest can be called off, a full disk stops the sending, and a folder can be dropped"(b, base) {
    const look = { saved: { t: 1788873600, wall: null, is_start: true }, heard: { duration_s: 60, verdict: "usable", passes_s: [5], why: null }, error: null }, jobs = [], gone = []; let full = false, n = 0;
    const p = await open(b, base, { "POST /api/look": look, "GET /api/jobs": () => ({ jobs: [...jobs].reverse(), total: jobs.length }), "GET /api/jobs/0123456789ab-000000": () => jobs.find((j) => j.id.endsWith("0")),
      "POST /api/jobs": (q) => { if (full) return { status: 507, json: { error: "The disk is full." } }; const j = job("found", { id: `0123456789ab-00000${n++}`, state: jobs.length ? "queued" : "running", outcome: null, file_name: decodeURIComponent(q.headers()["x-filename"]) }); jobs.push(j); return { status: 202, json: j }; },
      ...Object.fromEntries([1, 2, 3].map((i) => [`DELETE /api/jobs/0123456789ab-00000${i}`, () => { gone.push(i); jobs.splice(jobs.findIndex((j) => j.id.endsWith(i)), 1); return { deleted: i }; }])) });
    await go(p, base, "several"); await p.fill("#several-near", "40.4246, -83.2120");
    await p.setInputFiles("#several-files", ["a.mp3", "b.mp3", "c.mp3"].map((name) => ({ name, mimeType: "audio/mpeg", buffer: mp3 }))); await p.click('#several-go:has-text("Search 3")');
    await p.waitForFunction(() => /0 of 3 searched, 0 located\. You can close/.test(document.querySelector("#several-say").textContent));
    await p.click("#several-stop"); await p.waitForSelector('#several-go:has-text("Search 2 recordings")'); assert.deepEqual(gone, [2, 1]); assert.equal(jobs.length, 1, "the one under way goes on");
    full = true; await p.click("#several-go"); await p.waitForFunction(() => /The disk is full\. The rest weren't sent/.test(document.querySelector("#several-say").textContent)); assert.equal(await p.textContent("#several-go"), "Search 2 recordings");
    // A folder in a folder, its files given in two batches as browsers do.
    await p.evaluate(() => {
      const file = (name) => ({ isDirectory: false, file: (ok) => ok(new File(["x"], name)) }), dir = (...batches) => ({ isDirectory: true, createReader: () => ({ readEntries: (ok) => ok(batches.shift() || []) }) });
      const e = new Event("drop", { bubbles: true, cancelable: true }); e.dataTransfer = { files: [], items: [{ kind: "file", webkitGetAsEntry: () => dir([file("d10.wav")], [dir([file("d9.wav"), { isDirectory: false, file: (ok, no) => no(new Error()) }]), file(".DS_Store"), file("x.pdf")]) }] }; document.body.dispatchEvent(e);
    });
    await p.waitForFunction(() => document.querySelectorAll(".several tbody tr").length === 5); assert.deepEqual((await p.$$eval(".several .name", (e) => e.map((x) => x.textContent))).slice(3), ["d9.wav", "d10.wav"]); assert.deepEqual(p.problems, []);
  },

  async "BUG-20261226-31 to 35 on the page for several recordings"(b, base) {
    const look = { saved: { t: 1788873600, wall: null, is_start: true }, heard: { duration_s: 60, verdict: "usable", passes_s: [5], why: null }, error: null }, jobs = []; let info = false, hold = 0;
    const p = await open(b, base, { "GET /api/info": async () => { while (!info) await sleep(50); return { version: "test", max_upload_bytes: 1e9 }; }, "POST /api/look": look, "GET /api/jobs": () => ({ jobs: [...jobs].reverse(), total: jobs.length }),
      "POST /api/jobs": (q) => { const j = job("found", { id: `0123456789ab-00000${jobs.length}`, state: "queued", outcome: null, file_name: decodeURIComponent(q.headers()["x-filename"]) }); jobs.push(j); return { status: 202, json: j }; },
      ...Object.fromEntries([0, 1].map((i) => [`DELETE /api/jobs/0123456789ab-00000${i}`, async () => { jobs.splice(jobs.findIndex((j) => j.id.endsWith(i)), 1); await sleep(hold); return { deleted: i }; }])) });
    const drop = (files, extra = 0) => p.evaluate(([list, extra]) => {
      const entry = ([name, text]) => ({ isDirectory: false, file: (ok) => ok(new File([text], name, { lastModified: 1e12 })) }), batches = [[...Array.from({ length: extra }, (_, i) => entry([`n${i}.txt`, ""])), ...list.map(entry)]];
      const e = new Event("drop", { bubbles: true, cancelable: true }); e.dataTransfer = { files: [], items: [{ kind: "file", webkitGetAsEntry: () => ({ isDirectory: true, createReader: () => ({ readEntries: (ok) => ok(batches.shift() || []) }) }) }] }; document.body.dispatchEvent(e);
    }, [files, extra]);
    const rows = (n) => p.waitForFunction((n) => document.querySelectorAll(".several tbody tr").length === n, n), says = (re) => p.waitForFunction((t) => new RegExp(t).test(document.querySelector("#several-say").textContent), re.source);
    // Dropped before the engine has answered: they wait for it. A copy counts once; other sound under the same name, size and time doesn't.
    await p.goto(`${base}#several`); await p.waitForFunction(() => globalThis.dopplerprint); await drop([["a.wav", "one"], ["a.wav", "one"], ["a.wav", "two"]]); await sleep(300); assert.equal(await p.$(".several tbody tr"), null); info = true;
    await rows(2); await says(/1 file left out as already in the table/); await p.fill("#several-near", "40.4246, -83.2120");
    // While the rest is being taken back, nothing can be sent.
    await p.click('#several-go:has-text("Search 2")'); await says(/0 of 2 searched, 0 located\. You can/); hold = 2800; await p.click("#several-stop"); // long enough for the page to ask about them in between (BUG-20261226-45)
    await p.waitForFunction(() => document.querySelector("#several-go").disabled);
    await p.waitForSelector('#several-go:enabled:has-text("Search 2")'); assert.equal(jobs.length, 0);
    // Known again after a reload, and forgotten for good once the recording was deleted elsewhere.
    await p.click("#several-go"); await says(/0 of 2 searched, 0 located\. You can/); await p.reload(); await rows(2); await drop([["a.wav", "one"]]); await says(/1 file left out as already in the table/); await rows(2);
    jobs.length = 0; await rows(0); assert.equal(await p.evaluate(() => localStorage.getItem("dopplerprint-several")), "[]");
    // A folder with too many files says so.
    await drop([["late.wav", "x"]], 5000); await says(/more than 5,000 files and only the first of them were read/); assert.deepEqual(p.problems, []);
    // Without an engine the page says that nothing was added.
    const q = await open(b, base, { "GET /api/info": { status: 404, json: {} } }); await go(q, base, "new"); await q.setInputFiles("#file", ["a.mp3", "b.mp3"].map((name) => ({ name, mimeType: "audio/mpeg", buffer: mp3 }))); await q.waitForSelector("text=The files you chose weren't added"); await q.close();
  },

  async "BUG-20261226-58: a sound track that is turned off is not the one that is taken"(b, base) {
    const p = await open(b, base); await go(p, base, "new"); const file = fs.readFileSync(path.join(WEB, "../../../dp-core/src/audio/testdata/tone250-video.mov")), moov = file.lastIndexOf("moov") - 4;
    assert.ok(moov > file.lastIndexOf("mdat")); const from = file.lastIndexOf("trak", file.indexOf("soun", moov)) - 4, own = file.subarray(from, from + file.readUInt32BE(from)), off = Buffer.from(own);
    off[off.indexOf("tkhd") + 7] &= 0xfe; off.writeUInt32BE(0, off.indexOf("stco") + 8); off.writeUInt32BE(0, off.indexOf("stsz") + 12);
    const out = Buffer.concat([file.subarray(0, from), off, file.subarray(from)]); out.writeUInt32BE(out.readUInt32BE(moov) + off.length, moov);
    const r = await soundOf(p, "home.mov", out); assert.ok(!r.no, r.no); assert.ok(r.sound > 180000, "the one that is on plays"); await p.close();
  },

  async "BUG-20261226-60: a result card without its map or its sound is still a card"(b, base) {
    const p = await open(b, base); await go(p, base, "new"); const c = { ...sample("one-pass"), title: "walk.wav" };
    const got = await p.evaluate(async (c) => { const { draw, offerCard } = await import("./card.js"), out = await draw(c, { spec: null, pic: { url: "data:image/png;base64,AAAA" }, credit: "" });
      const gone = () => Promise.reject(new Error("gone")); offerCard(c, { spec: gone(), map: gone, credit: "" }); return out.height; }, c);
    assert.ok(got > 400); await p.waitForSelector("#card-save:enabled"); assert.deepEqual(p.problems, []); await p.close();
  },

  async "BUG-20261226-66, 67, 69, 70: the plane form keeps to the recordings in it, and nothing unknown is told"(b, base) {
    const example = sample("plane"), [f] = example.result.flights, r = example.result; let sent = null;
    const reply = { ...r, status: "several", message: "Two fit.", check: null, recordings: r.recordings.slice(0, 2), flights: [f, { ...f, height_m: null, height_pm: null }] };
    const p = await open(b, base, { "POST /api/plane": (q) => { sent = JSON.parse(decodeURIComponent(q.headers()["x-plane"])); return reply; } }); await go(p, base, "plane");
    const put = (n, name) => p.setInputFiles(`#plane-file-${n}`, { name, mimeType: "audio/mpeg", buffer: mp3 });
    for (const n of [1, 3]) { await put(n, `${n}.mp3`); await p.fill(`#plane-place-${n}`, `40.42${n}, -83.21`); await p.fill(`#plane-when-${n}`, "0:04"); }
    // The player's place counts as typed, also after a look at the other way, and never reads 0:60.0.
    await p.evaluate(() => Object.defineProperty(document.querySelector("#plane audio"), "currentTime", { get: () => 59.96 })); await p.click("#plane-here-1"); assert.equal(await p.inputValue("#plane-when-1"), "1:00.0");
    await p.check("#plane-times"); await p.check("#plane-clap"); assert.equal(await p.inputValue("#plane-when-1"), "1:00.0");
    await p.click("#plane-go"); await p.waitForSelector("#plane-flight-1"); assert.equal(sent.recordings[0].at_s, 60); assert.match(await p.textContent("#panel"), /Mic 1.*Mic 3/s); assert.doesNotMatch(await p.textContent("#panel"), /Mic 2/);
    await p.waitForFunction(() => /^Possible plane, .* up/.test(document.querySelector("#callout").textContent)); await p.click("#plane-flight-1"); await p.waitForFunction(() => document.querySelector("#callout").textContent === "Possible plane, height unknown");
    assert.match(await p.textContent("#panel"), /Mic 1Can't tell without the height/); assert.doesNotMatch(await p.textContent("#live"), /\d|late|pitch/);
    // Another file in the row: what was said about the old one goes.
    await p.click("text=Change the recordings"); await put(1, "other.mp3"); assert.deepEqual([await p.inputValue("#plane-place-1"), await p.inputValue("#plane-when-1"), await p.inputValue("#plane-when-3")], ["", "", "0:04"]);
    assert.deepEqual(p.problems, []); await p.close();
    let asked = 0; const q = await open(b, base, { "GET /api/info": { status: 404, json: {} }, "POST /api/plane": () => { asked++; return {}; } }); await go(q, base, "plane"); await q.waitForSelector("text=can't work out a path"); await q.press("#plane-place-1", "Enter"); assert.equal(asked + (await q.textContent("#plane-error")).length, 0); await q.close();
  },

  async "BUG-20261226-76, 77, 78: a phone that may still be on, a picture nobody waits for, and a report without times"(b, base) {
    let state = { step: "open" };
    const p = await open(b, base, { "GET /api/info": { version: "test", max_upload_bytes: 1e9, phone: { on: false } }, "GET /api/phone": () => state, "POST /api/phone": (q) => JSON.parse(q.postData()).on ? { url: "https://192.168.1.5:8747/open/0123456789abcdef", code: ["1"] } : { status: 500, json: { error: "It didn't work." } } });
    await go(p, base, "new"); await p.click("#phone summary"); await p.click("#phone-on"); await p.click("#phone-off"); await p.waitForSelector("text=It may still be on"); assert.equal(await p.locator("#phone-off").count(), 1);
    state = { step: null }; await p.click("#phone-off"); await p.waitForSelector("#phone-on");
    const took = await p.evaluate(async () => { const { Chart } = await import("./map.js").catch(() => ({})), stop = new AbortController(); stop.abort(); const t = performance.now(), m = Chart || Object.values(await import("./map.js")).find((x) => x?.prototype?.still); return [await m.prototype.still.call({}, [], {}, [10, 10], () => {}, stop.signal), performance.now() - t]; });
    assert.equal(took[0], null); assert.ok(took[1] < 1000);
    const text = await p.evaluate(async () => { const { recordings } = await import("./together.js"), part = (role) => ({ role, clock: { start_utc: "2026-09-08 13:15:25 UTC" }, start: { nominal: 0 }, aircraft: [{ registration: "N1134F", icao24: "a", type_code: "C172" }] });
      const job = { file_name: "a.wav", form: { also: [{ id: "x", name: "secret.wav" }] } }, r = { status: "inconclusive", recordings: [part("backs"), part("left_out")] }; return [true, false].map((bare) => recordings(r, job, bare).textContent); });
    assert.doesNotMatch(text[0], /N1134F|Started|2026|\/09\/|secret/); assert.match(text[1], /N1134F.*secret/s); await p.close();
  },

  async "BUG-20261228-03: a spot another program calls unreliable isn't compared as its answer"(b, base) {
    const d = sample("one-pass"), a = d.result.posterior.answer, p = await open(b, base, { [`GET /api/jobs/${ID}`]: job("found"), ...files(d) }), spot = { lat: a.lat, lon: a.lon };
    await go(p, base, `job-${ID}`); await p.click("#compare summary");
    const point = (properties) => ({ type: "FeatureCollection", features: [{ type: "Feature", properties, geometry: { type: "Point", coordinates: [a.lon, a.lat] } }] });
    for (const [o, yes] of [[{ result: { status: "inconclusive", location: spot } }, false], [{ location: { ...spot, reliable: false } }, false], [{ ok: true, best: { ...spot, status: "low confidence" } }, false], [point({ rank: 1, reliable: false }), false], [{ ...point({}), run: { status: "inconclusive" } }, false], [{ result: { status: "found", location: spot } }, true], [point({ rank: 1, reliable: true }), true]]) {
      await p.evaluate(() => document.querySelector("#compared").replaceChildren()); await p.setInputFiles("#other-file", { name: "x.json", mimeType: "application/json", buffer: Buffer.from(JSON.stringify(o)) }); await p.waitForFunction(() => document.querySelector("#compared").childElementCount);
      assert.match(await p.innerText("#compared"), yes ? /^They agree/ : /^Can't tell/, JSON.stringify(o)); assert.equal(await p.locator(".pin-other").count(), yes ? 1 : 0);
    }
    assert.deepEqual(p.problems, []); await p.close();
  },

  async "BUG-20261228-07: a video under any name goes without its picture, and a sound stays as it is"(b, base) {
    const p = await open(b, base), video = fs.readFileSync(path.join(WEB, "../../../dp-core/src/audio/testdata/tone250-video.mov")); await go(p, base, "new");
    for (const name of ["memo.m4a", "memo.wav", "memo", "memo.webm"]) { const r = await soundOf(p, name, video); assert.ok(!r.no, `${name}: ${r.no}`); assert.ok(!r.same && r.bytes.length < video.length * 0.6 && r.sound > 180000, name); }
    assert.ok((await soundOf(p, "a.mp3", mp3)).same); assert.ok((await soundOf(p, "short.mp3", Buffer.from("ID3"))).same);
    const el = (id, ...x) => { const body = Buffer.concat(x.map((y) => Buffer.from(y))); return Buffer.concat([Buffer.from(id), Buffer.from([0x40 | (body.length >> 8), body.length & 255]), body]); };
    const screen = Buffer.concat([el([0x1a, 0x45, 0xdf, 0xa3], el([0x42, 0x82], Buffer.from("webm"))), el([0x18, 0x53, 0x80, 0x67], el([0x16, 0x54, 0xae, 0x6b], el([0xae], [0xd7, 0x81, 1, 0x83, 0x81, 1])))]);
    assert.ok((await soundOf(p, "screen.ogg", screen)).no, "a screen recording called a sound");
    // BUG-20261228-51: other kinds of video, a picture in a second index, and sound before the tracks.
    const ogg = (kind, parts = 1) => { const head = Buffer.alloc(27 + parts, 200); head.fill(0, 0, 26); head.write("OggS"); head[5] = 2; head[26] = parts; const body = Buffer.alloc(200 * parts); body.write(kind, "latin1"); return Buffer.concat([head, body]); };
    const page = Buffer.concat([Buffer.from("OggS"), Buffer.alloc(22), Buffer.from([1, 50]), Buffer.alloc(50)]);
    assert.ok((await soundOf(p, "a.ogg", Buffer.concat([ogg("\x01vorbis"), page, page, ogg("\x01vorbis"), page]))).same); assert.ok((await soundOf(p, "a.mp3", Buffer.concat([ogg("\x01vorbis"), page, ogg("\x80theora"), page]))).no, "joined files");
    // BUG-20261228-66: lists of tracks that say nothing, or come late.
    const start = el([0x1a, 0x45, 0xdf, 0xa3], el([0x42, 0x82], Buffer.from("webm"))), list = (...t) => el([0x16, 0x54, 0xae, 0x6b], ...t), of = (t) => el([0xae], [0xd7, 0x81, 1], t ? [0x83, 0x81, t] : []), blocks = el([0x1f, 0x43, 0xb6, 0x75], [0xe7, 0x81, 0]);
    for (const x of [[list(), blocks], [list(of(0)), blocks], [list(of(2)), blocks, list(of(1)), blocks]]) assert.ok((await soundOf(p, "memo.mp3", Buffer.concat([start, el([0x18, 0x53, 0x80, 0x67], ...x)]))).no);
    assert.ok((await soundOf(p, "memo.weba", Buffer.concat([start, el([0x18, 0x53, 0x80, 0x67], list(of(2)), blocks, blocks)]))).same);
    assert.ok((await soundOf(p, "a.ogg", Buffer.concat([ogg("\x01vorbis"), Buffer.from("OggS\0\0 \x80theora in a note", "latin1"), Buffer.alloc(60)]))).same, "sound that speaks of a video");
    const ts = Buffer.alloc(600); for (let i = 0; i < 600; i += 188) ts[i] = 0x47;
    for (const [what, x] of [["avi", Buffer.concat([Buffer.from("RIFF"), Buffer.alloc(4), Buffer.from("AVI "), Buffer.alloc(40)])], ["void", Buffer.concat([screen.subarray(0, screen.indexOf(Buffer.from([0x18, 0x53, 0x80, 0x67]))), Buffer.from([0xec, 0x82, 0, 0]), screen.subarray(screen.indexOf(Buffer.from([0x18, 0x53, 0x80, 0x67])))])],
      ["ogg", ogg("\x80theora")], ["ogg behind a long page", Buffer.concat([ogg("\x7fFLAC", 40), ogg("\x80theora")])], ["flv", Buffer.concat([Buffer.from("FLV\x01"), Buffer.alloc(40)])], ["ts", ts],
      ["second", Buffer.concat([mp4Box("ftyp", "isom", Buffer.alloc(4)), mp4Box("moov"), mp4Box("moov", mp4Box("trak", mp4Box("mdia", mp4Box("hdlr", Buffer.alloc(8), "vide", Buffer.alloc(13)))))])],
      ["late", Buffer.concat([el([0x1a, 0x45, 0xdf, 0xa3], el([0x42, 0x82], Buffer.from("webm"))), el([0x18, 0x53, 0x80, 0x67], el([0x1f, 0x43, 0xb6, 0x75], [0xe7, 0x81, 0]))])]]) assert.ok((await soundOf(p, "memo.mp3", x)).no, what); await p.close();
  },

  async "BUG-20261228-38: no place in a video can carry words along"(b, base) {
    const p = await open(b, base), data = path.join(WEB, "../../../dp-core/src/audio/testdata"), video = fs.readFileSync(path.join(data, "tone250-video.mov")); await go(p, base, "new");
    const size = video.readUInt32BE(0), named = Buffer.concat([mp4Box("ftyp", video.subarray(8, size), "iPho", "+40.", "7128"), video.subarray(size)]);
    // What is behind the kind of file moved, and with it where the sound is said to be.
    for (let at = 0; (at = named.indexOf("stco", at + 1)) > 0;) for (let i = 0; i < named.readUInt32BE(at + 8); i++) named.writeUInt32BE(named.readUInt32BE(at + 12 + 4 * i) + 12, at + 12 + 4 * i);
    const r = await soundOf(p, "home.mov", named); assert.ok(!r.no, r.no); assert.doesNotMatch(r.bytes, /iPho|\+40\.|7128/); assert.ok(r.sound > 180000);
    const webm = fs.readFileSync(path.join(data, "tone250.webm")), plain = await soundOf(p, "a.webm", webm); assert.ok(!plain.no && plain.sound > 180000, plain.no);
    const edited = (from, to) => { const x = Buffer.from(webm), at = x.indexOf(from); assert.ok(at > 0, from); x.write(to, at, "latin1"); return x; };
    assert.match((await soundOf(p, "a.webm", edited("A_OPUS", "MY_TEL"))).no, /kind of sound/); assert.match((await soundOf(p, "a.webm", edited("webm", "bob!"))).no, /kind of video/);
    // Words behind the end of the sound's set-up, and a "number" that is a sentence.
    const head = webm.indexOf("OpusHead"), len = webm[head - 1] & 0x7f; assert.ok(len === 19, `${len}`);
    const el = (id, body) => Buffer.concat([Buffer.from(id), Buffer.from([0x80 | body.length]), Buffer.from(body)]);
    const track = (setup, extra) => { const t = Buffer.concat([Buffer.from([0xd7, 0x81, 1, 0x83, 0x81, 2]), el([0x86], "A_OPUS"), el([0x63, 0xa2], setup), extra]); return Buffer.concat([Buffer.from([0x1a, 0x45, 0xdf, 0xa3]), Buffer.from([0x87]), el([0x42, 0x82], "webm"), Buffer.from([0x18, 0x53, 0x80, 0x67, 0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]), el([0x16, 0x54, 0xae, 0x6b], el([0xae], t)), Buffer.from([0x1f, 0x43, 0xb6, 0x75, 0x8a, 0xe7, 0x81, 0, 0xa3, 0x85, 0x81, 0, 0, 0x80, 1])]); };
    const got = await soundOf(p, "a.webm", track(Buffer.concat([webm.subarray(head, head + 19), Buffer.from("Bob, +40.7128")]), el([0x88], "his house number"))); assert.ok(!got.no, got.no); assert.doesNotMatch(got.bytes, /Bob|7128|house/); assert.match(got.bytes, /OpusHead/);
    // BUG-20261228-50: a second name or set-up, and words behind the kind of file.
    const good = webm.subarray(head, head + 19); assert.ok(!(await soundOf(p, "a.webm", track(good, Buffer.alloc(0)))).no);
    for (const twice of [el([0x86], "A_OPUS"), el([0x63, 0xa2], "Bob, +40.7128")]) assert.match((await soundOf(p, "a.webm", track(good, twice))).no, /twice/);
    const uids = await soundOf(p, "a.webm", track(good, Buffer.concat(["12345678", "+40.7128"].map((x) => el([0x73, 0xc5], x))))); assert.ok(!uids.no, uids.no); assert.doesNotMatch(uids.bytes, /7128/);
    const twice = await soundOf(p, "a.webm", track(good, Buffer.concat(["12345678", "+40.7128"].map((x) => el([0xe1], el([0x78, 0xb5], x)))))); assert.ok(!twice.no, twice.no); assert.doesNotMatch(twice.bytes, /7128/);
    const many = Buffer.concat([good.subarray(0, 18), Buffer.from([1, 1, 1]), Buffer.from("+40.7128")]); many[9] = 8; assert.match((await soundOf(p, "a.webm", track(many, Buffer.alloc(0)))).no, /set-up/);
    assert.match((await soundOf(p, "a.webm", track(Buffer.from("Bob, +40.7128 is here"), Buffer.alloc(0)))).no, /set-up/);
    const long = track(good, Buffer.alloc(0)); assert.match((await soundOf(p, "a.webm", Buffer.concat([long.subarray(0, 4), el([], el([0x42, 0x82], `webm${"\0".repeat(12)}Bob, +40.7128`)), long.subarray(12)]))).no, /kind of video/);
    await p.close();
  },

  async "BUG-20261228-15, 16, 17, 24: the recording on the form is the one that is searched and shown"(b, base) {
    let sent = [], wait = null, free; const j = job("found", { file_name: "one.mp3" }), log = [];
    const p = await open(b, base, { "GET /api/info": { version: "test", max_upload_bytes: mp3.length + 10 }, "POST /api/jobs": async (q) => { sent.push(decodeURIComponent(q.headers()["x-filename"])); await wait; return { status: 202, json: j }; }, [`GET /api/jobs/${ID}`]: j, ...files(sample("one-pass")),
      "POST /api/logs": async (q) => { await sleep(150); log.push(decodeURIComponent(q.headers()["x-filename"])); return { id: `aaaaaaaaaaaa-00000${log.length}`, name: log.at(-1), holds: null }; } });
    const put = (name, buffer = mp3) => p.setInputFiles("#file", { name, mimeType: "audio/mpeg", buffer }), named = (re) => p.waitForFunction((t) => new RegExp(t).test(document.querySelector("#file-note").textContent), re);
    await go(p, base, "new"); await put("one.mp3"); await p.waitForSelector("#part-row:not([hidden])"); await put("big.mp3", Buffer.concat([mp3, Buffer.alloc(20)])); await named("Not used"); assert.match(await p.textContent("#file-name"), /big/);
    await p.click("#submit"); await sleep(300); assert.deepEqual(sent, [], "the one before isn't sent under another's name");
    // Another one chosen while the first is on its way.
    wait = new Promise((r) => { free = r; }); await put("one.mp3"); await p.waitForSelector("#part-row:not([hidden])"); await setStart(p, "2026-09-08T09:18:30"); await p.fill("#near", "40.4246, -83.2120"); await p.click("#submit"); for (let i = 0; !sent.length && i < 100; i++) await sleep(100);
    await put("two.mp3"); await p.waitForFunction(() => document.querySelector("#file-name").textContent === "two.mp3" && !globalThis.dopplerprint.form.taking); free(); await p.waitForSelector("text=one.mp3 is being searched");
    assert.deepEqual(sent, ["one.mp3"]); assert.equal(await p.evaluate(() => location.hash), "#new"); assert.equal(await p.textContent("#file-name"), "two.mp3");
    await p.close();
    const q = await open(b, base, { "POST /api/logs": async (r) => { await sleep(100); log.push(decodeURIComponent(r.headers()["x-filename"])); return { id: `aaaaaaaaaaaa-00000${log.length}`, name: log.at(-1), holds: null }; } });
    await go(q, base, "new"); const most = await q.evaluate(async () => { const f = globalThis.dopplerprint.form, lot = (k) => [0, 1, 2, 3].map((i) => new File(["x"], `${k}${i}.gpx`)); await Promise.all([f.addLogs(lot("a")), f.addLogs(lot("b")), f.addLogs(lot("c"))]); return f.logs.length; });
    assert.equal(most, 5); await q.close();
  },

  async "BUG-20261228-18: a failed estimate takes the last one's question along"(b, base) {
    let ok = true; const p = await open(b, base, { "POST /api/estimate": () => (ok ? { days: 7, windows: 7, checkable: true, download_gb: 30, disk_gb: 60, used_gb: 2, limit_gb: 20, free_gb: 500, search_s: [60, 600], device: "cpu" } : { status: 422, json: { error: "That place wasn't found." } }) });
    await go(p, base, "new"); await setStart(p, "2026-09-08T09:18:30"); await p.fill("#near", "40.4246, -83.2120"); await p.selectOption("#days", "7"); await p.locator("#near").blur(); await p.waitForSelector("#disk-row:not([hidden])"); await p.check("#disk");
    ok = false; await p.fill("#near", "Nowhere"); await p.locator("#near").blur(); await p.waitForFunction(() => /wasn't found/.test(document.querySelector("#scope-text").textContent));
    assert.deepEqual(await p.evaluate(() => [document.querySelector("#disk-row").hidden, document.querySelector("#scope-luck").hidden, "max_gb" in globalThis.dopplerprint.form.scope.fields()]), [true, true, false]); assert.deepEqual(p.problems, []); await p.close();
  },

  async "BUG-20261228-20, 44: a result without an answer doesn't speak of one, and a start far outside isn't just outside"(b, base) {
    const d = sample("one-pass"), show = async (r, status) => { const p = await open(b, base, { [`GET /api/jobs/${ID}`]: job(status), ...files({ ...d, result: { ...d.result, ...r } }) }); await go(p, base, `job-${ID}`); await p.waitForSelector("h1"); const t = await p.textContent("#panel"); await p.close(); return t; };
    const none = await show({ status: "inconclusive", location: null, posterior: null, rejected: d.result.location, reasons: [{ code: "chance_match", message: "may be chance." }], passes_from: "engine" }, "inconclusive"); assert.match(none, /curves were traced from the sound/); assert.doesNotMatch(none, /The answer rests on/);
    const clock = (better_s) => ({ clock_check: { searched_s: 300, given_tolerance_s: 60, better_s, pinned: false, corrected: false } });
    assert.match(await show(clock(70), "found"), /That is just outside/); const far = await show(clock(200), "found"); assert.match(far, /That is outside/); assert.doesNotMatch(far, /just outside/);
  },

  async "BUG-20261228-21, 35: two presses make one search, and a running recording is deleted once it has stopped"(b, base) {
    const one = sample("two-passes-trace"); let made = 0, state = "running", gone = 0; const jobs = [job("found", { state: "running", outcome: null })];
    const p = await open(b, base, { "GET /api/jobs": () => ({ jobs: gone > 1 ? [] : jobs, total: 1 }), [`GET /api/jobs/${ID}`]: () => (state === "running" ? jobs[0] : job("found")), [`DELETE /api/jobs/${ID}`]: () => { if (state === "running") { gone++; setTimeout(() => { state = "done"; }, 700); return { ok: true, stopping: true }; } gone = 2; return { ok: true }; },
      [`POST /api/jobs/${ID}/trace`]: { ...one, passes: [0, 1].map((id) => ({ ...one.passes[0], id, turns: false, fit: one.passes[0].line })) }, [`POST /api/jobs/${ID}/rerun`]: async () => { made++; await sleep(400); return { status: 202, json: jobs[0] }; } });
    await go(p, base, "recordings"); await p.click('[aria-label="Delete walk.wav"]'); await p.locator("dialog button", { hasText: /Delete/ }).last().click();
    await p.waitForSelector("text=Stopping its search first"); assert.doesNotMatch(await p.textContent("body"), /Recording deleted/); await p.waitForSelector("text=Recording deleted"); assert.equal(gone, 2);
    await p.goto(`${base}#trace-${ID}`); await p.waitForSelector(".curves li"); await p.uncheck('[data-act="use-f0"]');
    await p.evaluate(() => { for (let i = 0; i < 3; i++) [...document.querySelectorAll("button")].find((x) => /Search again with these/.test(x.textContent)).click(); }); await sleep(600); assert.equal(made, 1); await p.close();
  },

  async "BUG-20261228-22: a file added twice is known before its sound is taken out, and only as many as fit are read"(b, base) {
    const p = await open(b, base, { "POST /api/look": () => ({ saved: null, heard: null, error: null }) }), video = fs.readFileSync(path.join(WEB, "../../../dp-core/src/audio/testdata/tone250-video.mov"));
    await go(p, base, "several"); const dir = fs.mkdtempSync(path.join(require("node:os").tmpdir(), "web-")), add = (name) => { const f = path.join(dir, name); if (!fs.existsSync(f)) fs.writeFileSync(f, video); return p.setInputFiles("#several-files", f); };
    await add("a.mov"); await p.waitForFunction(() => document.querySelectorAll(".several tbody tr").length === 1); await add("a.mov"); await p.waitForFunction(() => /1 file left out as/.test(document.querySelector("#several-say").textContent)); assert.equal(await p.locator(".several tbody tr").count(), 1); assert.deepEqual(p.problems, []); await p.close(); fs.rmSync(dir, { recursive: true });
  },

  async "BUG-20261228-23: planes near the place before are not shown for the new one"(b, base) {
    let slow = 1200; const p = await open(b, base, { "POST /api/overhead": async (q) => { const { near } = q.postDataJSON(); await sleep(slow); slow = 0; return { area: { label: near, lat: 40, lon: -83 }, planes: near === "Marion" ? [{ icao24: "a", name: "N1", kind: "plane", in_s: 100, distance_m: 500 }] : [] }; } });
    await go(p, base, "new"); await p.fill("#near", "Marion"); await p.click("#coming"); await sleep(200); await p.fill("#near", "Akron"); await p.waitForFunction(() => /near Akron/.test(document.querySelector("#coming-note").textContent), null, { timeout: 15000 });
    assert.equal(await p.locator("#coming-list li").count(), 0); await p.close();
    // BUG-20261228-55: nor for none at all.
    slow = 1200; const q = await open(b, base, { "POST /api/overhead": async () => { await sleep(1000); return { area: { label: "Marion", lat: 40, lon: -83 }, planes: [{ icao24: "a", name: "N1", kind: "plane", in_s: 100, distance_m: 500 }] }; } });
    await go(q, base, "new"); await q.fill("#near", "Marion"); await q.click("#coming"); await sleep(200); await q.fill("#near", ""); await q.waitForFunction(() => /Fill in where you are to go on/.test(document.querySelector("#coming-note").textContent), null, { timeout: 15000 });
    assert.equal(await q.locator("#coming-list li").count(), 0); await q.close();
  },
};

(async () => {
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const base = `http://127.0.0.1:${server.address().port}/`;
  const b = await chromium.launch({ args: ["--use-fake-device-for-media-stream", "--use-fake-ui-for-media-stream", "--use-gl=swiftshader", "--enable-webgl", "--ignore-gpu-blocklist"] });
  let failed = 0;
  const todo = Object.entries(CHECKS).filter(([n]) => n.includes(process.argv[2] || ""));
  if (!todo.length) { console.error(`No check has "${process.argv[2]}" in its name. The checks are:\n  ${Object.keys(CHECKS).join("\n  ")}`); process.exit(2); }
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
