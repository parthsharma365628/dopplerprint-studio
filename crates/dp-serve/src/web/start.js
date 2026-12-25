// The date and time a recording started. The date is typed day first, whatever language the browser is set to:
// a native date field follows the browser and can turn 4 November into 11 April.
import { h } from "./dom.js";

const pad = (n) => String(n).padStart(2, "0");
const shown = (iso) => iso.replace(/^\d{2}(\d{2})-(\d{2})-(\d{2})$/, "$3/$2/$1");

/** A typed date as {iso} or {wrong}: 4/11/26, 04.11.2026, 041126, or 2026-11-04 as other programs write it. */
export function readDay(text) {
  const s = text.trim(), n = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(s), m = n ? [s, n[3], n[2], n[1]] : /^(\d{1,2})[/.\- ](\d{1,2})[/.\- ](\d{4}|\d{2})$/.exec(s) || /^(\d{2})(\d{2})(\d{4}|\d{2})$/.exec(s);
  if (!s) return { iso: "" };
  if (!m) return { wrong: "Write the date as dd/mm/yy. 4 November 2026 is 04/11/26." };
  const d = +m[1], mo = +m[2], y = m[3].length === 2 ? 2000 + +m[3] : +m[3], t = new Date(0);
  t.setUTCFullYear(y, mo - 1, d); // Date.UTC would read years up to 99 as 19xx
  if (mo > 12 && d <= 12) return { wrong: `There is no month ${mo}. The day comes first: dd/mm/yy.` };
  if (t.getUTCMonth() !== mo - 1 || t.getUTCDate() !== d) return { wrong: "That date doesn't exist. Write it as dd/mm/yy." };
  if (y < 1900) return { wrong: "Write the year as 26 or 2026." };
  // A day of slack, for places where it is already tomorrow.
  if (t - Date.now() > 864e5) return { wrong: `${pad(d)}/${pad(mo)}/${y} hasn't happened yet. Check the year.` };
  return { iso: `${y}-${pad(mo)}-${pad(d)}` };
}

/** The field, an element whose `value` is "2026-11-04T09:15:25", or "" until both parts are there. A page with several adds `key` to the ids and names the recording each is `of`. */
export function startField(change, key = "", of = "") {
  const name = (what) => (of ? { "aria-label": `${what} of ${of}` } : { "aria-describedby": "start-hint" });
  const day = h("input", { id: `day${key}`, inputMode: "numeric", autocomplete: "off", placeholder: "dd/mm/yy", ...name("Start date, day first,"), oninput: change,
    onblur: () => { const { iso } = readDay(day.value); if (iso) day.value = shown(iso); change(); } });
  const time = h("input", { id: `clock${key}`, type: "time", step: 1, ...(of && name("Start time")), oninput: change, onblur: change });
  const pick = h("input", { type: "date", tabIndex: -1, "aria-hidden": "true", onchange: () => { if (pick.value) { day.value = shown(pick.value); change(); } } });
  const open = h("button", { type: "button", "aria-label": "Choose the date from a calendar", onclick: () => { pick.value = readDay(day.value).iso || ""; try { pick.showPicker(); } catch { day.focus(); } } });
  open.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 6h16v14H4zM4 10h16M8 3v5M16 3v5"/></svg>';
  const el = h("div", { id: `start${key}`, className: "start" }, h("div", {}, h("label", { htmlFor: `day${key}` }, "Date, day first"), h("div", { className: "day" }, day, pick, open)), h("div", {}, h("label", { htmlFor: `clock${key}` }, "Time"), time));
  Object.defineProperties(el, {
    value: { get: () => { const { iso } = readDay(day.value); return iso && time.value ? `${iso}T${time.value.length === 5 ? `${time.value}:00` : time.value.slice(0, 8)}` : ""; },
      set: (v) => { day.value = v ? shown(v.slice(0, 10)) : ""; time.value = v ? v.slice(11, 19) : ""; } },
    /** The date alone, for a search of any time of day. */
    day: { get: () => readDay(day.value).iso || "" },
    /** What is missing or wrong, or "". `whole` is whether the time of day doesn't matter. */
    problem: { value: (whole) => readDay(day.value).wrong || (time.value && !day.value.trim() ? "Fill in the date as well." : day.value.trim() && !time.value && !whole ? "Fill in the time as well, even a rough one, or choose “Any time of day” under “Give or take”." : "") },
    typing: { get: () => document.activeElement === day || document.activeElement === time },
    focus: { value: () => (readDay(day.value).iso ? time : day).focus() },
  });
  return el;
}
