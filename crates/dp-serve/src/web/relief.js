// Ground heights for the map. The public tiles hold a few broken heights (tile 12/1101/1544 in Ohio has points at
// ±32,768 m), and one of those tears the 3D ground apart, so every tile is mended before the map sees it.

export const TERRAIN = "https://s3.amazonaws.com/elevation-tiles-prod/terrarium/{z}/{x}/{y}.png";
const LOWEST = -430, HIGHEST = 8850, STEP = 120; // metres; STEP is the least jump worth looking at
const PATCH = 0.03, REACH = 48, FEW = 300; // the most of a tile that zeros left by faults may fill, how many points from a fault they end, and the most in one patch
const around = (i, size) => { const x = i % size; return [x ? i - 1 : -1, x < size - 1 ? i + 1 : -1, i - size, i + size].filter((j) => j >= 0 && j < size * size); };

/**
 * Replaces heights that can't be real with the nearest good one in the row above, beside or below. `px` is the width of a
 * point on the ground in metres. Changes `rgba`; returns how many. Real summits, buttes, islands and canyons must stay.
 */
export function mend(rgba, size, px) {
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
      const near = [x > 2 && -3, x < size - 3 && 3, y > 2 && -3 * size, y < size - 3 && 3 * size].filter((k) => k !== false), d = near.map((k) => v - high(i + k));
      // A spire steeper than about 70 degrees on every side.
      if (d.every((e) => e > Math.max(STEP, 9 * px))) mark(i);
      // A pit with level ground all round it. Real ones are far wider than this.
      else if (d.every((e) => e < -STEP) && near.every((k, n) => { const far = i + 2 * k, fx = far % size; return far < 0 || far >= size * size || (Math.abs(k) === 3 && Math.abs(fx - x) !== 6) || Math.abs(high(i + k) - high(far)) < -d[n] / 4; })) mark(i);
    }
  }
  if (!count || count === n) return count;
  if (wild) {
    // Beside impossible heights lie small patches filled with about zero, with rippled edges (up to 70 points, 18 points away,
    // in the faults seen). Take those out where the ground is well above the sea, then whatever is far outside the usual
    // range and touches a fault. A lake or sea of any size, an island or a canyon stays.
    const all = Float32Array.from({ length: n }, (_, i) => high(i)).filter((v) => v >= LOWEST && v <= HIGHEST), empty = (v) => Math.abs(v) < 6;
    const land = all.filter((v) => !empty(v)), some = land.length > all.length * (1 - PATCH), sorted = (some ? land : all).sort(); // mostly zero is the sea
    const lo = sorted[Math.floor(sorted.length * 0.01)] - STEP, hi = sorted[Math.floor(sorted.length * 0.99)] + STEP;
    if (some && lo > 0) {
      const faults = [], seen = new Uint8Array(n); for (let i = 0; i < n; i++) if (bad[i]) faults.push(i);
      const beside = (i) => faults.some((f) => Math.abs(f % size - i % size) <= REACH && Math.abs(Math.floor(f / size) - Math.floor(i / size)) <= REACH);
      for (let i = 0; i < n; i++) if (!seen[i] && empty(high(i))) {
        const patch = [i]; seen[i] = 1;
        for (let k = 0; k < patch.length; k++) for (const j of around(patch[k], size)) if (!seen[j] && empty(high(j))) { seen[j] = 1; patch.push(j); }
        if (patch.length <= FEW && patch.every(beside)) patch.forEach(mark); // a river or shore goes on beyond the fault
      }
    }
    const edge = []; for (let i = 0; i < n; i++) if (bad[i]) edge.push(i);
    for (let i = edge.pop(); i !== undefined; i = edge.pop()) {
      const x = i % size;
      for (const j of [x ? i - 1 : -1, x < size - 1 ? i + 1 : -1, i - size, i + size]) if (j >= 0 && j < n && !bad[j] && (high(j) < lo || high(j) > hi)) { mark(j); edge.push(j); }
    }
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

const plain = { premultiplyAlpha: "none", colorSpaceConversion: "none" };

/** The tile as the map wants it and, mended, its colours. */
async function tile(z, x, y, signal) {
  const r = await fetch(TERRAIN.replace("{z}", z).replace("{x}", x).replace("{y}", y), { signal });
  if (!r.ok) throw new Error(`ground heights: HTTP ${r.status}`);
  const img = await createImageBitmap(await r.blob(), plain), g = new OffscreenCanvas(img.width, img.height).getContext("2d", { willReadFrequently: true });
  if (img.width !== img.height) throw new Error("ground heights: not a square tile");
  g.drawImage(img, 0, 0);
  const d = g.getImageData(0, 0, img.width, img.height);
  return { d, img: mend(d.data, img.width, 156543 * Math.cos(Math.atan(Math.sinh(Math.PI * (1 - 2 * (+y + 0.5) / 2 ** z)))) / 2 ** z * 256 / img.width) ? await createImageBitmap(d, plain) : img };
}

/** Serves mended tiles to the map as relief://z/x/y. */
export function serveRelief(gl) {
  gl.addProtocol("relief", async ({ url }, abort) => {
    const [z, x, y] = url.slice("relief://".length).split("/");
    return { data: (await tile(z, x, y, abort.signal)).img };
  });
}

/** Height of the ground above sea level (m), good to some tens of metres. The tile asked for is some 30 km wide. */
export async function heightAt(lat, lon) {
  const n = 2 ** 10, x = (lon + 180) / 360 * n, y = (1 - Math.asinh(Math.tan(lat * Math.PI / 180)) / Math.PI) / 2 * n;
  const { d } = await tile(10, Math.floor(x), Math.floor(y), AbortSignal.timeout(10000)), at = (v) => Math.floor((v % 1) * d.width), i = 4 * (at(y) * d.width + at(x));
  return d.data[i] * 256 + d.data[i + 1] + d.data[i + 2] / 256 - 32768;
}
