// Files and folders dropped on the page, and which of them are sound.

const SOUND = /\.(wav|wave|mp3|mp2|flac|ogg|oga|opus|m4a|aac|mp4|mov|m4v|3gp|3g2|webm|mkv|caf|aiff?|rf64)$/i;
/** Most files read out of a dropped folder, so that a whole disk dropped by mistake ends. */
export const MOST = 5000;

/** `{sounds, others}`: the sound files, and how many others there were. Files the system hides, such as ._walk.wav from a Mac, count as neither. */
export function soundFiles(files) {
  const seen = files.filter((f) => !f.name.startsWith(".") && !/^(thumbs\.db|desktop\.ini)$/i.test(f.name)), sounds = seen.filter((f) => SOUND.test(f.name) || /^audio\//.test(f.type));
  return { sounds: sounds.sort((a, b) => (a.webkitRelativePath || a.name).localeCompare(b.webkitRelativePath || b.name, "en", { numeric: true })), others: seen.length - sounds.length };
}

/** What was dropped: `{folder, files}`, where `files` is a promise of `{files, cut}`: every file, those in folders too, and whether the limit ended the reading. Must be called while the event is handled. */
export function dropped(data) {
  const plain = [...data.files], entries = [...data.items].filter((x) => x.kind === "file").map((x) => x.webkitGetAsEntry?.()).filter(Boolean), folder = entries.some((e) => e.isDirectory);
  const all = async () => { const out = []; for (const e of entries) await fromEntry(e, out); return { files: out.slice(0, MOST), cut: out.length > MOST }; };
  return { folder, files: folder ? all() : Promise.resolve({ files: plain, cut: false }) };
}

/* Reading folders is from file-selector 5.0.3 (https://github.com/react-dropzone/file-selector), cut down, one at a time and with a limit.
   MIT License. Copyright (c) 2020 Roland Groza. The full text is in vendor/file-selector-LICENSE.txt. */
async function fromEntry(entry, out) {
  if (out.length > MOST) return;
  // One that can't be read is left out, and the others still count.
  if (!entry.isDirectory) { const f = await new Promise((resolve) => { entry.file(resolve, () => resolve(null)); }); if (f) out.push(f); return; }
  const reader = entry.createReader();
  // A reader gives a folder in batches, and an empty one at the end.
  for (;;) {
    const batch = await new Promise((resolve) => { reader.readEntries(resolve, () => resolve([])); });
    if (!batch.length || out.length > MOST) return;
    for (const e of batch) await fromEntry(e, out);
  }
}
