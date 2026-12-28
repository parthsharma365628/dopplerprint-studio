// The sound of a phone video without its picture, so that a video of gigabytes sends, plays and is kept like a voice memo. Nothing is decoded: the bytes of
// the sound are copied. Of the file's own notes only the date it was made and whether Android made it go along, never the place, the device or a thumbnail.

import { webmPicture, webmSound } from "./webm.js";

const MP4 = /\.(mp4|mov|m4v|3gp|3g2)$/i, OTHER = /\.(webm|mkv|avi|wmv|mpe?g|mts|m2ts|ts|flv|ogv)$/i;
/** Files that can hold a video. */
export const isVideo = (f) => !/^audio\//.test(f.type) && (MP4.test(f.name) || OTHER.test(f.name) || /^video\//.test(f.type));
/** Whether an Ogg file has a picture. The first pages of all its tracks come before anything else, and each begins with what it is. */
async function oggPicture(file) {
  for (let at = 0, n = 0; at < file.size; n++) {
    const v = new DataView(await file.slice(at, at + 300).arrayBuffer()); if (v.byteLength < 28 || type(v, 0) !== "OggS" || !(v.getUint8(5) & 2)) return false;
    const parts = v.getUint8(26), body = 27 + parts; if (n > 100) return true;
    if (/^(\x80theora|\x80daala|BBCD\0|OVP80|\x01video)/.test(String.fromCharCode(...new Uint8Array(await file.slice(at + body, at + body + 8).arrayBuffer())))) return true;
    at += body; for (let i = 0; i < parts; i++) at += v.getUint8(27 + i);
  }
  return false;
}
/** What a file is by its first bytes, whatever it is called: "mp4", "webm", "video" for others that hold pictures, or null. */
async function container(file) {
  const v = new DataView(await file.slice(0, 377).arrayBuffer()); if (v.byteLength < 12) return null;
  // AVI, FLV, MPEG program and transport streams (with a 4-byte time before each packet, too).
  if (type(v, 0) === "RIFF" && type(v, 8) === "AVI " || type(v, 0).startsWith("FLV\x01") || v.getUint32(0) === 0x1ba) return "video";
  if (type(v, 0) === "OggS") return await oggPicture(file) ? "video" : null;
  if ([0, 4].some((at) => [0, 1].every((i) => { const x = at + i * (188 + at); return x < v.byteLength && v.getUint8(x) === 0x47; }))) return "video";
  return v.getUint32(0) === 0x1a45dfa3 ? "webm" : ["ftyp", "moov", "mdat", "wide", "free", "skip", "pnot", "styp", "sidx"].includes(type(v, 4)) ? "mp4" : null;
}
/** Whether a file that is called a sound holds a picture: a video renamed, or one its phone gives as sound. */
async function hidden(file, kind) {
  if (kind === "video") return true;
  try {
    if (kind === "webm") return await webmPicture(file);
    for (let at = 0; kind && at + 8 <= file.size;) {
      const v = new DataView(await file.slice(at, at + 16).arrayBuffer()); let size = v.getUint32(0);
      if (size === 1 && v.byteLength === 16) size = Number(v.getBigUint64(8)); else if (size === 0) size = file.size - at;
      if (size < 8) return false;
      if (type(v, 4) === "moov") {
        if (size > INDEX_MAX) return true;
        const m = new DataView(await file.slice(at, at + size).arrayBuffer()), [moov] = boxes(m, 0, m.byteLength);
        if ([...boxes(m, moov.body, moov.end)].some((b) => b.type === "trak" && kindOf(m, b) === "vide")) return true;
      }
      at += size;
    }
  } catch { /* not a file any program could read */ }
  return false;
}
/** Largest index read, far above that of a day of video. */
const INDEX_MAX = 256 << 20;
/** Sound whose sample sizes are written out. */
const KNOWN = ["mp4a", "alac", "Opus", "samr", "sawb", "ac-3"];
/** What stays of the sound track, and of each box how many bytes mean something: at most a number, or as many as its own lists take up. Its own notes don't stay. */
const list = (head, each) => (v, b) => head + each * v.getUint32(b.body + head - 4);
const TRACK = {
  tkhd: 96, edts: { elst: (v, b) => 8 + v.getUint32(b.body + 4) * (v.getUint8(b.body) === 1 ? 20 : 12) },
  mdia: { mdhd: 36, minf: { smhd: 8, stbl: { stts: list(8, 8), stsc: list(8, 12), stsz: (v, b) => (v.getUint32(b.body + 4) ? 12 : list(12, 4)(v, b)), stco: list(8, 4), co64: list(8, 8) } } },
};
/** The same for the description of the sound, whose boxes begin at another place in each version of it. */
const SETUP = {
  // Four bytes, then one description that gives its own length, seven bits at a time.
  esds: (v, b) => { let at = b.body + 5, n = 0, x; do { x = v.getUint8(at++); n = n * 128 + (x & 127); } while (x > 127); return at + n - b.body; },
  frma: 4, chan: list(12, 20), btrt: 12, alac: 28, dOps: (v, b) => (v.getUint8(b.body + 10) ? 13 + v.getUint8(b.body + 1) : 11), damr: 9, dac3: 3, srat: 8,
}, SETUP_AT = [36, 52, 72];
SETUP.wave = { frma: SETUP.frma, mp4a: 4, esds: SETUP.esds, alac: SETUP.alac };
/** A date with its time, as phones write it. */
const WHEN = /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d{1,9})?(Z|[+-]\d\d:?\d\d)$/;
const DATE = "com.apple.quicktime.creationdate", ANDROID = "com.android.version";

const text = (s) => new TextEncoder().encode(s);
const type = (v, at) => String.fromCharCode(...new Uint8Array(v.buffer, v.byteOffset + at, 4));
const no = (why) => { throw new Error(why); };
/** The boxes between two places in an index: {type, at, body, end}. */
function* boxes(v, from, to) {
  for (let at = from; at + 8 <= to;) {
    let size = v.getUint32(at), head = 8;
    if (size === 1 && at + 16 <= to) { size = Number(v.getBigUint64(at + 8)); head = 16; } else if (size === 0) size = to - at;
    if (size < head || at + size > to) no("a box doesn't fit");
    yield { type: type(v, at + 4), at, body: at + head, end: at + size }; at += size;
  }
}
const child = (v, box, ...path) => path.reduce((b, name) => b && [...boxes(v, b.body, b.end)].find((x) => x.type === name), box);
const body = (v, box) => new Uint8Array(v.buffer, v.byteOffset + box.body, box.end - box.body);
/** A new box. `kind` is its four letters, or a number. */
function box(kind, ...parts) {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 8)), v = new DataView(out.buffer); let at = 8;
  v.setUint32(0, out.length); if (typeof kind === "number") v.setUint32(4, kind); else out.set(text(kind), 4);
  for (const p of parts) { out.set(p, at); at += p.length; }
  return out;
}
/** Says what a track holds, and nothing else. */
const handler = (kind) => box("hdlr", new Uint8Array(8), text(kind), new Uint8Array(13));
/** The description of the sound without foreign boxes in it. */
function described(v, stsd) {
  const [entry] = boxes(v, stsd.body + 8, stsd.end), at = SETUP_AT[v.getUint16(entry.at + 16)]; if (!at || entry.at + at > entry.end) no("its kind of sound isn't known here");
  const bytes = body(v, { body: entry.body, end: entry.at + at }), setup = [...boxes(v, entry.at + at, entry.end)].filter((b) => b.type in SETUP).map((b) => only(v, b, SETUP[b.type]));
  return box("stsd", new Uint8Array([0, 0, 0, 0, 0, 0, 0, 1]), box(entry.type, bytes, ...setup));
}
/** A copy of a box with only what `want` names in it. */
function only(v, b, want) {
  if (typeof want !== "object") { const n = typeof want === "number" ? Math.min(want, b.end - b.body) : want(v, b); return box(b.type, b.body + n <= b.end ? body(v, { body: b.body, end: b.body + n }) : no("a list in the index doesn't fit")); }
  const inner = [...boxes(v, b.body, b.end)], kept = inner.filter((x) => x.type in want).map((x) => only(v, x, want[x.type]));
  if (b.type === "mdia") kept.splice(1, 0, handler("soun"));
  if (b.type === "stbl") kept.unshift(described(v, inner.find((x) => x.type === "stsd")));
  if (b.type === "minf") kept.splice(-1, 0, box("dinf", box("dref", new Uint8Array([0, 0, 0, 0, 0, 0, 0, 1]), box("url ", new Uint8Array([0, 0, 0, 1])))));
  return box(b.type, ...kept);
}

/** What kind of file it is, of the kinds there are: the list could hold any other text. */
const BRAND = /^(isom|iso[2-9]|mp4[12]|mp71|avc1|M4[ABPV] |qt  |3g[p2][0-9a-z]|MSNV|dash|cmf[c2])$/;
function brand(v, head) {
  const all = []; for (let at = head; at + 4 <= v.byteLength; at += 4) if (at !== head + 4 && BRAND.test(type(v, at))) all.push(type(v, at));
  return box("ftyp", text(all[0] || "isom"), new Uint8Array(4), ...(all.length ? [...new Set(all)] : ["isom"]).map(text));
}

/** Whether a track is turned on. */
const on = (v, trak) => { const b = child(v, trak, "tkhd"); return !b || (v.getUint8(b.body + 3) & 1) === 1; };
const kindOf = (v, trak) => { const b = child(v, trak, "mdia", "hdlr"); return b && type(v, b.body + 8); };

/** Where the pieces of a track lie in the file, and where its index says so: {codec, even, pieces: [[from, to]], table, wide}. `even` is the one size given for all samples, or 0. */
function track(v, trak) {
  const list = child(v, trak, "mdia", "minf", "stbl"); if (!list) no("a track has no index");
  const [entry, chunks, sizes, narrow, wide] = ["stsd", "stsc", "stsz", "stco", "co64"].map((t) => child(v, list, t)), table = narrow || wide;
  if (!entry || !chunks || !sizes || !table) no("a track's index has gaps");
  const even = v.getUint32(sizes.body + 4), count = v.getUint32(table.body + 4), runs = v.getUint32(chunks.body + 4), samples = v.getUint32(sizes.body + 8), pieces = [];
  // A list longer than its box would be read on from whatever comes after it.
  const fits = (b, head, each, n) => b.body + head + each * n <= b.end || no("a list in the index doesn't fit");
  fits(sizes, 12, 4, even ? 0 : samples); fits(chunks, 8, 12, runs); fits(table, 8, narrow ? 4 : 8, count);
  let run = 0, sample = 0;
  for (let i = 0; i < count; i++) {
    while (run + 1 < runs && v.getUint32(chunks.body + 8 + 12 * (run + 1)) <= i + 1) run++;
    const n = runs ? Math.min(v.getUint32(chunks.body + 12 + 12 * run), samples - sample) : 0;
    let size = even * n;
    if (even) sample += n; else for (const last = sample + n; sample < last; sample++) size += v.getUint32(sizes.body + 12 + 4 * sample);
    const from = narrow ? v.getUint32(table.body + 8 + 4 * i) : Number(v.getBigUint64(table.body + 8 + 8 * i));
    pieces.push([from, from + size]);
  }
  if (sample !== samples) no("a track's index doesn't add up");
  return { codec: type(v, entry.body + 12), even, pieces, table, wide: !narrow };
}

/** Whether every piece of the sound lies among the file's contents, `data`, and apart from every piece of `others`. */
function apart(sound, others, data) {
  const all = [...sound.map((p) => [...p, true]), ...others.map((p) => [...p, false])].filter(([a, b]) => b > a).sort((a, b) => a[0] - b[0]);
  const reach = [0, 0]; // how far the others and the sound go so far
  return all.every(([from, to, mine]) => { const clear = from >= reach[mine ? 0 : 1]; reach[+mine] = Math.max(reach[+mine], to); return clear && (!mine || data.some(([a, b]) => from >= a && to <= b)); });
}

/** Browsers read 31 February as 3 March. */
const realDay = (said) => { const day = said.slice(0, 10), t = Date.parse(`${day}T00:00Z`); return t === t && new Date(t).toISOString().slice(0, 10) === day; };

/** The date and maker's mark in one list of notes, as {date, android}. */
function read(v, meta) {
  // MP4 puts four bytes ahead of the boxes in it, QuickTime doesn't.
  for (const skip of [0, 4]) {
    try {
      const inner = { body: meta.body + skip, end: meta.end }, keys = child(v, inner, "keys"), values = child(v, inner, "ilst"); if (!keys) continue;
      const names = [...boxes(v, keys.body + 8, keys.end)].map((b) => new TextDecoder().decode(body(v, b))), n = names.indexOf(DATE) + 1;
      const item = n > 0 && values && [...boxes(v, values.body, values.end)].find((b) => v.getUint32(b.at + 4) === n), data = item && child(v, item, "data");
      const said = data ? new TextDecoder().decode(body(v, data).subarray(8)) : "";
      return { date: WHEN.test(said) && Date.parse(said.replace(/([+-]\d\d)(\d\d)$/, "$1:$2")) && realDay(said) ? new Uint8Array([0, 0, 0, 1, 0, 0, 0, 0, ...text(said)]) : null, android: names.some((x) => x.startsWith("com.android.")) };
    } catch { /* not laid out this way */ }
  }
  return {};
}
/** Only the notes that say when the video was made, in a list of their own. */
function notes(v, top) {
  const lists = top.flatMap((b) => { if (b.type === "meta") return [b]; try { return b.type === "udta" ? [child(v, b, "meta")].filter(Boolean) : []; } catch { return []; } }).map((b) => read(v, b));
  const date = lists.find((l) => l.date)?.date, all = [...(date ? [[DATE, date]] : []), ...(lists.some((l) => l.android) ? [[ANDROID, new Uint8Array(8)]] : [])];
  if (!all.length) return [];
  const count = new Uint8Array([0, 0, 0, 0, 0, 0, 0, all.length]);
  return [box("udta", box("meta", new Uint8Array(4), box("hdlr", new Uint8Array(8), text("mdta"), new Uint8Array(13)), box("keys", count, ...all.map(([k]) => box("mdta", text(k)))), box("ilst", ...all.map(([, x], i) => box(i + 1, box("data", x))))))];
}

/** The file with only its first sound track. Throws, with `silent` when there is no sound, when the picture can't be left out: then nothing may be sent unless the person says so. */
export async function soundOnly(file) {
  const by = await container(file);
  if (!isVideo(file) && !await hidden(file, by)) return file;
  if (by !== "mp4" && !(by === null && MP4.test(file.name))) return webmSound(file);
  let kind = null, index = null, pieces = false; const data = [];
  for (let at = 0; at + 8 <= file.size;) {
    const v = new DataView(await file.slice(at, at + 16).arrayBuffer()), name = type(v, 4); let size = v.getUint32(0), head = 8;
    if (size === 1 && v.byteLength === 16) { size = Number(v.getBigUint64(8)); head = 16; } else if (size === 0) size = file.size - at;
    if (size < head || at + size > file.size) no("the file is cut short");
    if (name === "moof") pieces = true;
    if (name === "ftyp") kind = brand(new DataView(await file.slice(at, at + Math.min(size, 256)).arrayBuffer()), head);
    if (name === "mdat") data.push([at + head, at + size]);
    if (name === "moov") { if (size > INDEX_MAX) no("its index is too big"); index = [at, at + size]; }
    at += size;
  }
  if (!index) no("it has no index");
  const v = new DataView(await file.slice(...index).arrayBuffer()), [moov] = boxes(v, 0, v.byteLength), all = [...boxes(v, moov.body, moov.end)], traks = all.filter((b) => b.type === "trak");
  const pictures = traks.filter((t) => kindOf(v, t) === "vide"), sounds = traks.filter((t) => kindOf(v, t) === "soun"), kept = sounds.find((t) => on(v, t)) || sounds[0]; // players skip a track that is turned off, such as a commentary
  if (!traks.length) no("it has no tracks");
  if (!kept) throw Object.assign(new Error("it has no sound"), { silent: true });
  if (!data.some(([a, b]) => b > a)) throw Object.assign(new Error("it holds no sound"), { silent: true });
  if (pieces || all.some((b) => b.type === "mvex")) no("it is stored in fragments");
  const sound = track(v, kept), total = sound.pieces.reduce((n, [from, to]) => n + to - from, 0);
  if (!total) throw Object.assign(new Error("its sound is empty"), { silent: true });
  if (!KNOWN.includes(sound.codec) || sound.even || !sound.pieces.length) no("its kind of sound isn't known here"); // one size for all may count frames, not bytes
  if (!apart(sound.pieces, traks.filter((t) => t !== kept).flatMap((t) => track(v, t).pieces), data)) no("its index can't be right");
  // The picture's track stays as an empty "skip" box, which readers pass over. The engine looks there to know that this was a video.
  const make = () => box("moov", ...all.filter((b) => b.type === "mvhd").map((b) => only(v, b, 112)), only(v, kept, TRACK), ...pictures.map(() => box("skip", box("mdia", handler("vide")))), ...notes(v, all));
  let at = (kind?.length || 0) + make().length + 8;
  if (at + total > 0xffffffff) no("its sound is too big");
  const parts = [];
  sound.pieces.forEach(([from, to], i) => {
    if (sound.wide) v.setBigUint64(sound.table.body + 8 + 8 * i, BigInt(at)); else v.setUint32(sound.table.body + 8 + 4 * i, at);
    at += to - from;
    const last = parts.at(-1); if (last?.[1] === from) last[1] = to; else parts.push([from, to]);
  });
  const head = new Uint8Array(8); new DataView(head.buffer).setUint32(0, total + 8); head.set(text("mdat"), 4);
  const out = new File([...(kind ? [kind] : []), make(), head, ...parts.map(([from, to]) => file.slice(from, to))], file.name, { type: "audio/mp4", lastModified: file.lastModified });
  if (file.webkitRelativePath) Object.defineProperty(out, "webkitRelativePath", { value: file.webkitRelativePath });
  return out;
}
