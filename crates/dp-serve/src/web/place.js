// Places given in numbers, read by the engine's rules (dp-core `app/place.rs`), so the map shows what will be searched.

// What Rust reads as a finite number. `Number()` would also take "0x28" and "".
const NUM = /^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i;
const num = (w) => (NUM.test(w) && Number.isFinite(+w) ? +w : NaN);
const LETTER = /^[NSEW]$/;

/** Degrees, degrees and minutes, or degrees, minutes and seconds; NaN for anything else. */
function degrees(words) {
  const v = words.map(num);
  if (!v.length || v.length > 3 || v.some(Number.isNaN) || (v.length > 1 && (v[0] < 0 || v.slice(1).some((x) => x < 0 || x >= 60)))) return NaN;
  return v[0] + (v[1] || 0) / 60 + (v[2] || 0) / 3600;
}

/** [lat, lon] as phones and maps write them: "37.68 -121.77", `37°41'24"N 121°48'W`, "N 37 41.4 W 121 48.2". Null for anything else, or when a minus sign contradicts its letter. */
function phoneStyle(text) {
  const words = text.replace(/[°º'’′"”″,]/g, " ").replace(/−/g, "-").replace(/[NSEW]/gi, (c) => ` ${c.toUpperCase()} `).split(/\s+/).filter(Boolean);
  if (words.some((w) => !LETTER.test(w) && Number.isNaN(num(w)))) return null;
  if (!words.some((w) => LETTER.test(w))) return words.length === 2 && !text.includes(",") ? words.map(num) : null; // with commas it is lat,lon,radius or a box
  // Letters before the numbers read like letters after them, back to front.
  const leading = LETTER.test(words[0]), out = {}; let nums = [], letter = null;
  const put = () => {
    const v = degrees(nums), axis = /[NS]/.test(letter) ? "lat" : "lon";
    if (Number.isNaN(v) || axis in out || (/[NE]/.test(letter) && v < 0)) return false;
    out[axis] = /[SW]/.test(letter) ? -Math.abs(v) : v; nums = []; return true;
  };
  for (const w of words) {
    if (!LETTER.test(w)) { nums.push(w); continue; }
    if (!leading || letter) { if (!leading) letter = w; if (!put()) return null; }
    letter = w;
  }
  if (leading ? !put() : nums.length) return null;
  return "lat" in out && "lon" in out ? [out.lat, out.lon] : null;
}

/** `{at: [lng, lat], km}` of a point, a point with a radius, or a box west,south,east,north. Null for a name or for numbers that make no place. */
export function placed(text) {
  const s = (text || "").trim(), n = phoneStyle(s) || s.split(",").map((x) => num(x.trim()));
  if (n.length < 2 || n.length > 4 || n.some(Number.isNaN)) return null;
  if (n.length < 4) return Math.abs(n[0]) <= 90 && Math.abs(n[1]) <= 180 ? { at: [n[1], n[0]], km: n[2] ?? null } : null;
  const [w, south, e, north] = n, lat = (south + north) / 2;
  if (w >= e || south >= north || Math.max(-w, e) > 180 || Math.max(-south, north) > 90) return null;
  return { at: [(w + e) / 2, lat], km: Math.hypot((north - south) * 111, (e - w) * 111 * Math.cos(lat * Math.PI / 180)) / 2 };
}
