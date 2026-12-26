// Drives the site in a real browser against the real engine, through every HTTP endpoint.
//
//   cargo run --release -p dp-cli --example web_samples -- /tmp/samples /tmp/dp-cache
//   dopplerprint serve --port 8077 --cache /tmp/dp-cache --jobs /tmp/dp-jobs --allow-download false
//   node tools/web_e2e.js http://localhost:8077/ /tmp/samples/one-pass/recording.wav [<screenshot dir>] [<plane dir>]     (needs playwright)
//
// The plane dir holds three recordings of one plane: cargo run --release -p dp-core --example plane_from_mics_audio -- 1 1 clap 3 /tmp/plane
// writes /tmp/plane/1. Without it, "Find a plane" is left out.
const { chromium } = require("playwright");
const assert = require("node:assert/strict");

const [, , U, WAV, SHOTS, PLANE] = process.argv;

/** Types a start time the way a person would: the date day first, then the time. */
const setStart = async (p, iso) => { await p.fill("#day", iso.replace(/^..(..)-(..)-(..).*/, "$3/$2/$1")); await p.fill("#clock", iso.slice(11)); };
const startOf = (p) => p.evaluate(() => document.querySelector("#start").value);

(async () => {
  const b = await chromium.launch({ args: ["--use-gl=swiftshader", "--enable-webgl", "--ignore-gpu-blocklist"] });
  const p = await b.newPage({ viewport: { width: 1440, height: 900 }, timezoneId: "America/New_York" });
  const hits = new Set(), errors = [];
  p.on("request", (r) => {
    const u = new URL(r.url());
    if (u.pathname.startsWith("/api/")) hits.add(`${r.method()} ${u.pathname.replace(/[0-9a-f]{12}-[0-9a-f]{6}/, "{id}")}`);
  });
  p.on("pageerror", (e) => errors.push(e.message));
  const shot = (name) => SHOTS && p.screenshot({ path: `${SHOTS}/${name}.png` });

  // The player falls back to a silent clock, so look at the audio element itself.
  await p.addInitScript(() => {
    const play = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function () { globalThis.sound = this; return play.call(this); };
  });
  await p.goto(`${U}#new`);
  await p.waitForSelector("#start");
  await p.waitForTimeout(1500);
  await p.setInputFiles("#file", WAV);
  await p.fill("#near", "40.4246, -83.2120");
  await p.selectOption("#radius", "5");
  await setStart(p, "2026-09-08T09:23:30");
  await p.selectOption("#tol", "60");
  await p.selectOption("#days", "3");
  await p.waitForFunction(() => /3 searches over 3 days/.test(document.querySelector("#scope-text").textContent));
  await p.selectOption("#days", "1");
  await p.click("#f-claim summary");
  await p.fill("#claim", "40.4126, -83.2010");
  await p.click("#coming");
  await p.waitForFunction(() => /downloads turned off/.test(document.querySelector("#coming-note").textContent));
  // A log of some other flight that hour, far enough away not to matter.
  await p.click("#f-more summary");
  const log = ["time,latitude,longitude,altitude_m,registration", ...Array.from({ length: 60 }, (_, i) => `2026-09-08T13:${23 + Math.floor(i / 6)}:${String((i % 6) * 10).padStart(2, "0")}Z,${40.3 + i * 0.005},-83.05,900,MINE`)].join("\n");
  await p.setInputFiles("#log", { name: "mine.csv", mimeType: "text/csv", buffer: Buffer.from(log) });
  await p.waitForSelector("#logs li");
  assert.match(await p.innerText("#logs"), /MINE, 08\/09\/26 13:23 to 13:32 UTC, 60 positions/);
  await p.click("#submit");
  await p.waitForSelector(".steps", { timeout: 15000 });
  await p.waitForTimeout(1200);
  await shot("e-run");
  await p.waitForSelector(".coords", { timeout: 180000 });
  await p.waitForTimeout(2500);
  await shot("e-found");
  const at = (await p.textContent(".coords")).split(",").map(Number);
  assert.ok(Math.hypot(at[0] - 40.4126, at[1] + 83.201) < 0.003, `found ${at}`);
  assert.match(await p.textContent("#claim-result h2"), /place fits/);
  const files = await p.$$eval(".links a", (a) => Promise.all(a.map(async (x) => [x.textContent, (await fetch(x.href)).status])));
  for (const [name, status] of files) assert.equal(status, 200, name);
  assert.equal(files.length, 5, String(files));

  await p.click("#play");
  await p.waitForTimeout(1500);
  const heard = await p.evaluate(() => ({ at: globalThis.sound?.currentTime, error: globalThis.sound?.error?.message ?? null }));
  assert.ok(heard.at > 0.5 && !heard.error, `a job's own recording must play: ${JSON.stringify(heard)}`);
  await p.click("#play");

  // Correct a curve by hand and search with it.
  await p.click("text=See and fix the curves");
  await p.waitForSelector('[data-act="see-f0"]', { timeout: 30000 });
  await p.click('[data-act="see-f0"]');
  await p.click('[data-act="fix-f0"]');
  await p.focus('.grab[data-i="3"]');
  await p.keyboard.press("Shift+ArrowUp");
  await p.waitForSelector("#panel button.primary:enabled", { timeout: 15000 });
  await shot("e-curves");
  await p.click("text=Search again with these curves");
  await p.waitForSelector(".coords", { timeout: 180000 });
  await p.waitForTimeout(1500);
  const again = (await p.textContent(".coords")).split(",").map(Number);
  assert.ok(Math.hypot(again[0] - at[0], again[1] - at[1]) < 0.003, `with the adjusted curve ${again}`);
  assert.match(await p.textContent("#panel"), /picked or drawn by hand.*search 2 of this recording/);

  await p.click("text=Change details and run again");
  await p.waitForTimeout(1000);
  await p.uncheck("#keep-curves");
  assert.equal(await startOf(p), "2026-09-08T09:23:30");
  await setStart(p, "2026-09-08T10:23:30");
  await p.click("#submit");
  await p.waitForSelector('h1:has-text("Can\'t tell")', { timeout: 180000 });
  await p.waitForTimeout(1500);
  await shot("e-inconclusive");
  assert.equal(await p.$(".pin-best"), null, "an inconclusive result must not show an answer pin");
  await p.click("#considered summary");
  assert.match(await p.textContent("#considered"), /Turned down: [\d.]+, -[\d.]+|nothing to show on the map/);
  assert.equal(await p.$(".pin-best"), null, "opening what it considered must not create an answer");

  await p.click("text=Change details and run again");
  await p.waitForTimeout(800);
  await setStart(p, "");
  await p.click("#submit");
  await p.waitForSelector("fieldset.need", { timeout: 30000 });
  await p.waitForTimeout(800);
  await shot("e-needs");

  await p.goto(`${U}#recordings`);
  await p.waitForSelector(".jobs");
  await p.waitForTimeout(500);
  await shot("e-list");
  const before = (await p.$$(".jobs li")).length;
  await p.click(".jobs .plain");
  await p.click("dialog .danger");
  await p.waitForTimeout(800);
  assert.equal((await p.$$(".jobs li")).length, before - 1);

  await p.goto(`${U}#new`);
  await p.click("#phone summary"); await p.click("#phone-on"); await p.waitForSelector("#phone svg path"); await p.waitForResponse(/api\/phone$/); await p.click("#phone-off"); await p.waitForSelector("#phone-on");

  // The path of a plane from three simulated recordings, made by the example plane_from_mics_audio.
  if (PLANE) {
    const { form, example } = JSON.parse(require("node:fs").readFileSync(`${PLANE}/plane.json`));
    await p.goto(`${U}#plane`); await p.waitForSelector("#plane-go:enabled");
    for (const [i, m] of form.entries()) { await p.setInputFiles(`#plane-file-${i + 1}`, `${PLANE}/${m.name}`); await p.fill(`#plane-place-${i + 1}`, `${m.lat}, ${m.lon}`); await p.fill(`#plane-when-${i + 1}`, String(m.at_s)); }
    await p.click("#plane-go"); await p.waitForSelector('h1:has-text("A plane flying")', { timeout: 90000 }); await p.waitForTimeout(2500); await shot("e-plane");
    assert.ok(Math.abs(parseFloat(await p.textContent("#plane-values dd")) - 3.6 * example.speed_mps) < 8, await p.textContent("#plane-values"));
  }

  const want = ["DELETE /api/jobs/{id}", "GET /api/info", "GET /api/jobs", "GET /api/jobs/{id}", "GET /api/jobs/{id}/audio", "GET /api/phone", "POST /api/estimate",
    ...["geojson", "gpkg", "html", "json", "spectrogram"].map((k) => `GET /api/jobs/{id}/files/${k}`), "POST /api/jobs", "POST /api/jobs/{id}/fit", "POST /api/jobs/{id}/rerun", "POST /api/jobs/{id}/trace", "POST /api/logs", "POST /api/look", "POST /api/phone", "POST /api/overhead", ...(PLANE ? ["POST /api/plane"] : [])];
  assert.deepEqual([...hits].sort(), want.sort());
  assert.deepEqual(errors, []);
  console.log(`ok: ${want.length} endpoints used, answer ${at}`);
  await b.close();
})().catch((e) => { console.error(e); process.exit(1); });
