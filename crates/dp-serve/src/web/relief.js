// Ground heights for the map. The public tiles hold a few broken heights (tile 12/1101/1544 in Ohio has points at
// ±32,768 m), and one of those tears the 3D ground apart, so every tile is mended before the map sees it.

export const TERRAIN = "https://s3.amazonaws.com/elevation-tiles-prod/terrarium/{z}/{x}/{y}.png";
const LOWEST = -430, HIGHEST = 8850, STEP = 120; // metres; STEP is a jump no ground makes on both sides of one point

/** Replaces heights that can't be real with the nearest good one in the row above, beside or below. Changes `rgba`; returns how many. */
export function mend(rgba, size) {
  const n = size * size, bad = new Uint8Array(n), high = (i) => rgba[i * 4] * 256 + rgba[i * 4 + 1] + rgba[i * 4 + 2] / 256 - 32768;
  let count = 0, wild = false;
  const mark = (i) => { if (!bad[i]) { bad[i] = 1; count++; } };
  for (let i = 0; i < n; i++) {
    const v = high(i), x = i % size, y = (i - x) / size;
    if (v < LOWEST || v > HIGHEST) {
      wild = true;
      // Its neighbours were smeared with it when the tile was resized.
      for (let q = Math.max(0, y - 3); q <= Math.min(size - 1, y + 3); q++) for (let p = Math.max(0, x - 3); p <= Math.min(size - 1, x + 3); p++) mark(q * size + p);
    } else {
      const d = [x > 2 && i - 3, x < size - 3 && i + 3, y > 2 && i - 3 * size, y < size - 3 && i + 3 * size].filter((k) => k !== false).map((k) => v - high(k));
      if (d.every((e) => e > STEP) || d.every((e) => e < -STEP)) mark(i);
    }
  }
  if (!count || count === n) return count;
  if (wild) {
    // Beside impossible heights lie patches filled with zero. In such a tile, distrust whatever is far outside the usual range.
    const sorted = Float32Array.from({ length: n }, (_, i) => high(i)).filter((v) => v >= LOWEST && v <= HIGHEST).sort(), lo = sorted[Math.floor(sorted.length * 0.01)] - STEP, hi = sorted[Math.floor(sorted.length * 0.99)] + STEP;
    for (let i = 0; i < n; i++) { const v = high(i); if (v < lo || v > hi) mark(i); }
  }
  // Widen each hole while its rim is still sloping steeply down into it.
  for (let turn = 0, grew = true; grew && turn < 12; turn++) {
    const rim = [];
    for (let i = 0; i < n; i++) if (bad[i]) {
      const x = i % size, y = (i - x) / size;
      for (const [k, room] of [[-1, x > 1], [1, x < size - 2], [-size, y > 1], [size, y < size - 2]]) if (room && !bad[i + k] && !bad[i + 2 * k] && Math.abs(high(i + k) - high(i + 2 * k)) > 25) rim.push(i + k);
    }
    rim.forEach(mark); grew = rim.length > 0;
  }
  const from = new Int32Array(n).fill(-1), queue = [];
  for (let i = 0; i < n; i++) if (!bad[i]) { from[i] = i; }
  for (let i = 0; i < n; i++) if (!bad[i]) { const x = i % size; if ((x && bad[i - 1]) || (x < size - 1 && bad[i + 1]) || bad[i - size] || bad[i + size]) queue.push(i); }
  for (let k = 0; k < queue.length; k++) {
    const i = queue[k], x = i % size;
    for (const j of [x ? i - 1 : -1, x < size - 1 ? i + 1 : -1, i - size, i + size]) if (j >= 0 && j < n && from[j] < 0) { from[j] = from[i]; queue.push(j); }
  }
  for (let i = 0; i < n; i++) if (bad[i]) for (let c = 0; c < 3; c++) rgba[i * 4 + c] = rgba[from[i] * 4 + c];
  return count;
}

/** Serves mended tiles to the map as relief://z/x/y. */
export function serveRelief(gl) {
  const plain = { premultiplyAlpha: "none", colorSpaceConversion: "none" };
  gl.addProtocol("relief", async ({ url }, abort) => {
    const [z, x, y] = url.slice("relief://".length).split("/");
    const r = await fetch(TERRAIN.replace("{z}", z).replace("{x}", x).replace("{y}", y), { signal: abort.signal });
    if (!r.ok) throw new Error(`ground heights: HTTP ${r.status}`);
    const img = await createImageBitmap(await r.blob(), plain), g = new OffscreenCanvas(img.width, img.height).getContext("2d", { willReadFrequently: true });
    if (img.width !== img.height) throw new Error("ground heights: not a square tile");
    g.drawImage(img, 0, 0);
    const d = g.getImageData(0, 0, img.width, img.height);
    return { data: mend(d.data, img.width) ? await createImageBitmap(d, plain) : img };
  });
}
