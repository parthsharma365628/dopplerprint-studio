// The panel for one finished recording. Only status "found" is ever shown as an answer.
import { h, copy, save } from "./dom.js";
import { dayFirst } from "./when.js";
import { clock } from "./timeline.js";
import { truthText } from "./record.js";
import { tabsOf, tabBar, values, searched } from "./possible.js";
import { joint, recordings } from "./together.js";
import { STATUS, TIPS, NOISY, failedTip, ENGINE, confidenceText, metresText, areaText, coordText, sentence, secondsText } from "./explain.js";

const osm = (lat, lon) => `https://www.openstreetmap.org/?mlat=${lat}&mlon=${lon}#map=15/${lat}/${lon}`;
const link = (href, text) => h("a", { href, target: "_blank", rel: "noopener" }, text);

/** Where to draw the answer: the probability-weighted centre when there is one, else the peak. */
export function answer(r) {
  if (r?.status !== "found" || !r.location) return null;
  const p = r.posterior?.answer || r.location;
  return [p.lon, p.lat];
}
/** The verdict on a result that is no answer, and what it means for someone who only sees a picture or page of it: never where the area is. */
export const unplaced = (r) => (narrowed(r) ? ["Can't tell the exact spot, only the area", "The match is better than luck would give, but spots far apart fit, so no location is given. Where the area lies is left out here."]
  : ["Can't tell where this was recorded", "The evidence isn't strong enough, so no location is given. This says nothing for or against any place."]);
/** What could still tell spots far apart from each other, leaving out what this search already had. */
const apart = (r) => ["Places more than a kilometre apart fit this sound about as well.",
  !(r.start?.hi - r.start?.lo <= 20) && "If you know the start time to within 10 seconds, search again with that.",
  new Set((r.aircraft || []).map((a) => a.icao24).filter(Boolean)).size < 2 && "A longer recording with a second plane in it helps.",
  r.recordings?.length ? "A further recording from the same spot, with other planes than these have, can be added to them." : "Another recording from the same spot can be searched together with this one."].filter(Boolean).join(" ");
/** Whether the match beat chance and only the exact spot is open: an area to show, with a guess in it, but never an answer. */
export const narrowed = (r) => r?.status === "inconclusive" && r.reasons?.length === 1 && r.reasons[0].code === "far_spots" && !!r.posterior?.answer;
/** The best spot of a result that isn't an answer. Older engines leave it in `location`. */
export const guess = (r) => (r && r.status !== "found" ? (narrowed(r) && r.posterior.answer) || r.rejected || r.location || null : null);

export function chance(r) {
  const d = r.decoy, scores = (d?.scores || []).filter((x) => x != null), check = (r.checks || []).find((c) => c.name === "chance");
  if (!d) return h("p", {}, "No flight data from other times was on this computer, so luck couldn't be ruled out by comparison.");
  const n = d.compared ?? d.scores.length, best = r.location?.score ?? r.rejected?.score ?? null;
  const top = Math.max(best ?? 0, ...scores, 1), beaten = d.beaten_by ?? scores.filter((s) => best !== null && s >= best).length;
  const bar = (label, v, cls) => h("div", { className: `bar ${cls}` }, h("span", {}, label), h("i", {}, h("b", { style: { width: `${v == null ? 0 : Math.max(1, v / top * 100)}%` } })), h("em", {}, v == null ? "no match" : Math.round(v)));
  const shown = d.scores.map((s, i) => [d.shifts_s[i], s]).sort((a, b) => (b[1] ?? -1) - (a[1] ?? -1)).slice(0, 5);
  return [
    h("p", {}, `The same recording was tested against flights from ${n} other time${n === 1 ? "" : "s"}, which can't be right. ${beaten ? `${beaten} of them fitted at least as well, so this could be luck.` : "None fitted as well as the real time."}`,
      !beaten && check?.value != null ? ` A match this good would turn up by luck about ${Math.max(1, Math.round(check.value * 100))}% of the time.` : ""),
    h("div", { className: "bars" }, best !== null && bar("Real time", best, "real"), shown.map(([s, v]) => bar(`${secondsText(s)} ${s < 0 ? "earlier" : "later"}`, v, "decoy"))),
    h("p", { className: "hint" }, "Bars show the match score. Longer is a better fit."),
  ];
}

/** Reason codes; for an engine that gives none, what the numbers can tell. */
function codes(r) {
  if (r?.reasons?.length) return r.reasons.map((x) => x.code);
  if (r?.events_found === 0) return ["no_passes"];
  if (r?.tracks_considered === 0) return ["no_flights"];
  return guess(r || {}) ? [r.decoy ? "chance_match" : "weak_fit"] : ["no_match", "unknown_aircraft"];
}

function aircraft(r, on) {
  if (!r.aircraft?.length) return null;
  return h("section", {}, h("h2", {}, "Aircraft heard"), h("ul", { className: "list" }, r.aircraft.map((a) => {
    const known = !!a.icao24;
    return h("li", {}, h("button", { type: "button", onclick: () => on.seek(a.t_audio_s) },
      h("strong", {}, known ? a.registration || a.icao24.toUpperCase() : `Pass ${a.event}`),
      h("span", {}, known ? `${a.type_code || "Aircraft"}, ${ENGINE[a.engine] || a.engine}. Closest at ${clock(a.t_audio_s)}.` : `Heard at ${clock(a.t_audio_s)}, but it matches no logged flight. Not used as evidence.`)));
  })), h("p", { className: "hint" }, "Choose one to jump to the moment it was closest."));
}

const areas = (modes, first, on) => h("div", { className: "bars" }, modes.map((m, i) => h("button", { type: "button", className: `bar ${i ? "decoy" : "real"}`, onclick: () => on.go([m.lon, m.lat]) },
  h("span", {}, i ? `${metresText(m.distance_km * 1000)} ${m.direction}${m.mirror ? ", mirror" : ""}` : first), h("i", {}, h("b", { style: { width: `${m.probability * 100}%` } })), h("em", {}, `${Math.round(m.probability * 100)}%`))));

export function spots(r, on) {
  const modes = r.posterior?.modes || [];
  if (modes.length < 2 || modes[0].probability > 0.97) return null;
  return h("section", {}, h("h2", {}, "Possible areas"),
    r.posterior.side_resolved === false && h("p", {}, joint(r) ? "The planes in these recordings flew along much the same line, so there is still a mirror spot on its other side. A recording of a plane crossing that line would settle it." : "Only one straight pass was matched. A plane sounds the same from equal distances on either side of its path, so there is a mirror spot. A second aircraft, or a turn, would settle it."),
    areas(modes, "Best spot", on));
}

/** The area of a match whose exact spot is open. The counts are measured: docs/research/far_spots_2026-12-27.md. */
function area(r, on) {
  // Measured for one recording near a known place on one day, with a calibrated region. Anything else gets no figure.
  const tested = r.area && !r.days && !r.recordings?.length && r.posterior.calibrated !== false;
  const g = guess(r), modes = r.posterior.modes || [];
  return h("section", { id: "narrowed" }, h("h2", {}, "The area it narrows down to"),
    h("p", {}, `The outlined region on the map covers ${areaText(r.posterior.area_km2)}. ${tested ? "In tests with a right start time it held the true spot 21 times in 23." : "Searches like this one weren't tested, so it may hold the true spot less often than it says."} With a wrong start time it is wrong too.`),
    h("p", {}, h("strong", {}, "Best guess, not confirmed: "), h("span", { className: "coords" }, coordText(g.lat, g.lon)), `. It is the grey question mark.${tested ? " In the same tests it was within a kilometre 7 times in 23." : ""} `,
      h("button", { type: "button", className: "plain", onclick: () => on.go([g.lon, g.lat]) }, "Show it")),
    modes.length > 1 && [areas(modes, "Around the guess", on), h("p", { className: "hint" }, "How the parts of the area compare with each other.")]);
}

/** What a can't-tell search looked at: its best candidate if it had one, or how far it got. */
function considered(r, on) {
  const g = guess(r), modes = r.posterior?.modes || [], n = (k, one, many = `${one}s`) => `${k.toLocaleString()} ${k === 1 ? one : many}`;
  if (!g && r.events_found == null) return null;
  return h("details", { id: "considered", ontoggle: (e) => on.considered(e.target.open) }, h("summary", {}, "What it considered"),
    g ? [h("p", {}, "The best candidate was turned down, so don't treat it as the location. Opening this shows it on the map as a grey question mark, with the areas that came closest."),
      h("p", {}, `Turned down: ${coordText(g.lat, g.lon)}.`),
      modes.length > 1 && [areas(modes, "Turned down", on), h("p", { className: "hint" }, "How the areas compare with each other. All of them could be wrong.")],
      r.decoy && chance(r)]
      : h("p", {}, r.events_found === 0 ? "No aircraft was heard, so no spot was tested."
        : `It heard ${n(r.events_found, "possible aircraft pass", "possible aircraft passes")} and compared ${r.events_found === 1 ? "it" : "them"} with ${n(r.tracks_considered, "logged flight")}${r.cells_scored ? `, testing ${n(r.cells_scored, "spot")}` : ""}. No spot fitted well enough to become a candidate, so there is nothing to show on the map.`));
}

/** What the recording gives away about where it was made, for someone about to post it. Never repeats the place itself. */
function sharing(r) {
  const heard = r.events_found, found = r.status === "found", all = r.posterior?.area_km2;
  const say = found ? `This recording gives its place away. Anyone who knows or guesses roughly when it was made could narrow it to ${all != null ? `about ${areaText(all)}` : "one spot"}, as this search did.`
    : narrowed(r) ? `This recording gives an area away. Anyone who knows or guesses roughly when it was made could narrow it to about ${areaText(all)}, as this search did, and a better start time could give the spot.`
    : heard ? "Aircraft can be heard, but this search couldn't tell the place. That doesn't make it safe to post: a better start time, a rough place or another tool could still find it."
      : "No aircraft was heard, so this method has nothing to go on. Faint ones can be missed, and other sounds, the picture or the file itself may still tell the place.";
  return h("details", { id: "sharing" }, h("summary", {}, "Before you share this recording"), h("p", {}, say), heard > 0 && [
    h("p", {}, "If the place should stay private:"),
    h("ul", { className: "plain" }, ["Post it without its sound, or cut out every stretch with an aircraft. Then search the new file here to check.", "Leave out the date and time. A search needs those most.",
      "Don't count on waiting. Flight logs are public and old ones stay available.", "Remove the details saved in the file. Phones often store the time, and sometimes the place."].map((t) => h("li", {}, t)))]);
}

function kml(name, r) {
  const esc = (s) => s.replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" }[c]));
  const [lon, lat] = answer(r);
  return `<?xml version="1.0" encoding="UTF-8"?>\n<kml xmlns="http://www.opengis.net/kml/2.2"><Placemark><name>${esc(name)}</name><description>DopplerPin, confidence ${esc(r.confidence?.level || "unknown")}</description><Point><coordinates>${lon},${lat},0</coordinates></Point></Placemark></kml>`;
}

/** What the engine says about the claimed place. Only a trusted answer can speak for or against one. */
export const CLAIM = { consistent: "The claimed place fits", does_not_fit: "The claimed place doesn't fit", cant_tell: "Can't tell if the claimed place is right" };
export const claimFit = (r) => (r.status === "found" && CLAIM[r.claim?.fit] ? r.claim.fit : "cant_tell");
export function claimed(r, on) {
  const c = r?.claim;
  if (!c) return null;
  const fit = claimFit(r);
  return h("section", { id: "claim-result", className: fit }, h("h2", {}, CLAIM[fit]), h("p", {}, c.message),
    h("p", { className: "hint" }, `Claimed: ${c.place.label || coordText(c.place.lat, c.place.lon)}${c.bbox ? "" : `, taken as exact to ${metresText(c.place.radius_km * 1000)}`}. This is about the start time you gave too: with a wrong one, a true claim can look wrong. `,
      h("button", { type: "button", className: "plain", onclick: () => on.go([c.place.lon, c.place.lat]) }, "Show it on the map")));
}

/** How the search was made, as a list. `bare` leaves out what names a place or a person's own files. */
export function facts(r, bare = false) {
  const row = (k, v) => v && [h("dt", {}, k), h("dd", {}, v)];
  if (r.events_found == null) return null;
  return h("dl", {},
    row("Recording started", dayFirst(r.clock?.start_utc)), row("Searched around", r.area && `${bare ? "A place not named here" : r.area.label}, ${metresText(r.area.radius_km * 1000)} radius`),
    row("Passes heard", `${r.events_found}, ${r.events_used} used`), row("Flights compared", String(r.tracks_considered)), row("Spots tested", r.cells_scored?.toLocaleString()),
    row("Engine", r.engine && (r.engine === "geodoppler" ? "Geodoppler method" : "Standard")),
    row("Flight data", r.flights && `${r.flights.provider}, ${r.flights.mixed ? "every flight on some days, only flights near the place on others" : r.flights.source === "area" ? "only flights near the place" : "every flight that day"}${r.flights.no_track ? `. ${r.flights.no_track} aircraft that may have been near have no track in it, so they can't be found` : ""}`),
    row("Your flight logs", r.flight_logs?.length ? (bare ? String(r.flight_logs.length) : r.flight_logs.join(", ")) : null),
    row("Ground height", sentence(r.terrain)), row("Air", sentence(r.air)), row("Scored on", !bare && r.device && (/^cuda/.test(r.device) ? r.device.replace(/^cuda/, "NVIDIA graphics card") : "Processor")), row("Time taken", r.runtime_s ? secondsText(r.runtime_s) : null));
}

/** The other searches made of the same recording, newest first. `apart(a, b)` is the distance in metres between two [lng, lat]. */
export function others(job, jobs, apart) {
  const engine = (j) => j.form.engine || "standard";
  const mine = job.source || job.id, spot = (j) => (j.outcome?.status === "found" && j.outcome.summary?.best ? [j.outcome.summary.best.lon, j.outcome.summary.best.lat] : null);
  const rest = jobs.filter((j) => j.id !== job.id && (j.source || j.id) === mine).sort((a, b) => b.attempt - a.attempt), here = spot(job);
  if (!rest.length) return null;
  const at = [here, ...rest.map(spot)].filter(Boolean), far = at.some((a, i) => at.slice(i + 1).some((b) => apart(a, b) > 1000));
  const second = here && !far && rest.find((j) => spot(j) && engine(j) !== engine(job));
  return h("section", { id: "others" }, h("h2", {}, "Other searches of this recording"),
    far && h("p", { className: "note" }, "These searches put the recording in different places. At most one of them can be right."),
    second && h("p", { id: "second" }, `The ${METHOD[engine(second)]} engine found a spot ${metresText(apart(here, spot(second)))} from this one. Two separate methods that agree are better evidence than one, but both rest on the same start time and flight log.`),
    h("ul", { className: "list" }, rest.map((j) => {
      const s = j.outcome?.status || j.state, there = spot(j);
      return h("li", {}, h("a", { href: `#job-${j.id}` }, h("strong", {}, `Search ${j.attempt}`),
        h("span", {}, [j.form.start && `Start ${j.form.start.replace("T", " ")}`, j.form.near && `near ${j.form.near}`, j.form.claim && `claimed ${j.form.claim}`, j.form.engine === "geodoppler" && "geodoppler engine"].filter(Boolean).join(", ") || "No start time or place given"),
        h("em", { className: `tag ${s}` }, STATUS[s] || s, there && here ? `, ${metresText(apart(here, there))} from this answer` : "")));
    })));
}

const METHOD = { standard: "standard", geodoppler: "geodoppler" };

export const FROM = {
  tuned: "These curves were found with settings you changed.",
  edited: "These curves were picked or drawn by hand, so the answer is only as good as they are.",
};

/** What the sound says about the start time given. `c` is missing in older results and from the other engine. */
export function clockSection(c, off) {
  const than = (s) => (Math.abs(s) < 1 ? "the time given" : `${secondsText(s)} ${s < 0 ? "earlier" : "later"}`);
  const best = off != null && Math.abs(off) > 1 ? `The recording fits best if it started ${than(off)} than the time given. ` : "";
  if (!c) return best && h("section", {}, h("h2", {}, "Clock"), h("p", {}, best));
  // Older results have no estimate of their own.
  const known = c.uncertain_s != null && h("p", {}, `Estimated clock error: the recording started ${than(c.offset_s)}${Math.abs(c.offset_s) < 1 ? "" : " than the time given"}, give or take ${secondsText(c.uncertain_s)}.${c.far_off ? " Check the clock that gave the time." : ""}`);
  if (c.corrected) return h("section", { id: "clock-check", className: "note" }, h("h2", {}, "The clock was probably wrong"),
    h("p", {}, `The sound fits no start within ${secondsText(c.given_tolerance_s)} of the time given. It does fit if the recording started ${than(off)}, so this answer is for that start.`), known);
  if (c.better_s != null) return h("section", { id: "clock-check", className: "note" }, h("h2", {}, "The clock may be wrong"),
    h("p", {}, `The sound fits better if the recording started ${than(c.better_s)} than the time given. That is ${Math.abs(c.better_s) - c.given_tolerance_s <= 20 ? "just " : ""}outside the ${secondsText(c.given_tolerance_s)} allowed, so this answer is only the best within them. Allow more give or take and search again.`));
  return h("section", { id: "clock-check", className: c.far_off ? "note" : "" }, h("h2", {}, c.far_off ? "The clock may be wrong" : "Clock"), known, h("p", {}, known ? "" : best, c.pinned
    ? `No other start within ${secondsText(c.searched_s)} fits, so the sound itself backs the start time.`
    : `The sound can't confirm the start time: other starts fit about as well, the earliest ${than(c.earliest_s)} and the latest ${than(c.latest_s)}.`),
    !c.pinned && c.moves_m != null && h("p", {}, `So this answer rests on the time. If the clock was 30 seconds off, the true spot is about ${metresText(c.moves_m)} from here.`),
    !c.pinned && c.moves_m == null && h("p", {}, "So this answer rests on the time. How far the spot would move with another start couldn't be told."));
}

export const noise = (r) => r?.noisy && h("p", { className: "note", id: "noisy" }, h("strong", {}, "This recording is noisy."), ` The plane was heard${r.levelled ? " only after levelling out the background" : ""}, but ${NOISY[0].toLowerCase()}${NOISY.slice(1)}`);

/** `chosen` is a possible match on show, `{rank, report}`, when the search has any. */
export function resultPanel(cur, on, chosen) {
  const { result: r, job, title, truth } = cur, at = answer(r), out = [];
  const tabs = tabsOf(r), bar = tabs.length > 0 && tabBar(tabs, chosen?.rank || 0, on.possible);
  const match = chosen?.rank && r.possible.find((p) => p.rank === chosen.rank), shown = match && values(chosen.report, match, tabs.length > 1, on);
  out.push(h("p", { className: "file" }, title));
  if (at && match) return [...out, bar, shown, searched(r.days), h("p", {}, h("button", { type: "button", onclick: () => on.possible(0) }, "Back to the answer"))];
  if (at && bar) out.push(bar);
  if (at) {
    const [first, second] = r.posterior?.modes || [], even = second?.probability >= 0.3 && second;
    const area = first?.region_km2, all = r.posterior?.area_km2, off = r.clock?.offset_from_given_s;
    out.push(h("h1", {}, "Recorded near ", h("span", { className: "coords" }, coordText(at[1], at[0]))),
      even && h("p", { className: "note", id: "even" }, `Or near ${coordText(even.lat, even.lon)}, ${metresText(even.distance_km * 1000)} ${even.direction}. The two fit about as well as each other: ${Math.round(first.probability * 100)}% here, ${Math.round(even.probability * 100)}% there. `,
        h("button", { type: "button", className: "plain", onclick: () => on.go([even.lon, even.lat]) }, "Show the other one")),
      noise(r),
      h("p", { className: "row" }, h("button", { type: "button", onclick: () => copy(coordText(at[1], at[0])) }, "Copy coordinates"), link(osm(at[1], at[0]), "Open in OpenStreetMap")),
      claimed(r, on),
      h("section", {}, h("h2", {}, `Confidence: ${r.confidence?.level || "not rated"}`), h("p", {}, confidenceText(r.confidence)),
        all != null && h("p", {}, `The outlined region should hold the true spot 9 times in 10. It covers ${areaText(all)}${area && area < all * 0.95 ? ` in total, ${areaText(area)} of it around the best spot` : ""}.`),
        cur.distance && h("p", { className: "truth" }, truthText(truth, cur.distance(at), true))),
      recordings(r, job), spots(r, on), aircraft(r, on),
      h("section", {}, h("h2", {}, "Could it be luck?"), chance(r)),
      r.days && h("section", {}, h("h2", {}, "When"), h("p", {}, `It fits best if the recording started ${dayFirst(r.clock?.start_utc)}.`)), searched(r.days),
      !r.days && clockSection(r.clock_check, off));
  } else {
    const reasons = r?.reasons?.length ? r.reasons : [{ code: "", message: r?.message || job?.outcome?.message }];
    const failed = job?.outcome?.status === "error";
    out.push(h("h1", {}, failed ? "The search didn't finish" : unplaced(r)[0]),
      reasons.map((x) => h("p", {}, sentence(x.message))),
      !failed && !narrowed(r) && h("p", {}, "That is a real result: the evidence isn't strong enough, so no location is given."),
      narrowed(r) && !match && area(r, on),
      !failed && noise(r),
      !failed && claimed(r, on),
      narrowed(r) && !match && tabs.length > 0 && h("section", {}, h("h2", {}, "Other planes that fit"), tabBar(tabs, null, on.possible)),
      narrowed(r) && match && h("p", {}, h("button", { type: "button", onclick: () => on.possible(0) }, "Back to the area")),
      !failed && match && [h("section", {}, h("h2", {}, tabs.length > 1 ? "Planes that could fit" : "A plane that could fit"), bar), shown],
      !failed && recordings(r, job), !failed && searched(r?.days),
      h("section", {}, h("h2", {}, "What to try"), h("ul", { className: "plain" }, (failed ? [failedTip(reasons[0].message)] : [...new Set(codes(r).map((c) => c === "far_spots" ? apart(r) : TIPS[c === "unchecked" && r.days?.checkable === false ? "any_time" : c]).filter(Boolean))]).map((t) => h("li", {}, t)))));
    if (narrowed(r) && !match) out.push(h("section", {}, h("h2", {}, "Could it be luck?"), chance(r)));
    else if (r && !failed && !match) out.push(considered(r, on));
    else if (match && r.decoy) out.push(h("section", {}, h("h2", {}, "Could it be luck?"), chance(r)));
    if (truth) out.push(h("p", { className: "truth" }, truthText(truth)));
  }
  if (r && (r.events_found > 0 || r.events_found === 0) && job?.outcome?.status !== "error") out.push(h("section", {}, h("h2", {}, "The curves behind this"),
    h("p", {}, FROM[r.passes_from] || !answer(r) && "These pitch curves were traced from the sound and compared with the flights." || "The answer rests on the pitch curves traced from the sound."),
    job?.attempt > 1 && h("p", { className: "note" }, `This was search ${job.attempt} of this recording. Each new try is another chance to match by luck, so trust it less than a first answer.`),
    h("p", {}, h("a", { className: "button", href: `#trace-${job ? job.id : `example-${cur.id}`}` }, job ? "See and fix the curves" : "See how they were found"))));
  if (job?.outcome?.status === "error") out.push(h("section", {}, h("h2", {}, "The curves"),
    h("p", {}, "You can still look at the pitch curves in this recording."),
    h("p", {}, h("a", { className: "button", href: `#trace-${job.id}` }, "See and fix the curves"))));
  const next = r?.engine === "geodoppler" ? "standard" : "geodoppler";
  if (at) out.push(h("section", { id: "check" }, h("h2", {}, "Get a second opinion"),
    job && (job.form?.near || job.form?.claim) && on.engine && [h("p", {}, "This program has two engines that match sound to flights in different ways. If both pick the same spot, that is better evidence than one alone."),
      h("p", {}, h("button", { type: "button", id: "swap", onclick: () => on.engine(next) }, `Search again with the ${METHOD[next]} engine`))],
    on.compare?.()));
  const how = r && facts(r); if (how) out.push(h("details", {}, h("summary", {}, "Search details"), how));
  if (job && r?.events_found != null && job.outcome?.status !== "error") out.push(sharing(r));
  const paper = r && r.events_found != null && job?.outcome?.status !== "error" && on.report && h("button", { type: "button", id: "report", onclick: () => on.report(cur) }, "Save a report");
  const pic = paper && on.card && h("button", { type: "button", id: "result-card", onclick: () => on.card(cur) }, "Save a picture");
  const about = paper && h("p", {}, "A report is one page that anyone can open or print, without DopplerPin. A picture shows the main points, to post or send.");
  if (!job && paper) out.push(h("section", {}, h("h2", {}, "Save or share"), about, h("p", { className: "row" }, paper, pic)));
  if (job) {
    const f = job.files || {}, stem = job.file_name.replace(/\.[^.]+$/, "") || "result";
    const dl = (k, ext, text) => f[k] && h("a", { href: f[k], download: `${stem}.${ext}` }, text);
    out.push(h("section", {}, h("h2", {}, "Save or share"), paper && [about, h("p", { className: "row" }, paper, pic)], h("p", { className: "links" },
      dl("json", "json", "Full result (JSON)"), dl("geojson", "geojson", "Map layers (GeoJSON)"), dl("gpkg", "gpkg", "QGIS (GeoPackage)"),
      at && h("button", { type: "button", className: "plain", onclick: () => save(`${stem}.kml`, kml(job.file_name, r), "application/vnd.google-earth.kml+xml") }, "Google Earth (KML)"),
      f.html && link(f.html, "Interactive map page"), h("a", { href: job.audio_url, download: job.file_name }, /\.(mp4|mov|m4v|3gp|3g2)$/i.test(job.file_name) ? "The video's sound" : "Original recording"))),
    h("p", { className: "row" }, h("button", { type: "button", className: at ? "" : "primary", onclick: on.again }, "Change details and run again"), h("button", { type: "button", className: "danger", onclick: on.remove }, "Delete")));
  }
  return out;
}
