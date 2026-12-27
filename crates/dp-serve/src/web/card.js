// A result as one picture to pass on: the verdict in the page's own words, how sure it is, the map with its region, and the sound. Made here, sent nowhere.
import { h, toast } from "./dom.js";
import { answer, CLAIM, claimFit } from "./result.js";
import { pins, sound } from "./report.js";
import { confidenceText, metresText, areaText, coordText, sentence, NOISY } from "./explain.js";
import { dayFirst } from "./when.js";

const W = 1080, PAD = 48, MAP = [W - 2 * PAD, 540], SOUND = [W - 2 * PAD, 374], SCALE = 1.5;
const INK = "#12263f", MAGENTA = "#b0124f", GREY = "#55637a", FONT = "Barlow, system-ui, sans-serif";

/** The words of the card, [style, text] each. Only status "found" gives a place, a time or a plane. */
export function lines(c) {
  const { result: r, job, title } = c, at = answer(r), second = at && r.posterior?.modes?.[1], all = r.posterior?.area_km2, claim = r.claim && claimFit(r);
  const reason = (r.reasons?.length ? r.reasons : [{ message: r.message }]).find((x) => x.message);
  // The engine may name the place that was searched, which says too much without an answer.
  const unnamed = (text) => (r.area?.label ? text.replaceAll(r.area.label, "the place searched") : text);
  const planes = (r.aircraft || []).filter((a) => a.icao24).map((a) => [a.registration || a.icao24.toUpperCase(), a.type_code && `(${a.type_code})`].filter(Boolean).join(" "));
  return [
    !job && ["small", "This is a sample that comes with DopplerPin, not someone's recording."],
    ["title", at ? `Recorded near ${coordText(at[1], at[0])}` : "Can't tell where this was recorded"],
    ["small", title],
    ...(at ? [
      second?.probability >= 0.3 && ["strong", `Or near ${coordText(second.lat, second.lon)}, ${metresText(second.distance_km * 1000)} ${second.direction}. The two fit about as well as each other.`],
      ["strong", `Confidence: ${r.confidence?.level || "not rated"}`], ["text", confidenceText(r.confidence)],
      ["text", all != null ? `The outlined region covers ${areaText(all)}. It should hold the true spot 9 times in 10.` : "This search gives no region, so it can't say how far off the spot may be."],
      r.clock?.start_utc && ["text", `Recording started ${dayFirst(r.clock.start_utc)}`],
      planes.length > 0 && ["text", `Heard: ${planes.slice(0, 4).join(", ")}${planes.length > 4 ? ` and ${planes.length - 4} more` : ""}`],
    ] : [reason && ["text", sentence(unnamed(reason.message))], ["text", "The evidence isn't strong enough, so no location is given. This says nothing for or against any place."]]),
    // The claimed place itself isn't named: on a card that can't tell, it would look like an answer.
    claim && ["strong", `${CLAIM[claim]}.`],
    r.noisy && ["text", `This recording is noisy. ${NOISY}`],
  ].filter((l) => l && l[1]);
}

const STYLE = { title: [600, 44, 52, INK], strong: [600, 26, 34, INK], text: [400, 25, 33, INK], small: [400, 22, 30, GREY], tiny: [400, 18, 25, GREY] };

/** Breaks a text into rows that fit. A word longer than a row, such as a file name, is cut where the row ends. */
export function wrap(text, fits) {
  const rows = []; let row = "";
  for (let word of text.split(/\s+/)) {
    if (fits(row ? `${row} ${word}` : word)) { row = row ? `${row} ${word}` : word; continue; }
    if (row) rows.push(row);
    while (!fits(word) && word.length > 1) { let n = word.length - 1; while (n > 1 && !fits(word.slice(0, n))) n--; rows.push(word.slice(0, n)); word = word.slice(n); }
    row = word;
  }
  return row ? [...rows, row] : rows;
}

const load = (url) => new Promise((done, fail) => { const i = new Image(); i.onload = () => done(i); i.onerror = () => fail(new Error("a part of the picture couldn't be drawn")); i.src = url; });

/** The card as a canvas. `spec` is the picture of the sound and `pic` the map, {url, missing}, either of them null when there is none. */
export async function draw(c, { spec, pic, credit }) {
  await Promise.all([document.fonts.load(`400 25px ${FONT}`), document.fonts.load(`600 25px ${FONT}`)]).catch(() => {});
  const { result: r, events = [] } = c, at = answer(r), dur = r.duration_s || spec?.t1 || 0, heard = dur > 0 && (spec || events.some((e) => e.curve));
  const graph = heard && sound(spec, events, dur, !!at);
  if (graph) { graph.setAttribute("width", SOUND[0] * SCALE); graph.setAttribute("height", SOUND[1] * SCALE); }
  // A card without its map or its sound still says what was found.
  const tried = (p) => p.catch((e) => { console.warn("card:", e.message); return null; });
  const [map, wave] = await Promise.all([at && pic ? tried(load(pic.url)) : null, graph ? tried(load(`data:image/svg+xml;charset=utf-8,${encodeURIComponent(new XMLSerializer().serializeToString(graph))}`)) : null]);
  const out = h("canvas"), g = out.getContext("2d"), font = (s) => { g.font = `${STYLE[s][0]} ${STYLE[s][1]}px ${FONT}`; };
  const parts = [], put = (style, text) => { font(style); for (const row of wrap(text, (t) => g.measureText(t).width <= W - 2 * PAD)) parts.push({ style, row, high: STYLE[style][2] }); }, gap = (high) => parts.push({ high });
  put("small", "DopplerPin"); gap(6);
  for (const [style, text] of lines(c)) { put(style, text); gap(8); }
  if (map) { gap(12); parts.push({ image: map, size: MAP, high: MAP[1] }); gap(10); put("tiny", `The darker the shading, the better a spot fits.${r.posterior?.area_km2 != null ? " The dashed red line is the region." : ""} Blue lines are the matched flights.${pic.missing ? " Part of the background map couldn't be loaded." : ""}`); }
  else if (at) { gap(8); put("small", "The map couldn't be drawn on the computer that made this card."); }
  if (wave) { gap(16); parts.push({ image: wave, size: SOUND, high: SOUND[1] }); gap(10); put("tiny", `The sound, with pitch going up and time going right.${events.some((e) => e.curve) ? " Dots are the pitch traced from it." : ""}${at && events.some((e) => e.matched && e.curve?.fit) ? " The red line is the pitch of the matched flight at this spot." : ""}`); }
  gap(14); put("tiny", `${at ? "Found by matching the falling pitch of passing aircraft with public flight logs. It rests on the start time given and can be wrong." : "Aircraft fall in pitch as they pass. This is matched with public flight logs."} ${map ? credit : "DopplerPin. Flights: adsb.lol (ODbL)"}.`);
  const H = parts.reduce((a, p) => a + p.high, 2 * PAD);
  out.width = W * SCALE; out.height = Math.round(H * SCALE); g.scale(SCALE, SCALE);
  g.fillStyle = "#fff"; g.fillRect(0, 0, W, H); g.fillStyle = at ? MAGENTA : GREY; g.fillRect(0, 0, W, 12); g.textBaseline = "middle";
  let y = PAD;
  for (const p of parts) {
    if (p.image) { g.drawImage(p.image, PAD, y, ...p.size); g.strokeStyle = "#c9d3df"; g.strokeRect(PAD, y, ...p.size); }
    else if (p.row) { font(p.style); g.fillStyle = STYLE[p.style][3]; g.fillText(p.row, PAD, y + p.high / 2); }
    y += p.high;
  }
  return out;
}

/** Shows the card before it is saved, and says what it gives away. */
export function offerCard(c, { spec, map, credit }) {
  const found = !!answer(c.result), stem = c.title.replace(/\.[^.]+$/, "") || "recording"; const left = new AbortController(); let url = null;
  const say = h("p", { role: "status" }, "Making the picture…"), shown = h("img", { id: "card-shown", alt: "The result as a picture", hidden: true });
  const keep = h("button", { type: "button", id: "card-save", className: "primary", onclick: () => { h("a", { href: url, download: `${stem}-result.png` }).click(); toast("Picture saved"); } }, "Save it"); keep.disabled = true;
  const d = h("dialog", { id: "card-offer", onclose: () => { left.abort(); d.remove(); if (url) setTimeout(() => URL.revokeObjectURL(url), 60000); } }, h("h2", {}, "Save a picture of the result"),
    c.job && h("p", { className: "note" }, found ? "Before you share it: it shows exactly where and when this was recorded, to anyone who gets it. If that is your home, think twice." : "Before you share it: it gives no location, and leaves out the time and area that were searched. It does show the file's name."),
    shown, say, h("p", { className: "row" }, keep, h("button", { type: "button", onclick: () => d.close() }, "Close")));
  document.body.append(d); d.showModal();
  (async () => {
    const without = (e) => { console.warn("card:", e?.message); return null; };
    const pic = map ? await map(MAP, pins(c.result), left.signal).catch(without) : null; if (left.signal.aborted) return;
    const sheet = await draw(c, { spec: await Promise.resolve(spec).catch(without), pic, credit });
    const blob = await new Promise((done) => sheet.toBlob(done, "image/png")); if (!blob) throw new Error("the browser couldn't make it");
    if (left.signal.aborted) return;
    url = URL.createObjectURL(blob); shown.src = url; shown.hidden = false;
    say.textContent = "It was made on this computer and hasn't been sent anywhere."; keep.disabled = false; keep.focus();
  })().catch((e) => { console.warn("card:", e); say.textContent = `The picture couldn't be made: ${e.message}`; });
}
