// Flights that fit a recording about equally well: a tab for each, with its own values and map. None of them is an answer.
import { h, copy } from "./dom.js";
import { ENGINE, coordText, metresText } from "./explain.js";
import { dayFirst } from "./when.js";
import { clock } from "./timeline.js";

const plane = (p) => p.aircraft.filter((a) => a.icao24).map((a) => a.registration || a.icao24.toUpperCase()).join(" + ") || `Match ${p.rank}`;
const when = (p) => dayFirst(p.clock.start_utc).replace(/:\d{2} UTC$/, " UTC");

/** The tabs of a result, as {rank, name}; rank 0 is the answer itself. None when there is nothing to choose between. */
export function tabsOf(r) {
  const all = (r?.possible || []).map((p) => ({ rank: p.rank, name: plane(p), note: when(p) }));
  if (!all.length) return [];
  return r.status === "found" ? [{ rank: 0, name: "Answer", note: plane(r.possible[0]) }, ...all.slice(1)] : all;
}

/** `choose(rank)` puts another one on show. */
export function tabBar(tabs, chosen, choose) {
  const to = (e) => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key], i = tabs.findIndex((t) => t.rank === chosen);
    if (!step) return;
    e.preventDefault(); choose(tabs[(i + step + tabs.length) % tabs.length].rank, true);
  };
  return h("div", { id: "possible-tabs", role: "tablist", "aria-label": "Possible planes", onkeydown: to }, tabs.map((t) =>
    h("button", { type: "button", role: "tab", id: `possible-tab-${t.rank}`, "aria-controls": "possible", "aria-selected": String(t.rank === chosen), tabIndex: t.rank === (chosen ?? tabs[0].rank) ? 0 : -1, onclick: () => choose(t.rank) },
      h("strong", {}, t.name), h("span", {}, t.note))));
}

/** The values of one possible match. `r` is its own report, `p` its line in the search's report. */
export function values(r, p, first, on) {
  const row = (k, v) => v && [h("dt", {}, k), h("dd", {}, v)], other = r.alternatives?.[0];
  return h("section", { id: "possible", role: "tabpanel", "aria-labelledby": `possible-tab-${p.rank}` },
    h("h2", {}, `If it was ${plane(p)}`), h("p", { className: "note" }, "Possible, not confirmed. At most one of these can be right, and all of them could be wrong."),
    h("dl", {},
      row("Spot", [coordText(p.lat, p.lon), " ", h("button", { type: "button", className: "plain", onclick: () => copy(coordText(p.lat, p.lon)) }, "Copy")]),
      row("Recording started", dayFirst(p.clock.start_utc)),
      p.aircraft.map((a) => row(a.icao24 ? a.registration || a.icao24.toUpperCase() : `Pass ${a.event}`, a.icao24
        ? [`${a.type_code || "Aircraft"}, ${ENGINE[a.engine] || a.engine}. Closest at `, h("button", { type: "button", className: "plain", onclick: () => on.seek(a.t_audio_s) }, clock(a.t_audio_s)), " in the recording"] : "Matches no logged flight")),
      row("Match score", p.score_gap > 0 ? `${p.score.toFixed(1)}, ${p.score_gap.toFixed(1)} below the best` : `${p.score.toFixed(1)}, the best of all`),
      row("Same flight, other spot", other && [`${metresText(other.distance_km * 1000)} ${other.direction}. `, h("button", { type: "button", className: "plain", onclick: () => on.go([other.lon, other.lat]) }, "Show it")]),
      row("Air", r.air)),
    first && h("p", { className: "hint" }, "Tell them apart by what you know: the date, the kind of plane, or whether you were ever at that spot."));
}

/** What a search of several times covered, and what it had to leave out. */
export function searched(d) {
  if (!d) return null;
  const gone = d.skipped || [];
  return h("section", { id: "days" }, h("h2", {}, "What was searched"),
    h("p", {}, dayFirst(`${d.windows.toLocaleString()} search${d.windows === 1 ? "" : "es"} between ${d.from_utc} and ${d.to_utc}${d.empty ? `. In ${d.empty} of them no logged flight was near` : ""}.`)),
    d.future_from_utc && h("p", { className: "note" }, dayFirst(`Times from ${d.future_from_utc} on are still to come and were not searched.`)),
    gone.length > 0 && h("p", { className: "note" }, `Flight data was missing for ${dayFirst(gone.join(", "))}. The recording could be from then. New days are published a day or two later.`));
}
