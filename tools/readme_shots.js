// Takes the README's pictures again, from the bundled examples. Needs playwright, and internet for the map backgrounds.
//
//   cargo run --release -p dp-cli --example web_samples -- /tmp/samples /tmp/dp-cache
//   dopplerprint serve --port 8077 --cache /tmp/dp-cache --jobs /tmp/dp-jobs --allow-download false
//   node tools/readme_shots.js http://localhost:8077/ [picture name]
//
// Only "several" searches for real, in /tmp/samples or the folder in $SAMPLES. With `serve --demo` its results are made up.
const { chromium } = require("playwright");
const fs = require("node:fs"), path = require("node:path");

const U = process.argv[2], ONLY = process.argv[3], ROOT = path.join(__dirname, ".."), OUT = path.join(ROOT, "docs/img/readme");
const wait = (p, s) => p.waitForTimeout(s * 1000);
const seek = (p, t) => p.$eval("#scrub", (e, v) => { e.value = v; e.dispatchEvent(new Event("input", { bubbles: true })); e.dispatchEvent(new Event("change", { bubbles: true })); }, t);
const example = async (p, id, view, t) => { await p.goto(`${U}#example-${id}`); await wait(p, 6); await p.click(`[data-view="${view}"]`); if (t) await seek(p, t); };

/** Types a start time the way a person would: the date day first, then the time. */
const setStart = async (p, iso, row = "") => { await p.fill(`#day${row}`, iso.replace(/^..(..)-(..)-(..).*/, "$3/$2/$1")); await p.fill(`#clock${row}`, iso.slice(11)); };

const SHOTS = {
  "home": async (p) => { await p.goto(U); },
  "result-3d": async (p) => { await example(p, "two-passes", "3d", 62); },
  "from-the-microphone": async (p) => { await example(p, "two-passes", "3d", 60); await p.click('[data-cam="listen"]'); },
  "mirror-spot": async (p) => { await example(p, "one-pass", "map", 40); },
  "cant-tell": async (p) => { await p.goto(`${U}#example-wrong-hour`); },
  "curves": async (p) => { await p.goto(`${U}#trace-example-two-passes`); },
  "locate": async (p) => {
    await p.goto(`${U}#new`); await p.waitForSelector("#start"); await wait(p, 2);
    await p.setInputFiles("#file", path.join(ROOT, "crates/dp-serve/src/web/samples/two-passes.mp3"));
    await p.fill("#near", "40.503, -83.201"); await p.selectOption("#radius", "5"); await setStart(p, "2026-09-08T09:15:25"); await p.selectOption("#tol", "60");
    await p.evaluate(() => { document.activeElement.blur(); document.querySelector("#panel").scrollTop = 0; });
  },
  "several": async (p) => {
    const rows = [["marion-north.wav", "two-passes", "2026-09-08T09:15:25", "40.51, -83.21"], ["marion-south.wav", "one-pass", "2026-09-08T09:23:20", "40.42, -83.21"], ["marion-south-wrong-clock.wav", "one-pass", "2026-09-08T09:53:20", "40.42, -83.21"]];
    await p.goto(`${U}#several`); await wait(p, 2); await p.selectOption("#several-radius", "5"); await p.selectOption("#several-tol", "60");
    await p.setInputFiles("#several-files", rows.map(([name, id]) => ({ name, mimeType: "audio/wav", buffer: fs.readFileSync(path.join(process.env.SAMPLES || "/tmp/samples", id, "recording.wav")) })));
    for (const [name, , start, near] of rows) {
      const row = p.locator(".several tbody tr", { has: p.locator(".name", { hasText: new RegExp(`^${name}$`) }) }), id = await row.locator("input[id^=clock]").getAttribute("id");
      await setStart(p, start, id.slice(5)); await row.locator("input[aria-label^=Place]").fill(near);
    }
    await p.click('#several-go:has-text("Search 3")'); await p.waitForFunction(() => /^.*3 of 3 searched/.test(document.querySelector("#several-say").textContent), null, { timeout: 900000 });
    await p.setViewportSize({ width: 1280, height: 880 }); await p.evaluate(() => document.activeElement.blur());
  },
  "report": async (p) => {
    await p.goto(`${U}#example-two-passes`); await p.click("#report");
    const [f] = await Promise.all([p.waitForEvent("download").then((d) => d.path()), p.click("#report-save:enabled")]);
    await p.setViewportSize({ width: 900, height: 619 }); await p.setContent(fs.readFileSync(f, "utf8"));
  },
};

const rings = [60, 105, 150, 195, 240].map((r, i) => `<circle cx="1010" cy="140" r="${r}" fill="none" stroke="#14508c" stroke-width="2.5" opacity="${0.5 - i * 0.09}"/>`).join("");
const curve = "M740 268 C 840 268, 930 272, 1010 312 S 1180 362, 1280 362";
const BANNER = `<style>
@font-face{font-family:B;font-weight:400;src:url(${U}vendor/barlow-latin-400-normal.woff2)}
@font-face{font-family:B;font-weight:600;src:url(${U}vendor/barlow-latin-600-normal.woff2)}
@font-face{font-family:C;src:url(${U}vendor/barlow-condensed-latin-600-normal.woff2)}
body{margin:0;width:1280px;height:420px;background:#e9f1f8;position:relative;overflow:hidden;color:#12263f}
svg{position:absolute;inset:0} div{position:absolute;left:72px}
</style><svg width="1280" height="420">
<path d="M640 420 C 760 330, 900 392, 1040 378 S 1210 340, 1280 352 V420Z" fill="#e6ecd2"/>
${rings}<path d="M780 172 C 880 158, 1120 128, 1280 84" fill="none" stroke="#14508c" stroke-width="4"/>
<path d="M1010 140 L 930 386" stroke="#b0124f" stroke-width="3" stroke-dasharray="9 8"/>
<path d="${curve}" fill="none" stroke="#b0124f" stroke-width="6" stroke-linecap="round"/>
<circle cx="930" cy="388" r="15" fill="#fff" stroke="#b0124f" stroke-width="5"/><circle cx="930" cy="388" r="5" fill="#b0124f"/>
<g transform="translate(1010 140) rotate(82) scale(1.9)" fill="#12263f"><path d="M0-24C3-24 4-20 4-14V-8L30-5V2L4 3 2 17 11 20V24L0 23-11 24V20L-2 17-4 3-30 2V-5L-4-8V-14C-4-20-3-24 0-24Z"/></g>
</svg><div style="top:92px;font:92px/1 C">DopplerPin</div>
<div style="top:214px;font:600 38px/1.2 B;color:#b0124f">Where was this recorded?</div>
<div style="top:274px;font:400 29px/1.38 B;color:#3d4d66">The planes you can hear in it<br>give the place away.</div>`;

(async () => {
  if (ONLY && ONLY !== "banner" && !Object.hasOwn(SHOTS, ONLY)) { console.error(`There is no picture "${ONLY}". The pictures are: banner, ${Object.keys(SHOTS).join(", ")}.`); process.exit(2); }
  const b = await chromium.launch({ args: ["--use-gl=angle", "--use-angle=swiftshader", "--ignore-gpu-blocklist", "--enable-unsafe-swiftshader"] });
  const page = (width, height, deviceScaleFactor) => b.newPage({ viewport: { width, height }, deviceScaleFactor, colorScheme: "light", timezoneId: "America/New_York" });
  if (!ONLY || ONLY === "banner") {
    const p = await page(1280, 420, 2);
    await p.goto(U); await p.setContent(BANNER); await p.evaluate(() => document.fonts.ready); await wait(p, 1);
    await p.screenshot({ path: `${OUT}/banner.png` }); await p.close();
  }
  await Promise.all(Object.entries(SHOTS).filter(([k]) => !ONLY || k === ONLY).map(async ([name, go]) => {
    const p = await page(1280, 800, 1.5); p.setDefaultTimeout(90000);
    await go(p); await wait(p, 15);
    await p.screenshot({ path: `${OUT}/${name}.jpg`, quality: 82 }); await p.close();
  }));
  await b.close();
})();
