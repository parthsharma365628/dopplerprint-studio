// A WebM or MKV that holds only sound, without its notes. Nothing moves: what is left out becomes empty filler of the same length.

const EBML = 0x1a45dfa3, SEGMENT = 0x18538067, INFO = 0x1549a966, TRACKS = 0x1654ae6b, TRACK = 0xae, NUMBER = 0xd7, TYPE = 0x83, CLUSTER = 0x1f43b675, GROUP = 0xa0, BLOCK = 0xa3, LATER = 0xa1, SOUND = 2, DOCTYPE = 0x4282, CODEC = 0x86, SETUP = 0x63a2;
/** What stays in each part. All else (tags, attached files, chapters, titles, names, the app that made it, filler) goes. */
const KEEP = {
  [SEGMENT]: [0x114d9b74, INFO, TRACKS, CLUSTER, 0x1c53bb6b],
  [EBML]: [0x4286, 0x42f7, 0x42f2, 0x42f3, DOCTYPE, 0x4287, 0x4285],
  // Where the other parts are, for players that jump.
  [0x114d9b74]: [0x4dbb], 0x4dbb: [0x53ab, 0x53ac],
  [0x1c53bb6b]: [0xbb], 0xbb: [0xb3, 0xb7], 0xb7: [0xf7, 0xf1, 0xf0, 0x5378, 0xb2],
  [INFO]: [0x2ad7b1, 0x4489, 0x4461],
  // Its time, where it lies, how long the last one was, and the sound itself.
  [CLUSTER]: [0xe7, 0xa7, 0xab, BLOCK, GROUP],
  [GROUP]: [LATER, 0x9b, 0xfb, 0x75a2],
  [TRACKS]: [TRACK],
  // Number, uid, type, flags, durations, codec and its set-up, sound.
  [TRACK]: [NUMBER, 0x73c5, TYPE, 0xb9, 0x88, 0x55aa, 0x9c, 0x6de7, 0x6df8, 0x23e383, 0x55ee, CODEC, SETUP, 0x56aa, 0x56bb, 0xe1],
  0xe1: [0xb5, 0x78b5, 0x9f, 0x6264, 0x52f1],
};
/** Longest number. All that stays and is neither sound nor listed in `inside` is one. */
const WORD = 8;
/** What a part may hold more than one of. A second one of anything else goes. A second list of tracks is read too: a picture in it means that there is picture among the blocks. */
const MANY = [TRACKS, CLUSTER, GROUP, BLOCK, TRACK, 0x4dbb, 0xbb, 0xb7, 0xfb];
const OPEN = [SEGMENT, CLUSTER], no = (why) => { throw new Error(why); };

/** Reads a file a stretch at a time, so that a long recording isn't held whole. */
export function reader(file) {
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

const said = (b) => String.fromCharCode(...b);
/**
 * Where the set-up of the sound holds more than a player needs, as [[from, to, what goes there instead]]. Nothing may move, so
 * the rest is zeros. Throws for a set-up too long to be one.
 */
function spare(codec, b) {
  if (codec === "A_OPUS") {
    // With more than two channels comes a list of which is which: none has a number over theirs but 255, a silent one.
    if (b.length < 19 || said(b.subarray(0, 8)) !== "OpusHead" || b[18] && (b[9] > 8 || b.subarray(21, 21 + b[9]).some((x) => x >= b[9] && x < 255))) no("its sound's set-up can't be read");
    const n = b[18] ? 21 + b[9] : 19; return b.length > n ? [[n, b.length, new Uint8Array(b.length - n)]] : []; }
  if (codec === "A_VORBIS") {
    // Three parts: the sound's kind, a list of notes, and the tables. The list becomes one long empty name.
    if (b[0] !== 2 || b[1] > 254 || b[2] > 254) no("its kind of sound isn't known here");
    const from = 3 + b[1], n = b[2]; if (n < 16 || from + n > b.length || said(b.subarray(from + 1, from + 7)) !== "vorbis") no("its kind of sound isn't known here");
    const empty = new Uint8Array(n); empty.set(b.subarray(from, from + 7)); new DataView(empty.buffer).setUint32(7, n - 16, true); empty[n - 1] = 1;
    return [[from, from + n, empty]];
  }
  // A few numbers in AAC; FLAC has a head of fixed length, behind which its notes would come.
  if (b.length > (codec === "A_FLAC" && said(b.subarray(0, 4)) === "fLaC" ? 42 : 8)) no("its sound's set-up is too long");
  return [];
}

/** Whether a WebM or MKV has a track that isn't sound, or one that doesn't say. All of it is gone through: a list of tracks may come again later. */
export async function webmPicture(file) {
  const bytes = reader(file); let whole = await element(bytes, 0, file.size), sound = false;
  // Filler or a checksum may come first.
  while (whole.id !== SEGMENT) { if (whole.end >= file.size) return false; whole = await element(bytes, whole.end, file.size); }
  const each = async (part, wanted, then) => { for (let at = part.body; at < part.end;) { const e = await element(bytes, at, part.end); if (e.id === wanted) await then(e); at = e.end; } };
  let picture = false;
  for (let at = whole.body, end = whole.end ?? file.size; at < end && !picture;) {
    const e = await element(bytes, at, end);
    if (e.id === CLUSTER && !sound) return true; // of what, nothing has said
    if (e.id === TRACKS) await each(e, TRACK, async (track) => {
      const types = []; await each(track, TYPE, async (t) => { types.push((await bytes(t.body, t.end - t.body)).at(-1)); });
      if (types.length === 1 && types[0] === SOUND) sound = true; else picture = true;
    });
    // One without a length is gone through part by part.
    at = e.end ?? e.body;
  }
  return picture;
}

/** The file without its notes, or the file itself when it has none. Throws when it holds anything but sound, or can't be read through. */
export async function webmSound(file) {
  const bytes = reader(file), types = [], numbers = [], heard = new Set(), out = [], value = (b) => b.reduce((x, y) => x * 256 + y, 0);
  // Goes through a part and gives where it ended. A cluster without a length lasts until something that can't be in one.
  const inside = async (part, from, limit, open) => {
    let type = null, number = null, codec = null, setup = null, at = from; const seen = new Set();
    while (at < limit) {
      const e = await element(bytes, at, limit); if (open && e.id > 0xffffff) return at;
      const again = seen.has(e.id) && !MANY.includes(e.id) && ![TYPE, NUMBER, CODEC, SETUP, LATER].includes(e.id); seen.add(e.id);
      if (again || !KEEP[part].includes(e.id)) { if (e.end === null) no("an element doesn't end"); out.push([at, e.end]); }
      else if (e.id === TYPE) type = type !== null ? no("a track says twice what it holds") : value(await bytes(e.body, e.end - e.body));
      else if (e.id === NUMBER) number = number !== null ? no("a track says twice which one it is") : value(await bytes(e.body, e.end - e.body));
      else if (e.id === BLOCK || e.id === LATER) {
        // Which track it is for comes first, then two bytes of time and one of flags, then the sound.
        const b = await bytes(e.body, Math.min(8, e.end - e.body)), n = Math.clz32(b[0] || 0) - 23;
        if (n <= 8 && e.end - e.body > n + 3) heard.add([...b.subarray(1, n)].reduce((x, y) => x * 256 + y, b[0] & (0xff >> n)));
      }
      else if (e.id === DOCTYPE) { if (e.end - e.body > 16 || !/^(webm|matroska)\0*$/.test(said(await bytes(e.body, e.end - e.body)))) no("this kind of video can't be taken apart here"); }
      else if (e.id === CODEC ? codec !== null : e.id === SETUP && setup) no("a track says twice how its sound is written");
      else if (e.id === CODEC) codec = /^A_[A-Z0-9_/.]{1,30}$/.test(said(await bytes(e.body, Math.min(40, e.end - e.body)))) ? said(await bytes(e.body, e.end - e.body)) : "";
      else if (e.id === SETUP) setup = [e.body, e.end];
      else if (KEEP[e.id]) { at = await inside(e.id, e.body, e.end ?? limit, e.end === null); continue; }
      else if (e.end - e.body > WORD) out.push([at, e.end]);
      at = e.end;
    }
    if (part === TRACK && type === SOUND) {
      if (codec === "") no("its kind of sound isn't known here");
      if (setup) { const from = setup[0], b = await bytes(from, setup[1] - from), room = spare(codec, b); for (const [x, y, put] of room) out.push([from + x, from + y, put]); }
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
  for (const [from, to, put] of out.sort((a, b) => a[0] - b[0])) { parts.push(file.slice(at, from), put || filler(to - from)); at = to; }
  return new File([...parts, file.slice(at)], file.name, { type: file.type, lastModified: file.lastModified });
}
