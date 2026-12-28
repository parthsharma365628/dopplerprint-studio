// "Is a plane coming?": which propeller planes are about to pass, so that a recording can be started in time.
import { h } from "./dom.js";
import { overhead } from "./api.js";
import { ENGINE, metresText } from "./explain.js";
import { heightAt } from "./relief.js";

const EVERY = 15, LONGEST = 30 * 60; // seconds
/** Forecasts further ahead than this came true half of the time, nearer ones at least three times in four (docs/research/live_passes_2026-12-25.md). */
const SURE = 180;
/** Start this long before the plane is nearest, to get its whole pass. */
const LEAD = 75;
/** And keep on for this long after it was nearest. */
const AFTER = 60;
/** Ground higher than this (m) changes which planes are low enough to hear. */
const HIGH = 200;
/** Answers lost in a row before it stops looking. */
const PATIENCE = 3;
const LOL = "adsb.lol", FI = "adsb.fi";
const clock = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

function line(p, left) {
  const who = [p.name || "A plane without a name", `${ENGINE[p.engine] || "aircraft"}${p.type_code ? ` (${p.type_code})` : ""}`].join(", ");
  const how = p.in_s > SURE ? "may pass" : "should pass";
  if (left < 0) return [h("strong", {}, `Keep recording for another ${clock(left + AFTER)}. `), `${who}, was nearest just now, about ${metresText(p.distance_m)} away.`];
  return [h("strong", {}, left <= LEAD ? "Record now. " : `Get ready, record in ${clock(left - LEAD)}. `), `${who}, ${how} about ${metresText(p.distance_m)} away in ${clock(left)}.`];
}

/** The button and its list. `place()` gives what the form says about where, or null; `changed()` is told when looking starts or ends. */
export function coming(place, changed) {
  const say = h("small", { id: "coming-note", role: "status" }, "Looks for propeller planes and helicopters about to pass, so you know when to record. It tells adsb.lol your place to about 10 km."), list = h("ul", { id: "coming-list", className: "logs" });
  let since = 0, turn = 0, asked = 0, planes = [], timer = null, near = null, ground = null, busy = false, source = LOL, heard = false, failed = 0;
  const stop = (why) => { clearInterval(timer); timer = null; planes = []; list.replaceChildren(); button.textContent = "Is a plane coming?"; say.textContent = why; changed(); };
  const matters = () => ground > HIGH || ground < 0;
  const ask = async () => {
    busy = true; asked = Date.now(); const mine = turn;
    // Its place may have been changed since the last answer.
    const now = place();
    if (!now) { asked = Date.now() - EVERY * 1000 + 3000; busy = false; planes = []; say.textContent = "Fill in where you are to go on looking."; return; }
    if (now && now !== near) { near = now; ground = null; planes = []; }
    try {
      let got = await overhead(near, ground, source);
      if (timer && mine === turn && ground === null) {
        ground = await heightAt(got.area.lat, got.area.lon).catch(() => null); // asked again next time
        if (matters()) await new Promise((go) => { setTimeout(go, 1100); }); // they allow one request a second
        if (matters() && timer && mine === turn) got = await overhead(near, ground, source);
      }
      if (!timer || mine !== turn) return;
      if (place() !== near) { planes = []; say.textContent = "The place was changed. Asking about the new one…"; asked = Date.now() - EVERY * 1000 + 3000; return; }
      heard = true; failed = 0;
      const next = got.planes.map((p) => ({ ...p, at: Date.now() + p.in_s * 1000 }));
      // The answer leaves out planes that are flying away, though they are still heard.
      const past = planes.filter((p) => p.at < Date.now() && p.at + AFTER * 1000 > Date.now() && !next.some((n) => n.icao24 === p.icao24));
      planes = [...past, ...next];
      say.textContent = next.length ? `Near ${got.area.label}. Planes can turn away, so this isn't certain.` : `${past.length ? "No other plane" : "None"} in the next 5 minutes near ${got.area.label}. Still looking.`; credit();
    } catch (e) {
      if (!timer || mine !== turn) return;
      // One lost answer is no reason to stop, but until the first one came the person should know.
      if (++failed >= PATIENCE) stop(e.message); else if (heard) return; else say.textContent = `${e.message}. Trying again in ${EVERY} seconds.`;
      if (e.message.includes(source)) say.append(" ", source === LOL ? toFi : toLol);
    }
    finally { if (mine === turn) busy = false; }
  };
  const credit = () => say.append(" Flights: ", h("a", { href: `https://${source}`, target: "_blank", rel: "noopener" }, source), ".");
  const start = (from) => {
    source = from; since = Date.now(); turn++; heard = false; failed = 0; ground = null; button.textContent = "Stop looking"; say.textContent = `Asking ${source} which planes are flying now…`; busy = false;
    changed(); timer = setInterval(tick, 1000); ask();
  };
  // Its terms are the person's to accept.
  const change = (to) => { if (timer) stop(""); near = place() || near; start(to); };
  const toFi = h("button", { type: "button", id: "coming-fi", onclick: () => change(FI) }, "Ask adsb.fi instead (for personal, non-commercial use only)");
  const toLol = h("button", { type: "button", id: "coming-lol", onclick: () => change(LOL) }, "Ask adsb.lol instead");
  const tick = () => {
    if (Date.now() - since > LONGEST * 1000) { stop("Stopped looking after half an hour. Press again to go on."); return; }
    planes = planes.filter((p) => p.at + AFTER * 1000 > Date.now());
    list.replaceChildren(...planes.slice(0, 3).map((p) => h("li", {}, h("span", {}, line(p, (p.at - Date.now()) / 1000)))));
    // Not while another tab is in front: nobody would see it.
    if (!busy && !document.hidden && Date.now() - asked > EVERY * 1000) ask();
  };
  const button = h("button", { type: "button", id: "coming", onclick: () => {
    if (timer) { stop("Stopped looking."); return; }
    near = place();
    if (!near) { say.textContent = "Say roughly where you are first, under “Roughly where?”."; return; }
    start(LOL);
  } }, "Is a plane coming?");
  return h("div", { id: "coming-row" }, h("p", { className: "row" }, button), list, say);
}
