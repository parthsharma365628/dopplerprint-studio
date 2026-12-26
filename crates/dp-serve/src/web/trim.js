// Cutting a recording down to the part with aircraft, before it is uploaded.

const RATE = 48000;

/** Samples `a` to `b` of all channels in one: their mean, or the loudest one where they cancel each other out, as the engine does it. */
export function mono(buf, a = 0, b = buf.length) {
  const n = buf.numberOfChannels, x = new Float32Array(Math.max(0, b - a)), energy = (c) => c.reduce((s, v) => s + v * v, 0);
  const all = Array.from({ length: n }, (_, ch) => buf.getChannelData(ch).subarray(a, Math.max(a, b)));
  for (const c of all) for (let i = 0; i < x.length; i++) x[i] += c[i] / n;
  if (n < 2) return x;
  const each = all.map(energy), most = Math.max(...each);
  return energy(x) < 0.01 * most ? all[each.indexOf(most)] : x;
}

/** Seconds `from` to `to` of an audio file as a 16-bit mono WAV file. */
export async function cut(file, from, to, name = `${file.name.replace(/\.[^.]+$/, "")} (part).wav`) {
  const buf = await new OfflineAudioContext(1, 1, RATE).decodeAudioData(await file.arrayBuffer());
  const a = Math.max(0, Math.round(from * RATE)), b = Math.min(buf.length, Math.round(to * RATE));
  return new File([wav(mono(buf, a, b), RATE)], name, { type: "audio/wav", lastModified: file.lastModified });
}

/* From audiobuffer-to-wav (https://github.com/Jam3/audiobuffer-to-wav), cut down to 16-bit mono.
   The MIT License (MIT). Copyright (c) 2015 Jam3. The full text is in vendor/audiobuffer-to-wav-LICENSE.txt. */
function wav(samples, rate) {
  const buffer = new ArrayBuffer(44 + samples.length * 2), view = new DataView(buffer);
  const text = (at, s) => { for (let i = 0; i < s.length; i++) view.setUint8(at + i, s.charCodeAt(i)); };
  text(0, "RIFF"); view.setUint32(4, 36 + samples.length * 2, true); text(8, "WAVE"); text(12, "fmt ");
  view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, 1, true); view.setUint32(24, rate, true);
  view.setUint32(28, rate * 2, true); view.setUint16(32, 2, true); view.setUint16(34, 16, true); text(36, "data"); view.setUint32(40, samples.length * 2, true);
  for (let i = 0; i < samples.length; i++) { const s = Math.max(-1, Math.min(1, samples[i])); view.setInt16(44 + i * 2, s < 0 ? s * 0x8000 : s * 0x7fff, true); }
  return buffer;
}
