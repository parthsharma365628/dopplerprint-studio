// The sound of a phone video without its picture, so that a video of gigabytes sends, plays and is kept like a voice memo. Nothing is decoded: the bytes of
// the sound are copied, and the file's own notes, such as when it was made, stay as they are.

/** Files that can hold a video this can take the sound out of. */
export const isVideo = (f) => /\.(mp4|mov|m4v|3gp|3g2)$/i.test(f.name) && !/^audio\//.test(f.type);
/** Largest index read, far above that of a day of video. */
const INDEX_MAX = 256 << 20;
/** Sound whose sample sizes are written out. Others are sent with their picture. */
const KNOWN = ["mp4a", "alac", "Opus", "samr", "sawb", "ac-3"];

const type = (v, at) => String.fromCharCode(...new Uint8Array(v.buffer, v.byteOffset + at, 4));
/** The boxes between two places in an index: {type, at, body, end}. */
function* boxes(v, from, to) {
  for (let at = from; at + 8 <= to;) {
    let size = v.getUint32(at), head = 8;
    if (size === 1 && at + 16 <= to) { size = Number(v.getBigUint64(at + 8)); head = 16; } else if (size === 0) size = to - at;
    if (size < head || at + size > to) throw new Error("a box doesn't fit");
    yield { type: type(v, at + 4), at, body: at + head, end: at + size }; at += size;
  }
}
const child = (v, box, ...path) => path.reduce((b, name) => b && [...boxes(v, b.body, b.end)].find((x) => x.type === name), box);

/** Where the pieces of a sound track lie in the file, and where its index says so: {pieces: [[from, to]], table, wide}. */
function track(v, trak) {
  const media = child(v, trak, "mdia"), kind = media && child(v, media, "hdlr"), list = media && child(v, media, "minf", "stbl");
  if (!list || !kind || type(v, kind.body + 8) !== "soun") return null;
  const [entry, chunks, sizes, narrow, wide] = ["stsd", "stsc", "stsz", "stco", "co64"].map((t) => child(v, list, t)), table = narrow || wide;
  if (!entry || !chunks || !sizes || !table || !KNOWN.includes(type(v, entry.body + 12)) || v.getUint32(sizes.body + 4)) return null; // one size for all may count frames, not bytes
  const count = v.getUint32(table.body + 4), runs = v.getUint32(chunks.body + 4), samples = v.getUint32(sizes.body + 8), pieces = [];
  let run = 0, sample = 0;
  for (let i = 0; i < count; i++) {
    while (run + 1 < runs && v.getUint32(chunks.body + 8 + 12 * (run + 1)) <= i + 1) run++;
    let size = 0;
    for (let n = v.getUint32(chunks.body + 12 + 12 * run); n > 0 && sample < samples; n--) size += v.getUint32(sizes.body + 12 + 4 * sample++);
    const from = wide ? Number(v.getBigUint64(table.body + 8 + 8 * i)) : v.getUint32(table.body + 8 + 4 * i);
    pieces.push([from, from + size]);
  }
  return sample === samples && count > 0 ? { pieces, table, wide: !narrow } : null;
}

/** The file with only its first sound track, or the file itself when that can't be done safely. */
export async function soundOnly(file) {
  if (!isVideo(file)) return file;
  try {
    let kind = null, index = null;
    for (let at = 0; at + 8 <= file.size;) {
      const v = new DataView(await file.slice(at, at + 16).arrayBuffer()), name = type(v, 4); let size = v.getUint32(0);
      if (size === 1) size = Number(v.getBigUint64(8)); else if (size === 0) size = file.size - at;
      if (size < 8 || at + size > file.size || name === "moof") return file; // cut short, or made of pieces: the engine reads what is there
      if (name === "ftyp") kind = file.slice(at, at + size);
      if (name === "moov") { if (size > INDEX_MAX) return file; index = [at, at + size]; }
      at += size;
    }
    if (!index) return file;
    const bytes = await file.slice(...index).arrayBuffer(), v = new DataView(bytes), [moov] = boxes(v, 0, v.byteLength), all = [...boxes(v, moov.body, moov.end)], traks = all.filter((b) => b.type === "trak");
    if (all.some((b) => b.type === "mvex")) return file;
    let sound = null, kept = null;
    for (const t of traks) if ((sound = track(v, t))) { kept = t; break; }
    if (!sound || traks.length === 1 || sound.pieces.some(([, to]) => to > file.size)) return file;
    // The other tracks stay in the index under the name "skip", which readers pass over. The engine looks there to know that this was a video.
    for (const t of traks) if (t !== kept) new Uint8Array(bytes, t.at + 4, 4).set(new TextEncoder().encode("skip"));
    const total = sound.pieces.reduce((n, [from, to]) => n + to - from, 0); let at = (kind?.size || 0) + bytes.byteLength + 8;
    if (at + total > 0xffffffff) return file;
    const parts = [];
    sound.pieces.forEach(([from, to], i) => {
      if (sound.wide) v.setBigUint64(sound.table.body + 8 + 8 * i, BigInt(at)); else v.setUint32(sound.table.body + 8 + 4 * i, at);
      at += to - from;
      const last = parts.at(-1); if (last?.[1] === from) last[1] = to; else parts.push([from, to]);
    });
    const head = new DataView(new ArrayBuffer(8)); head.setUint32(0, total + 8); new Uint8Array(head.buffer, 4).set(new TextEncoder().encode("mdat"));
    const out = new File([...(kind ? [kind] : []), bytes, head.buffer, ...parts.map(([from, to]) => file.slice(from, to))], file.name, { type: "audio/mp4", lastModified: file.lastModified });
    if (file.webkitRelativePath) Object.defineProperty(out, "webkitRelativePath", { value: file.webkitRelativePath });
    return out;
  } catch (e) { console.warn("video:", e.message); return file; }
}
