// The sound of a phone video without its picture, so that a video of gigabytes sends, plays and is kept like a voice memo. Nothing is decoded: the bytes of
// the sound are copied. Of the file's own notes only the date it was made and whether Android made it go along, never the place, the device or a thumbnail.

import { webmSound } from "./webm.js";

const MP4 = /\.(mp4|mov|m4v|3gp|3g2)$/i, OTHER = /\.(webm|mkv|avi|wmv|mpe?g|mts|m2ts|ts|flv|ogv)$/i;
/** Files that can hold a video. */
export const isVideo = (f) => !/^audio\//.test(f.type) && (MP4.test(f.name) || OTHER.test(f.name) || /^video\//.test(f.type));
/** Largest index read, far above that of a day of video. */
const INDEX_MAX = 256 << 20;
/** Sound whose sample sizes are written out. */
const KNOWN = ["mp4a", "alac", "Opus", "samr", "sawb", "ac-3"];
/** What stays of the sound track, and of each box the most bytes that mean something. Its own notes don't stay. */
const TRACK = { tkhd: 96, edts: { elst: 0 }, mdia: { mdhd: 36, minf: { smhd: 8, stbl: { stts: 0, stsc: 0, stsz: 0, stco: 0, co64: 0, sgpd: 0, sbgp: 0 } } } };
/** What the description of the sound may hold, by where its boxes begin for each version of it. */
const SETUP = ["esds", "wave", "chan", "btrt", "alac", "dOps", "damr", "dac3", "srat"], SETUP_AT = [36, 52, 72];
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
  const bytes = body(v, { body: entry.body, end: entry.at + at }), setup = [...boxes(v, entry.at + at, entry.end)].filter((b) => SETUP.includes(b.type)).map((b) => box(b.type, body(v, b)));
  return box("stsd", new Uint8Array([0, 0, 0, 0, 0, 0, 0, 1]), box(entry.type, bytes, ...setup));
}
/** A copy of a box with only what `want` names in it. */
function only(v, b, want) {
  if (typeof want === "number") return box(b.type, body(v, want ? { body: b.body, end: Math.min(b.end, b.body + want) } : b));
  const inner = [...boxes(v, b.body, b.end)], kept = inner.filter((x) => x.type in want).map((x) => only(v, x, want[x.type]));
  if (b.type === "mdia") kept.splice(1, 0, handler("soun"));
  if (b.type === "stbl") kept.unshift(described(v, inner.find((x) => x.type === "stsd")));
  if (b.type === "minf") kept.splice(-1, 0, box("dinf", box("dref", new Uint8Array([0, 0, 0, 0, 0, 0, 0, 1]), box("url ", new Uint8Array([0, 0, 0, 1])))));
  return box(b.type, ...kept);
}
/** Whether one piece of a fragmented file's index says only where samples are. */
function plainPiece(v) {
  const [moof] = boxes(v, 0, v.byteLength);
  return [...boxes(v, moof.body, moof.end)].every((b) => b.type === "mfhd" || (b.type === "traf" && [...boxes(v, b.body, b.end)].every((x) => ["tfhd", "tfdt", "trun", "sbgp", "sgpd"].includes(x.type))));
}
/** Whether sound that has to be sent as it lies carries nothing but itself: every box is one of these, and all tracks are sound. */
function bare(v, moov, top) {
  const inside = (b, names) => [...boxes(v, b.body, b.end)].every((x) => names.includes(x.type));
  return top.every((x) => ["ftyp", "styp", "sidx", "moov", "moof", "mdat", "mfra", "wide"].includes(x)) && inside(moov, ["mvhd", "trak", "mvex"])
    && [...boxes(v, moov.body, moov.end)].filter((b) => b.type === "trak").every((t) => kindOf(v, t) === "soun" && inside(t, ["tkhd", "edts", "mdia"]) && inside(child(v, t, "mdia"), ["mdhd", "hdlr", "minf"]) && inside(child(v, t, "mdia", "minf"), ["smhd", "dinf", "stbl"]));
}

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

/** The date and maker's mark in one list of notes, as {date, android}. */
function read(v, meta) {
  // MP4 puts four bytes ahead of the boxes in it, QuickTime doesn't.
  for (const skip of [0, 4]) {
    try {
      const inner = { body: meta.body + skip, end: meta.end }, keys = child(v, inner, "keys"), values = child(v, inner, "ilst"); if (!keys) continue;
      const names = [...boxes(v, keys.body + 8, keys.end)].map((b) => new TextDecoder().decode(body(v, b))), n = names.indexOf(DATE) + 1;
      const item = n > 0 && values && [...boxes(v, values.body, values.end)].find((b) => v.getUint32(b.at + 4) === n), data = item && child(v, item, "data");
      const said = data ? new TextDecoder().decode(body(v, data).subarray(8)) : "";
      return { date: WHEN.test(said) ? new Uint8Array([0, 0, 0, 1, 0, 0, 0, 0, ...text(said)]) : null, android: names.some((x) => x.startsWith("com.android.")) };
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

/** The file with only its first sound track, or the file itself when that is all it holds. Throws, with `silent` when there is no sound, when the picture can't be left out: then nothing may be sent unless the person says so. */
export async function soundOnly(file) {
  if (!isVideo(file)) return file;
  if (!MP4.test(file.name)) return webmSound(file);
  let kind = null, index = null, pieces = false; const data = [], top = []; let loose = false; // a piece with notes in it
  for (let at = 0; at + 8 <= file.size;) {
    const v = new DataView(await file.slice(at, at + 16).arrayBuffer()), name = type(v, 4); let size = v.getUint32(0), head = 8;
    if (size === 1 && v.byteLength === 16) { size = Number(v.getBigUint64(8)); head = 16; } else if (size === 0) size = file.size - at;
    if (size < head || at + size > file.size) no("the file is cut short");
    top.push(name);
    if (name === "moof") { pieces = true; if (size > INDEX_MAX) no("a piece of its index is too big"); loose ||= !plainPiece(new DataView(await file.slice(at, at + size).arrayBuffer())); }
    if (name === "ftyp") kind = file.slice(at, at + size);
    if (name === "mdat") data.push([at + head, at + size]);
    if (name === "moov") { if (size > INDEX_MAX) no("its index is too big"); index = [at, at + size]; }
    at += size;
  }
  if (!index) no("it has no index");
  const v = new DataView(await file.slice(...index).arrayBuffer()), [moov] = boxes(v, 0, v.byteLength), all = [...boxes(v, moov.body, moov.end)], traks = all.filter((b) => b.type === "trak");
  const pictures = traks.filter((t) => kindOf(v, t) === "vide"), kept = traks.find((t) => kindOf(v, t) === "soun");
  // Sound alone goes as it is only if it can't be rewritten and has nothing beside it.
  if (!pictures.length && kept && (pieces || all.some((b) => b.type === "mvex") || !KNOWN.includes(track(v, kept).codec) || track(v, kept).even) && !loose && bare(v, moov, top)) return file;
  if (!traks.length) no("it has no tracks");
  if (!kept) throw Object.assign(new Error("it has no sound"), { silent: true });
  if (pieces || all.some((b) => b.type === "mvex")) no("it is stored in fragments");
  const sound = track(v, kept), total = sound.pieces.reduce((n, [from, to]) => n + to - from, 0);
  if (!total) throw Object.assign(new Error("its sound is empty"), { silent: true });
  if (!KNOWN.includes(sound.codec) || sound.even || !sound.pieces.length) no("its kind of sound isn't known here"); // one size for all may count frames, not bytes
  if (!apart(sound.pieces, traks.filter((t) => t !== kept).flatMap((t) => track(v, t).pieces), data)) no("its index can't be right");
  // The picture's track stays as an empty "skip" box, which readers pass over. The engine looks there to know that this was a video.
  const make = () => box("moov", ...all.filter((b) => b.type === "mvhd").map((b) => only(v, b, 112)), only(v, kept, TRACK), ...pictures.map(() => box("skip", box("mdia", handler("vide")))), ...notes(v, all));
  let at = (kind?.size || 0) + make().length + 8;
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
