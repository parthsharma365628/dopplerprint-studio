// A WebM or MKV that holds only sound, without its notes. Nothing moves: what is left out becomes empty filler of the same length.

const EBML = 0x1a45dfa3, SEGMENT = 0x18538067, INFO = 0x1549a966, TRACKS = 0x1654ae6b, TRACK = 0xae, NUMBER = 0xd7, TYPE = 0x83, CLUSTER = 0x1f43b675, GROUP = 0xa0, BLOCK = 0xa3, LATER = 0xa1, SOUND = 2;
/** What stays in each part. All else (tags, attached files, chapters, titles, names, the app that made it, filler) goes. */
const KEEP = {
  [SEGMENT]: [0x114d9b74, INFO, TRACKS, CLUSTER, 0x1c53bb6b],
  [EBML]: [0x4286, 0x42f7, 0x42f2, 0x42f3, 0x4282, 0x4287, 0x4285],
  [INFO]: [0x2ad7b1, 0x4489, 0x4461],
  // Its time, where it lies, how long the last one was, and the sound itself.
  [CLUSTER]: [0xe7, 0xa7, 0xab, BLOCK, GROUP],
  [GROUP]: [LATER, 0x9b, 0xfb, 0x75a2],
  [TRACKS]: [TRACK],
  // Number, uid, type, flags, durations, packing, codec and its set-up, sound.
  [TRACK]: [NUMBER, 0x73c5, TYPE, 0xb9, 0x88, 0x55aa, 0x9c, 0x6de7, 0x6df8, 0x23e383, 0x55ee, 0x22b59c, 0x6d80, 0x86, 0x63a2, 0x56aa, 0x56bb, 0xe1],
};
const OPEN = [SEGMENT, CLUSTER], no = (why) => { throw new Error(why); };

/** Reads a file a stretch at a time, so that a long recording isn't held whole. */
function reader(file) {
  let from = 0, held = new Uint8Array(0);
  return async (at, n) => {
    if (at < from || at + n > from + held.length) { from = at; held = new Uint8Array(await file.slice(at, at + Math.max(n, 1 << 20)).arrayBuffer()); }
    return held.subarray(at - from, at - from + n);
  };
}

/** The element at `at`: {id, body, end}. `end` is null when it doesn't say how long it is, as in a live recording. */
async function element(bytes, at, limit) {
  const b = await bytes(at, 12), idLength = Math.clz32(b[0] || 0) - 23, sizeLength = Math.clz32(b[idLength] || 0) - 23;
  if (!(idLength <= 4) || !(sizeLength <= 8) || b.length < idLength + sizeLength) no("an element can't be read");
  const number = (from, n, first) => { let x = first; for (let i = 1; i < n; i++) x = x * 256 + b[from + i]; return x; };
  const id = number(0, idLength, b[0]), low = b[idLength] & (0xff >> sizeLength), size = number(idLength, sizeLength, low), body = at + idLength + sizeLength;
  const open = low === (0xff >> sizeLength) && b.subarray(idLength + 1, idLength + sizeLength).every((x) => x === 255);
  if (open ? !OPEN.includes(id) : body + size > limit) no("an element doesn't fit");
  return { id, body, end: open ? null : body + size };
}

/** Filler `n` bytes long. */
function filler(n) {
  const out = new Uint8Array(n); out[0] = 0xec;
  if (n < 9) out[1] = 0x80 | (n - 2); else { out[1] = 1; let left = n - 9; for (let i = 8; i > 1; i--) { out[i] = left % 256; left = Math.floor(left / 256); } }
  return out;
}

/** The file without its notes, or the file itself when it has none. Throws when it holds anything but sound, or can't be read through. */
export async function webmSound(file) {
  const bytes = reader(file), types = [], numbers = [], heard = new Set(), out = [], value = (b) => b.reduce((x, y) => x * 256 + y, 0);
  // Goes through a part and gives where it ended. A cluster without a length lasts until something that can't be in one.
  const inside = async (part, from, limit, open) => {
    let type = null, number = null, at = from;
    while (at < limit) {
      const e = await element(bytes, at, limit); if (open && e.id > 0xffffff) return at;
      if (!KEEP[part].includes(e.id)) { if (e.end === null) no("an element doesn't end"); out.push([at, e.end]); }
      else if (e.id === TYPE) type = type !== null ? no("a track says twice what it holds") : value(await bytes(e.body, e.end - e.body));
      else if (e.id === NUMBER) number = number !== null ? no("a track says twice which one it is") : value(await bytes(e.body, e.end - e.body));
      else if (e.id === BLOCK || e.id === LATER) {
        // Which track it is for comes first, then two bytes of time and one of flags, then the sound.
        const b = await bytes(e.body, Math.min(8, e.end - e.body)), n = Math.clz32(b[0] || 0) - 23;
        if (n <= 8 && e.end - e.body > n + 3) heard.add([...b.subarray(1, n)].reduce((x, y) => x * 256 + y, b[0] & (0xff >> n)));
      }
      else if (KEEP[e.id]) { at = await inside(e.id, e.body, e.end ?? limit, e.end === null); continue; }
      at = e.end;
    }
    if (part === TRACK) { types.push(type); numbers.push(number); }
    return at;
  };
  const head = await element(bytes, 0, file.size); if (head.id !== EBML) no("this kind of video can't be taken apart here"); await inside(EBML, head.body, head.end);
  for (let at = head.end; at < file.size;) {
    const e = await element(bytes, at, file.size), end = e.end ?? file.size;
    if (e.id === SEGMENT) await inside(SEGMENT, e.body, end); else out.push([at, end]);
    at = end;
  }
  if (!types.length || types.some((t) => t !== SOUND)) no("it doesn't hold sound alone");
  if (!numbers.some((n) => (n === null ? heard.size : heard.has(n)))) throw Object.assign(new Error("its sound is empty"), { silent: true });
  if (!out.length) return file;
  const parts = []; let at = 0;
  for (const [from, to] of out) { parts.push(file.slice(at, from), filler(to - from)); at = to; }
  return new File([...parts, file.slice(at)], file.name, { type: file.type, lastModified: file.lastModified });
}
