// Opens a recording's page of the running app in Edge (Windows) or Safari's engine (Mac) and fails unless it shows up. usage: node page.js <url> <file name> <screenshot>
const { chromium, webkit } = require("playwright-core");
const [url, name, shot] = process.argv.slice(2);
(async () => {
  const b = process.platform === "darwin" ? await webkit.launch() : await chromium.launch(process.platform === "win32" ? { channel: "msedge" } : { executablePath: "/opt/pw-browsers/chromium" });
  const p = await b.newPage({ viewport: { width: 1400, height: 900 } }), wrong = [];
  p.on("pageerror", (e) => wrong.push(e.message));
  await p.goto(url);
  try {
    await p.waitForFunction((n) => /^Engine .* ready$/.test(document.querySelector("#engine")?.textContent) && document.querySelector("#panel")?.innerText.includes(n) && document.querySelector(".maplibregl-canvas"), name, { timeout: 60000 });
  } finally {
    await p.screenshot({ path: shot }).catch(() => {});
    console.log((await p.innerText("#panel", { timeout: 5000 }).catch(() => "The page has no panel.")).slice(0, 600));
  }
  if (wrong.length) throw new Error(`the page reported: ${wrong.join("; ")}`);
  console.log("The page shows the engine, the recording and the map.");
  await b.close();
})().catch((e) => { console.error(e.message); process.exit(1); });
