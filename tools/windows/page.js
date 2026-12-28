// Opens a recording's page of the running app in Edge (Windows), Safari's engine (Mac) or Chrome (Linux) and fails unless it shows up. usage: node page.js <url> <file name> <screenshot>
const { chromium, webkit } = require("playwright-core");
const { existsSync } = require("fs");
const [url, name, shot] = process.argv.slice(2);
(async () => {
  const local = "/opt/pw-browsers/chromium"; // where a browser is installed for trying this by hand
  const linux = { args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"], ...(existsSync(local) ? { executablePath: local } : { channel: "chrome" }) }; // the map needs WebGL, without a graphics card
  const b = process.platform === "darwin" ? await webkit.launch() : await chromium.launch(process.platform === "win32" ? { channel: "msedge" } : linux);
  const p = await b.newPage({ viewport: { width: 1400, height: 900 } }), wrong = [];
  p.on("pageerror", (e) => wrong.push(e.message));
  const open = new Set(); // named when the page doesn't come up, to tell a slow browser from a server that doesn't answer
  p.on("request", (r) => open.add(r)).on("requestfinished", (r) => open.delete(r)).on("requestfailed", (r) => open.delete(r));
  try {
    await p.goto(url, { waitUntil: "commit", timeout: 60000 }); // the first start of a browser on a fresh machine can be slow
    await p.waitForFunction((n) => /^Engine .* ready$/.test(document.querySelector("#engine")?.textContent) && document.querySelector("#panel")?.innerText.includes(n) && document.querySelector(".maplibregl-canvas"), name, { timeout: 60000 });
  } catch (e) {
    console.log("Still loading:", [...open].map((r) => r.url()).join(" ") || "nothing");
    throw e;
  } finally {
    await p.screenshot({ path: shot }).catch(() => {});
    console.log((await p.innerText("#panel", { timeout: 5000 }).catch(() => "The page has no panel.")).slice(0, 600));
  }
  if (wrong.length) throw new Error(`the page reported: ${wrong.join("; ")}`);
  console.log("The page shows the engine, the recording and the map.");
  await b.close();
})().catch((e) => { console.error(e.message); process.exit(1); });
