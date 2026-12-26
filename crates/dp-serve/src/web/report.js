// A result as one page for someone without the app: no scripts and nothing fetched, so it opens anywhere and prints.
import { h, save, toast } from "./dom.js";
import { answer, chance, claimed, clockSection, facts, noise, spots, FROM } from "./result.js";
import { searched } from "./possible.js";
import { joint, recordings } from "./together.js";
import { ENGINE, confidenceText, metresText, areaText, coordText, sentence } from "./explain.js";
import { band, clock, tint, NICE } from "./timeline.js";
import { dayFirst, stamp } from "./when.js";

const MAP = [1000, 560], INK = "#12263f", BLUE = "#14508c", MAGENTA = "#b0124f", GREY = "#55637a";
const CSS = `
:root { color-scheme: light; } *, ::before, ::after { box-sizing: border-box; }
body { margin: 0 auto; max-width: 820px; padding: 32px 24px; background: #fff; color: ${INK}; font: 16px/1.5 Barlow, system-ui, sans-serif; overflow-wrap: break-word; }
h1 { font-size: 30px; line-height: 1.15; margin: 4px 0 12px; } h2 { font-size: 19px; margin: 28px 0 6px; } p { margin: 0 0 8px; } a { color: ${BLUE}; } ul { margin: 0; padding-left: 20px; } li { margin-bottom: 4px; } .list { list-style: none; padding: 0; } .list li { margin-bottom: 10px; } .list strong, .list span { display: block; } .tag { font-style: normal; font-weight: 600; }
.top, .hint, figcaption, footer { color: ${GREY}; font-size: 14px; } .note { border-left: 4px solid ${MAGENTA}; padding: 6px 12px; background: #fbeff4; }
dl { display: grid; grid-template-columns: minmax(110px, 190px) 1fr; gap: 4px 16px; margin: 0; } dt { color: ${GREY}; } dd { margin: 0; min-width: 0; }
figure { margin: 20px 0; } figure img, figure svg { display: block; width: 100%; height: auto; border: 1px solid #c9d3df; } figcaption { margin-top: 6px; }
table { border-collapse: collapse; width: 100%; } th, td { text-align: left; padding: 5px 12px 5px 0; border-bottom: 1px solid #c9d3df; vertical-align: top; } th { color: ${GREY}; font-weight: 400; }
.bars { margin: 8px 0; } .bar { display: grid; grid-template-columns: 150px 1fr 70px; gap: 10px; align-items: center; font-size: 14px; min-height: 24px; } .bar i { display: block; height: 12px; background: #eef3f8; } .bar b { display: block; height: 100%; background: ${GREY}; } .bar.real b { background: ${MAGENTA}; } .bar em { font-style: normal; text-align: right; }
footer { border-top: 1px solid #c9d3df; margin-top: 32px; padding-top: 12px; }
@media print { @page { margin: 14mm; } body { padding: 0; max-width: none; font-size: 10pt; } h1 { font-size: 20pt; } h2 { font-size: 12.5pt; margin-top: 14px; } figure { margin: 10px 0; } dl { row-gap: 1px; } .top, .hint, figcaption, footer, .bar { font-size: 9pt; } .bar { min-height: 18px; } footer { margin-top: 14px; padding-top: 6px; } #sound, figure, table, .bars, .note, li { break-inside: avoid; } h2 { break-after: avoid; } * { print-color-adjust: exact; -webkit-print-color-adjust: exact; } }`;

/** Marks the answer and the other possible areas on the map picture. */
export function pins(r) {
  const at = answer(r);
  return (g, place) => {
    g.font = "600 15px Barlow, system-ui, sans-serif"; g.textBaseline = "middle"; g.lineJoin = "round";
    const ring = (x, y, size, color) => { g.beginPath(); g.arc(x, y, size, 0, 7); g.lineWidth = 7; g.strokeStyle = "#fff"; g.stroke(); g.lineWidth = 3; g.strokeStyle = color; g.stroke(); };
    const label = (text, x, y) => { g.lineWidth = 4; g.strokeStyle = "#fff"; g.strokeText(text, x, y); g.fillStyle = INK; g.fillText(text, x, y); };
    for (const m of (r.posterior?.modes || []).slice(1).filter((x) => x.probability > 0.03)) { const [x, y] = place([m.lon, m.lat]); ring(x, y, 9, MAGENTA); label(m.mirror ? "Mirror spot" : "Also possible", x + 16, y); }
    const [x, y] = place(at); ring(x, y, 17, MAGENTA); g.beginPath(); g.arc(x, y, 6, 0, 7); g.fillStyle = MAGENTA; g.fill(); label("Recorded here", x + 26, y);
  };
}

function svg(tag, props, ...kids) {
  const e = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [k, v] of Object.entries(props)) e.setAttribute(k, v);
  e.append(...kids); return e;
}

/** The picture of the sound with the traced pitch as dots and, for an answer, what the flight should have sounded like as a line. */
export function sound(spec, events, dur, found) {
  const W = 1000, H = 380, L = 64, B = 30, h_ = H - B, [lo, hi] = band(spec, events, true), X = (t) => L + t / dur * (W - L), Y = (f) => h_ * (1 - Math.log(f / lo) / Math.log(hi / lo));
  const out = svg("svg", { viewBox: `0 0 ${W} ${H}`, role: "img", "aria-label": "Pitch over time", "font-size": 15, "font-family": "Barlow, system-ui, sans-serif", fill: INK });
  if (spec) {
    const cv = h("canvas", { width: Math.min(1600, spec.w), height: 640 }), g = cv.getContext("2d"), S = Math.log(spec.hi / spec.lo), top = Math.log(spec.hi / hi) / S * spec.h, bottom = Math.log(spec.hi / lo) / S * spec.h;
    g.imageSmoothingQuality = "high"; g.drawImage(tint(spec, "#f4f7fb", "#0b2f57"), 0, top, spec.w, bottom - top, 0, 0, cv.width, cv.height);
    out.append(svg("image", { href: cv.toDataURL("image/jpeg", 0.85), x: X(spec.t0), y: 0, width: X(Math.min(dur, spec.t1)) - X(spec.t0), height: h_, preserveAspectRatio: "none" }));
  }
  const inside = ([t, f]) => t >= 0 && t <= dur && f >= lo && f <= hi, path = (pts) => pts.filter(inside).map(([t, f], i) => `${i ? "L" : "M"}${X(t).toFixed(1)} ${Y(f).toFixed(1)}`).join("");
  for (const { curve: c, matched } of events) if (c) {
    if (found && matched && c.fit) for (const [color, width] of [["#fff", 6], [MAGENTA, 3]]) out.append(svg("path", { d: path(c.fit), fill: "none", stroke: color, "stroke-width": width }));
    const each = Math.ceil((c.ridge?.length || 0) / 90);
    for (const p of (c.ridge || []).filter((q, i) => i % each === 0 && inside(q))) out.append(svg("circle", { cx: X(p[0]).toFixed(1), cy: Y(p[1]).toFixed(1), r: 3, fill: "#fff", stroke: BLUE, "stroke-width": 1.5 }));
  }
  const text = (s, x, y, anchor) => out.append(svg("text", { x, y, "text-anchor": anchor, "dominant-baseline": "middle" }, s));
  const step = NICE.find((n) => dur / n <= 10) || 7200;
  for (let t = 0; t <= dur; t += step) text(clock(t), X(t), H - B / 2, t + step > dur && X(t) > W - 20 ? "end" : "middle");
  for (let i = 0; i < 4; i++) { const f = lo * (hi / lo) ** ((i + 0.5) / 4); text(`${Math.round(f)} Hz`, L - 8, Y(f), "end"); }
  return out;
}

/** What someone who only has the page needs to know before leaning on it. */
function limits(r, job) {
  const rivals = (r.possible || []).length - 1;
  return h("section", {}, h("h2", {}, "What to keep in mind"), h("ul", {}, [
    r.posterior?.side_resolved === false && !joint(r) && !spots(r, {}) && "Only one straight pass was matched, and a plane sounds the same from both sides of its path. The mirror spot on the other side stays possible.",
    rivals > 0 && `${rivals === 1 ? "One other flight fits" : `${rivals} other flights fit`} about as well as this one.`,
    r.days ? "The time isn't known beforehand here: it was searched for, together with the place." : r.clock_check?.corrected || r.clock_check?.pinned ? null : "It rests on the start time given for the recording. With a wrong one the place can be wrong too.",
    "It only knows aircraft in the flight log. One that is missing there can't be found or ruled out.",
    r.posterior?.area_km2 == null ? "This search gives no region, so it can't say how far off the spot may be." : "The region is meant to hold the true spot 9 times in 10, so 1 time in 10 it doesn't.",
    "It says what the sound fits. It can't tell whether the file was edited, or who made it.",
    FROM[r.passes_from], job?.attempt > 1 && `This was search ${job.attempt} of the recording. Each new try is another chance to match by luck, so trust it less than a first answer.`,
  ].filter(Boolean).map((t) => h("li", {}, t))));
}

function planes(r) {
  if (!r.aircraft?.length) return null;
  const row = (tag, cells) => h("tr", {}, cells.map((c) => h(tag, {}, c)));
  return h("section", {}, h("h2", {}, "Aircraft heard"), h("table", {}, h("thead", {}, row("th", ["Aircraft", "Kind", "Closest, in the recording", "Closest, on the clock"])), h("tbody", {}, r.aircraft.map((a) => row("td", a.icao24
    ? [a.registration || a.icao24.toUpperCase(), [a.type_code, ENGINE[a.engine] || a.engine].filter(Boolean).join(", "), clock(a.t_audio_s), dayFirst(a.cpa_utc)]
    : [`Pass ${a.event}`, "Matches no logged flight, not used as evidence", clock(a.t_audio_s), ""])))));
}

/** Engine text without the place that was searched, for a report that gives none. */
const unnamed = (text, r) => (r.area?.label ? text.replaceAll(r.area.label, "the place searched") : text);

/** The page as text. `c` is the result on show; `pic` is {url, missing} or null. Only status "found" gives a place. */
export function page(c, { spec, pic, credit }) {
  const { result: r, job, title } = c, at = answer(r), dur = r.duration_s || spec?.t1 || 0, events = c.events || [], second = at && r.posterior?.modes?.[1], even = second?.probability >= 0.3 && second, off = r.clock?.offset_from_given_s;
  const name = at ? "Where a recording was made" : "A recording that couldn't be placed", all = r.posterior?.area_km2, reasons = r.reasons?.length ? r.reasons : [{ message: r.message }];
  const body = h("body", {},
    h("p", { className: "top" }, `DopplerPin report, ${stamp(Date.now())}`), !job && h("p", { className: "note" }, "This is a sample that comes with DopplerPin, not someone's recording."),
    at ? h("h1", {}, `Recorded near ${coordText(at[1], at[0])}`) : h("h1", {}, "Can't tell where this was recorded"),
    h("p", {}, "Recording: ", h("strong", {}, title)),
    noise(r),
    at ? [
      even && h("p", { className: "note" }, `Or near ${coordText(even.lat, even.lon)}, ${metresText(even.distance_km * 1000)} ${even.direction}. The two fit about as well as each other: ${Math.round(r.posterior.modes[0].probability * 100)}% here, ${Math.round(even.probability * 100)}% there.`),
      h("dl", {}, h("dt", {}, "Confidence"), h("dd", {}, h("strong", {}, r.confidence?.level || "not rated"), ". ", confidenceText(r.confidence)),
        all != null && [h("dt", {}, "Region"), h("dd", {}, `${areaText(all)}, outlined on the map. It should hold the true spot 9 times in 10.`)],
        r.clock?.start_utc && [h("dt", {}, "Recording started"), h("dd", {}, dayFirst(r.clock.start_utc))],
        h("dt", {}, "On a map"), h("dd", {}, h("a", { href: `https://www.openstreetmap.org/?mlat=${at[1]}&mlon=${at[0]}#map=15/${at[1]}/${at[0]}` }, "Open in OpenStreetMap"))),
      pic ? h("figure", {}, h("img", { src: pic.url, alt: "Map of the spot, the region around it and the flights", width: MAP[0], height: MAP[1] }),
        h("figcaption", {}, `The darker the shading, the better a spot fits.${all != null ? " The dashed red line is the region." : ""} Blue lines are the matched flights, grey ones other flights, and the dashed blue line is the area searched.${pic.missing ? " Part of the background map couldn't be loaded." : ""} ${credit}.`))
        : h("p", { className: "hint" }, "The map couldn't be drawn on the computer that made this report."),
    ] : [reasons.filter((x) => x.message).map((x) => h("p", {}, sentence(unnamed(x.message, r)))), r.possible?.length > 0 && h("p", {}, `${r.possible.length === 1 ? "One flight could" : `${r.possible.length} flights could`} fit, but none is confirmed.`), h("p", {}, "The evidence isn't strong enough, so no location is given. This says nothing for or against any place.")],
    claimed(r, {}), recordings(r, job, !at),
    planes(at ? r : {}),
    dur > 0 && (spec || events.some((e) => e.curve)) && h("section", { id: "sound" }, h("h2", {}, "The sound"),
      h("p", {}, "An engine sounds higher while it comes closer and lower once it has passed. How far and how fast the pitch falls depends on where you stand."),
      h("figure", {}, sound(spec, events, dur, !!at), h("figcaption", {}, `Darker is louder.${events.some((e) => e.curve) ? " Dots are the pitch traced from the sound." : ""}${at ? ` The red line is the pitch of the matched flight, fitted at the spot found.${events.some((e) => e.matched && e.curve?.follows_flight) ? " The fit lets the engine's own note drift a little." : ""}` : ""}`))),
    at && [spots(r, {}), !r.days && clockSection(r.clock_check, off), h("section", {}, h("h2", {}, "Could it be luck?"), chance(r)), limits(r, job)],
    searched(r.days),
    h("section", {}, h("h2", {}, "How it was searched"), facts(r, !at)),
    h("footer", {}, h("p", {}, "Made with DopplerPin, which finds where a recording was made by matching the falling pitch of passing aircraft with public flight logs. Dates are day/month/year. Flight data: ", h("a", { href: "https://adsb.lol" }, "adsb.lol"), " (ODbL).")));
  // Nothing on paper can be pressed: bars stay as pictures, the rest goes.
  for (const b of body.querySelectorAll("button")) if (b.classList.contains("bar")) b.replaceWith(h("div", { className: b.className }, ...b.childNodes)); else b.remove();
  for (const a of body.querySelectorAll('a[href^="#"]')) a.replaceWith(h("div", {}, ...a.childNodes)); // the way to another result in the app
  const doc = document.implementation.createHTMLDocument(`${name}, ${title}`), meta = (p) => { const m = doc.createElement("meta"); for (const [k, v] of Object.entries(p)) m.setAttribute(k, v); return m; };
  doc.documentElement.lang = "en";
  doc.head.prepend(meta({ charset: "utf-8" }), meta({ name: "viewport", content: "width=device-width, initial-scale=1" }), meta({ "http-equiv": "Content-Security-Policy", content: "default-src 'none'; img-src data:; style-src 'unsafe-inline'" }));
  const style = doc.createElement("style"); style.textContent = CSS; doc.head.append(style);
  doc.body.replaceWith(doc.adoptNode(body));
  return `<!doctype html>\n${doc.documentElement.outerHTML}\n`;
}

/** Says what a report gives away, makes it, and hands it over. */
export function offer(c, { spec, map, credit }) {
  const found = !!answer(c.result), stem = c.title.replace(/\.[^.]+$/, "") || "recording"; const left = new AbortController(); let html = null, url = null;
  const say = h("p", { role: "status" }, "Making the report…"), ready = (e) => { e.disabled = true; return e; };
  const keep = ready(h("button", { type: "button", id: "report-save", className: "primary", onclick: () => { save(`${stem}-report.html`, html, "text/html"); toast("Report saved"); } }, "Save it"));
  const look = ready(h("button", { type: "button", id: "report-open", onclick: () => { url ??= URL.createObjectURL(new Blob([html], { type: "text/html" })); window.open(url, "_blank", "noopener"); } }, "Open it to print"));
  const d = h("dialog", { id: "report-offer", onclose: () => { left.abort(); d.remove(); if (url) setTimeout(() => URL.revokeObjectURL(url), 60000); } }, h("h2", {}, "Save a report"),
    h("p", {}, "One page that opens in any browser, without DopplerPin or the internet. To get a PDF, open it and print to a file."),
    c.job && h("p", { className: "note" }, found ? "Before you share it: it shows where and when this was recorded, to anyone who gets it." : `Before you share it: it gives no location and doesn't name the place you searched${c.result.claim ? ", apart from the claimed one" : ""}. It can show when the recording was made, and the file's name.`),
    c.job && h("p", { className: "hint" }, `The recording itself isn't in it${c.truth ? ", nor is the true spot you gave" : ""}.`),
    say, h("p", { className: "row" }, keep, look, h("button", { type: "button", onclick: () => d.close() }, "Close")));
  document.body.append(d); d.showModal();
  (async () => {
    const picture = map ? map(MAP, pins(c.result), left.signal) : null, pic = await picture;
    if (left.signal.aborted) return;
    html = page(c, { spec: await spec, pic, credit });
    say.textContent = "Ready."; keep.disabled = look.disabled = false; keep.focus();
  })().catch((e) => { console.warn("report:", e); say.textContent = `The report couldn't be made: ${e.message}`; });
}
