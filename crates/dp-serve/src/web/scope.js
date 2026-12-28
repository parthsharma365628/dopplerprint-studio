// "When did it start?" when the date, or even the time of day, isn't known: how many days to search, and what that takes.
import { h, $ } from "./dom.js";
import { estimate } from "./api.js";
import { secondsText } from "./explain.js";
import { toIso, dayFirst } from "./when.js";

/** "Give or take" for any time of day: half a day either side of noon. */
export const ANY_TIME = 43200;
const DAYS = [["1", "I know the date"], ["2", "That day or the next"], ["3", "3 days from that date"], ["7", "A week from that date"], ["14", "Two weeks from that date"], ["31", "A month from that date (31 days)"]];
const gigabytes = (x) => `${x < 10 ? Math.max(0.1, x).toFixed(1) : Math.ceil(x)} GB`;
const plus = (day, n) => new Date(Date.parse(`${day}T00:00Z`) + n * 864e5).toISOString().slice(0, 10);

export class Scope {
  /** `values()` gives the form as it would be sent; `change()` is called when a choice here changes. */
  constructor(values, change) {
    Object.assign(this, { values, allowed: 0, needs: null, asked: "", shown: "", timer: 0 });
    this.date = h("label", {}, "How sure is the date?", h("select", { id: "days", onchange: change }, DAYS.map(([v, t]) => new Option(t, v))));
    this.el = h("div", { id: "scope", hidden: true }, h("p", { id: "scope-text", role: "status" }), h("p", { id: "scope-luck", className: "note", hidden: true }),
      h("label", { className: "check", id: "disk-row", hidden: true }, h("input", { type: "checkbox", id: "disk", onchange: (e) => { this.allowed = e.target.checked ? this.needs : 0; } }), h("span", { id: "disk-text" })));
  }

  get days() { return Number($("days").value); }
  /** The start as sent: any time of day is noon, give or take half a day. */
  start(value, zone, tolerance) { return toIso(tolerance === ANY_TIME && value ? `${value.slice(0, 10)}T12:00:00` : value, zone); }
  /** More disk space is only sent while the question about it is in sight and answered with yes. */
  fields() { const row = this.el.querySelector("#disk-row"), yes = this.needs && !this.el.hidden && !row.hidden && row.querySelector("input").checked; return { ...(this.days > 1 ? { days: this.days } : {}), ...(yes ? { max_gb: this.needs } : {}) }; }
  fill(f, message = "") {
    const s = $("days"), v = String(f.days || 1);
    if (![...s.options].some((o) => o.value === v)) s.append(new Option(`${v} days from that date`, v));
    s.value = v; this.allowed = f.max_gb || 0;
    // A search turned down for lack of space gets the question that allows more.
    this.tight = /disk space|of cache/.test(message);
  }

  /** What the choice means in dates, for the hint under the fields. */
  text(value, zone, tolerance) {
    if (!value || (this.days === 1 && tolerance !== ANY_TIME)) return "";
    const day = value.slice(0, 10), last = plus(day, this.days - 1), offset = (d) => toIso(`${d}T12:00:00`, zone).slice(19);
    return dayFirst(`Searches ${tolerance === ANY_TIME ? "every hour" : `around ${value.slice(11, 16)}`} ${this.days > 1 ? `on each day from ${day} to ${last}` : `of ${day}`}, in the time zone above.${offset(day) !== offset(last) ? " The clocks change in between, and the whole search uses the time of the first day, so choose a “give or take” of at least 1 hour." : ""}`);
  }

  /** The form an estimate is needed for, or null for an ordinary search. */
  form() { const { max_gb, ...form } = this.values(); return form.start && (this.days > 1 || form.tolerance_s === ANY_TIME || this.tight) ? form : null; }
  /** Whether the search as it stands hasn't had what it takes shown yet. */
  unseen() { const form = this.form(); return !!form && this.shown !== JSON.stringify(form); }

  /** Asks the engine what the search takes. Not while a place is being typed, unless `now`: a name is looked up on the internet. */
  refresh(now = false) {
    clearTimeout(this.timer);
    const form = this.form(), key = JSON.stringify(form);
    if (!form) {
      this.el.hidden = !this.tight; this.needs = null; this.asked = this.shown = "";
      $("scope-luck").hidden = $("disk-row").hidden = true; $("scope-text").textContent = "Fill in the start time to see what this search takes and to allow it more disk space.";
      return;
    }
    if (key === this.asked && !this.short) return;
    this.timer = setTimeout(async () => {
      if ((!now && ["near", "claim"].includes(document.activeElement?.id)) || !this.el.isConnected) return;
      this.asked = key; this.el.hidden = false; $("scope-text").textContent = "Working out what this takes…"; $("scope-luck").hidden = $("disk-row").hidden = true;
      let e; try { e = await estimate(form); } catch (x) { e = { error: x.message }; }
      if (this.asked === key && this.el.isConnected) { this.shown = key; this.show(e); }
    }, now ? 0 : 400);
  }

  show(e) {
    this.short = false;
    // Nothing is known now, so nothing said about the search before may stay, a yes to its disk space least of all.
    if (e.error) { $("scope-text").textContent = dayFirst(e.error); this.needs = null; $("scope-luck").hidden = $("disk-row").hidden = true; $("disk").checked = false; return; }
    const [alone, checked] = e.search_s, gpu = /^cuda/.test(e.device);
    $("scope-text").textContent = `This makes ${e.windows.toLocaleString()} search${e.windows === 1 ? "" : "es"} over ${e.days} day${e.days === 1 ? "" : "s"}. `
      + (e.future_from_utc ? dayFirst(`Times from ${e.future_from_utc} on are still to come and are left out. `) : "")
      + (e.download_gb > 0 ? `It downloads about ${gigabytes(e.download_gb)} of flight data and needs up to ${gigabytes(e.disk_gb)} of disk space. ` : "The flight data is already on this computer. ")
      + `The search itself takes very roughly ${secondsText(Math.max(60, alone))} on this computer's processor${e.checkable ? `, and up to ${secondsText(Math.max(60, checked))} if a match turns up and has to be checked against chance` : ""}.`
      + (gpu ? " An NVIDIA graphics card was found and can do part of the work, as chosen in Settings. That can be faster, but searches over many days haven't been tested on one." : "");
    const luck = $("scope-luck"); luck.hidden = e.checkable && e.windows < 5;
    luck.textContent = !e.checkable ? "With the time of day this open, no other times are left to compare with. The search can then only list possible matches. It can't confirm one. If you can, give the time of day within an hour."
      : "The more days are searched, the more flights there are that could fit by luck. The check for that covers every day at once, so a true match can also end up as “can't tell”.";
    this.needs = Math.ceil(e.used_gb + e.disk_gb + 1);
    this.short = e.download_gb > 0 && e.free_gb < e.disk_gb;
    if (this.short) $("scope-text").textContent += ` Only ${gigabytes(e.free_gb)} are free on this computer's disk, so free some first.`;
    const over = !this.short && e.download_gb > 0 && e.used_gb + e.disk_gb > e.limit_gb;
    $("disk-row").hidden = !over; $("disk").checked = over && this.allowed >= this.needs;
    $("disk-text").textContent = `Let flight data take up to ${this.needs} GB on this computer. It uses ${gigabytes(e.used_gb)} now, and the usual limit is ${Math.round(e.limit_gb)} GB.`;
  }
  /** Why the form can't be sent yet, or "". */
  blocked() {
    if (this.tight && !this.values().start) return "This recording's search needed more disk space than the usual limit. Fill in the start time to see how much and to allow it.";
    // Asked again, as the person may have made room since.
    if (this.form() && this.short) { this.refresh(true); return "The disk doesn't have room for the flight data of this search. Free some, then press Locate again, or search fewer days."; }
    return !this.el.hidden && !$("disk-row").hidden && !$("disk").checked ? "This search needs more disk space than the usual limit. Allow it under “When did it start?”, or search fewer days." : "";
  }
}
