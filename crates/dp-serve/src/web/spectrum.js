// Spectrograms: the engine's PNG, or a quick one worked out in the browser before anything is uploaded.

const F_LO = 40, F_HI = 1000, ROWS = 220;

/** {gray: Uint8 rows top = high, w, h, t0, t1, lo, hi} from the engine's spectrogram.json. */
export async function fromEngine(s) {
  const bytes = Uint8Array.from(atob(s.png_b64), (c) => c.charCodeAt(0));
  const img = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
  const cv = new OffscreenCanvas(img.width, img.height), g = cv.getContext("2d", { willReadFrequently: true });
  g.drawImage(img, 0, 0);
  const px = g.getImageData(0, 0, img.width, img.height).data;
  const gray = new Uint8Array(img.width * img.height);
  for (let i = 0; i < gray.length; i++) gray[i] = px[i * 4];
  return { gray, w: img.width, h: img.height, t0: s.t0_s, t1: s.t1_s, lo: s.f_lo_hz, hi: s.f_hi_hz };
}

function fft(re, im) {
  const n = re.length;
  for (let i = 1, j = 0; i < n; i++) {
    let b = n >> 1;
    for (; j & b; b >>= 1) j ^= b;
    j ^= b;
    if (i < j) { [re[i], re[j]] = [re[j], re[i]]; }
  }
  for (let len = 2; len <= n; len <<= 1) {
    const a = -2 * Math.PI / len, half = len >> 1;
    for (let k = 0; k < half; k++) {
      const c = Math.cos(a * k), s = Math.sin(a * k);
      for (let i = k; i < n; i += len) {
        const j = i + half, x = re[j] * c - im[j] * s, y = re[j] * s + im[j] * c;
        re[j] = re[i] - x; im[j] = im[i] - y; re[i] += x; im[i] += y;
      }
    }
  }
}

/** Decodes a chosen file and draws the same kind of picture the engine makes, each pitch relative to its own usual level. */
export async function fromFile(blob, onProgress = () => {}) {
  const rate = 8000, ctx = new OfflineAudioContext(1, 1, rate);
  const buf = await ctx.decodeAudioData(await blob.arrayBuffer());
  const x = new Float32Array(buf.length);
  for (let ch = 0; ch < buf.numberOfChannels; ch++) buf.getChannelData(ch).forEach((v, i) => { x[i] += v; });
  const N = 4096, w = Math.min(1400, Math.max(2, Math.floor((x.length - N) / 400))), hop = (x.length - N) / (w - 1);
  if (hop <= 0) throw new Error("too short");
  const win = Float32Array.from({ length: N }, (_, i) => 0.5 - 0.5 * Math.cos(2 * Math.PI * i / N));
  const bin = Float32Array.from({ length: ROWS }, (_, r) => F_HI * (F_LO / F_HI) ** (r / (ROWS - 1)) * N / rate);
  const db = new Float32Array(ROWS * w), re = new Float32Array(N), im = new Float32Array(N);
  for (let c = 0; c < w; c++) {
    const at = Math.floor(c * hop);
    for (let i = 0; i < N; i++) { re[i] = x[at + i] * win[i]; im[i] = 0; }
    fft(re, im);
    for (let r = 0; r < ROWS; r++) {
      const k = Math.floor(bin[r]), f = bin[r] - k;
      const p = (q) => re[q] * re[q] + im[q] * im[q];
      db[r * w + c] = 10 * Math.log10(p(k) * (1 - f) + p(k + 1) * f + 1e-9);
    }
    if (c % 80 === 0) { onProgress(c / w); await new Promise((r) => setTimeout(r)); }
  }
  const gray = new Uint8Array(ROWS * w);
  for (let r = 0; r < ROWS; r++) {
    // Level against neighbouring pitches at the same moment, so steady tones stay visible.
    for (let c = 0; c < w; c++) {
      let sum = 0, n = 0;
      for (let q = Math.max(0, r - 14); q <= Math.min(ROWS - 1, r + 14); q++) { sum += db[q * w + c]; n++; }
      gray[r * w + c] = Math.max(0, Math.min(255, (db[r * w + c] - sum / n + 1) * 14));
    }
  }
  return { gray, w, h: ROWS, t0: 0, t1: buf.duration, lo: F_LO, hi: F_HI };
}
