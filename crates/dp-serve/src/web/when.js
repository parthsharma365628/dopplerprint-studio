// Turns a datetime-local wall time + chosen zone into ISO 8601 with an explicit offset, and back.

const local = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";

export function fillZones(select) {
  const zones = Intl.supportedValuesOf ? Intl.supportedValuesOf("timeZone") : [];
  const add = (value, text) => select.append(new Option(text, value));
  add(local, `Your time zone (${local.replaceAll("_", " ")})`);
  if (local !== "UTC") add("UTC", "UTC");
  for (const z of zones) if (z !== local && z !== "UTC") add(z, z.replaceAll("_", " "));
}

// "offset:<minutes>" values come from re-loading a stored job; anything else is an IANA zone.
function offsetAt(zone, ms) {
  if (zone.startsWith("offset:")) return Number(zone.slice(7));
  const p = Object.fromEntries(new Intl.DateTimeFormat("en-US", {
    timeZone: zone, hourCycle: "h23", year: "numeric", month: "2-digit", day: "2-digit",
    hour: "2-digit", minute: "2-digit", second: "2-digit",
  }).formatToParts(new Date(ms)).map((x) => [x.type, x.value]));
  return Math.round((Date.UTC(+p.year, p.month - 1, +p.day, +p.hour, +p.minute, +p.second) - Math.floor(ms / 1000) * 1000) / 60000);
}
function offsetMinutes(zone, wallMs) {
  // The offset depends on the instant, which depends on the offset: two fixed-point steps settle DST edges.
  let off = offsetAt(zone, wallMs);
  off = offsetAt(zone, wallMs - off * 60000);
  return offsetAt(zone, wallMs - off * 60000);
}

/** A known moment as toIso gives it. When clocks go back an hour comes twice, and only the moment says which one is meant. */
export function isoAt(ms, zone) {
  const off = offsetAt(zone, ms);
  return new Date(ms + off * 60000).toISOString().slice(0, 19) + offsetText(off);
}

const pad = (n) => String(Math.abs(Math.trunc(n))).padStart(2, "0");
const offsetText = (m) => `${m < 0 ? "-" : "+"}${pad(m / 60)}:${pad(m % 60)}`;

export function toIso(value, zone) {
  const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::(\d{2}))?/.exec(value || "");
  if (!m) return null;
  const [y, mo, d, h, mi, s = "00"] = m.slice(1);
  const off = offsetMinutes(zone, Date.UTC(+y, mo - 1, +d, +h, +mi, +s));
  return `${y}-${mo}-${d}T${h}:${mi}:${s}${offsetText(off)}`;
}

/** An ISO time from toIso moved on by some seconds, in the same offset. */
export function later(iso, seconds) {
  const m = /([+-])(\d{2}):(\d{2})$/.exec(iso), off = (m[1] === "-" ? -1 : 1) * (60 * +m[2] + +m[3]) * 60000;
  return new Date(Math.round((Date.parse(iso) + seconds * 1000) / 1000) * 1000 + off).toISOString().slice(0, 19) + m[0];
}

export function utcText(iso) {
  const t = Date.parse(iso);
  return Number.isNaN(t) ? "" : dayFirst(new Date(t).toISOString().replace("T", " ").slice(0, 19)) + " UTC";
}

const DATE = /(?<![\w/\\.-])(\d{4}-\d\d-\d\d)(?:T(\d\d:\d\d(?::\d\d)?)(?:\.\d+)?(Z|[+-]\d\d:\d\d)?)?(?:-(\d{4}-\d\d-\d\d))?(?![\w/\\-]|\.\w|[ _](?!(?:e\.g|i\.e|a\.m|p\.m|u\.s)\b)[\w.-]*\.(?!(?:lol|fi|com|org|net|io)\b)[a-z\d]+\b(?<=[a-z][\w.-]*))/gi;
const real = (iso) => { const t = new Date(`${iso}T00:00Z`); return !Number.isNaN(+t) && t.toISOString().startsWith(iso); };
const turned = (iso) => iso.replace(/^\d\d(\d\d)-(\d\d)-(\d\d)$/, "$3/$2/$1");
/** Text with every date in it, 2026-11-04 as the engine writes it, turned into 04/11/26. Names of files keep theirs, whatever
 *  they end in: a date followed by one word with an ending is a name, unless it has no letter (3.5), is a common short form
 *  (e.g.) or is a website. */
export const dayFirst = (text) => (text ?? "").replace(DATE, (all, day, time, zone, last) => (!real(day) || (last && !real(last)) ? all
  : `${turned(day)}${time ? ` ${time}` : ""}${zone ? ` ${zone.toUpperCase() === "Z" ? "UTC" : zone}` : ""}${last ? ` to ${turned(last)}` : ""}`));
/** A moment in this computer's time zone, "04/11/26, 09:15". */
export const stamp = (ms) => { const d = new Date(ms); return `${pad(d.getDate())}/${pad(d.getMonth() + 1)}/${pad(d.getFullYear() % 100)}, ${pad(d.getHours())}:${pad(d.getMinutes())}`; };

// Puts a stored ISO string back into the inputs, adding an offset option if needed.
export function fromIso(iso, input, select) {
  const m = /^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2})([+-])(\d{2}):(\d{2})$/.exec(iso || "");
  if (!m) return;
  input.value = m[1];
  const mins = (m[2] === "-" ? -1 : 1) * (60 * +m[3] + +m[4]);
  const value = `offset:${mins}`;
  if (![...select.options].some((o) => o.value === value)) select.prepend(new Option(`UTC${m[2]}${m[3]}:${m[4]}`, value));
  select.value = value;
}
