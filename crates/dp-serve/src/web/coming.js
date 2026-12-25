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
/** Ground higher than this (m) changes which planes are low enough to hear. */
const HIGH = 200;
const clock = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

function line(p, left) {
  const who = [p.name || "A plane without a name", `${ENGINE[p.engine] || "aircraft"}${p.type_code ? ` (${p.type_code})` : ""}`].join(", ");
  const how = p.in_s > SURE ? "may pass" : "should pass";
  return [h("strong", {}, left <= LEAD ? "Record now. " : `Get ready, record in ${clock(left - LEAD)}. `), `${who}, ${how} about ${metresText(p.distance_m)} away in ${clock(left)}.`];
}

/** The button and its list. `place()` gives what the form says about where, or null. */
export function coming(place) {
  const say = h("small", { id: "coming-note", role: "status" }, "Looks for propeller planes and helicopters about to pass, so you know when to record. It tells adsb.lol your place to about 10 km."), list = h("ul", { id: "coming-list", className: "logs" });
  let since = 0, asked = 0, planes = [], timer = null, near = null, ground = null, busy = false;
  const stop = (why) => { clearInterval(timer); timer = null; planes = []; list.replaceChildren(); button.textContent = "Is a plane coming?"; say.textContent = why; };
  const ask = async () => {
    busy = true; asked = Date.now(); const mine = since;
    try {
      let got = await overhead(near, ground);
      if (timer && mine === since && ground === null) {
        ground = await heightAt(got.area.lat, got.area.lon).catch(() => 0);
        if (ground > HIGH && timer && mine === since) got = await overhead(near, ground);
      }
      if (!timer || mine !== since) return;
      planes = got.planes.map((p) => ({ ...p, at: Date.now() + p.in_s * 1000 }));
      say.textContent = planes.length ? "Planes can turn away, so this isn't certain. Flights: adsb.lol." : `None in the next 5 minutes near ${got.area.label}. Still looking.`;
    } catch (e) { if (timer && mine === since) stop(e.message); }
    finally { if (mine === since) busy = false; }
  };
  const tick = () => {
    if (Date.now() - since > LONGEST * 1000) { stop("Stopped looking after half an hour. Press again to go on."); return; }
    planes = planes.filter((p) => p.at > Date.now());
    list.replaceChildren(...planes.slice(0, 3).map((p) => h("li", {}, h("span", {}, line(p, (p.at - Date.now()) / 1000)))));
    // Not while another tab is in front: nobody would see it.
    if (!busy && !document.hidden && Date.now() - asked > EVERY * 1000) ask();
  };
  const button = h("button", { type: "button", id: "coming", onclick: () => {
    if (timer) { stop("Stopped looking."); return; }
    near = place();
    if (!near) { say.textContent = "Say roughly where you are first, under “Roughly where?”."; return; }
    since = Date.now(); ground = null; button.textContent = "Stop looking"; say.textContent = "Asking adsb.lol which planes are flying now…"; busy = false;
    timer = setInterval(tick, 1000); ask();
  } }, "Is a plane coming?");
  return h("div", { id: "coming-row" }, h("p", { className: "row" }, button), list, say);
}
