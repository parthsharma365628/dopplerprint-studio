// Flight geometry in a flat east/north/up frame around a point on the ground. Good to a few metres over the
// ~10 km that matter for sound.

export const C = 343; // m/s, still air
const R = 6371008.8, RAD = Math.PI / 180;

export const metres = (o, lng, lat) => [(lng - o[0]) * RAD * R * Math.cos(o[1] * RAD), (lat - o[1]) * RAD * R];
export const lngLat = (o, e, n) => [o[0] + e / (RAD * R * Math.cos(o[1] * RAD)), o[1] + n / (RAD * R)];
export const distance = (a, b) => Math.hypot(...metres(a, b[0], b[1]));

export function circle(o, radius, n = 64) {
  return Array.from({ length: n + 1 }, (_, i) => {
    const a = (i % n) / n * 2 * Math.PI;
    return lngLat(o, radius * Math.cos(a), radius * Math.sin(a));
  });
}

/** One matched flight: `times` in UNIX seconds, `coords` as [lng, lat, height above ellipsoid]. */
export class Flight {
  constructor(feature) {
    this.p = feature.properties;
    this.times = feature.properties.times || [];
    this.coords = feature.geometry.coordinates;
  }
  get usable() { return this.times.length > 1 && this.times.length === this.coords.length; }

  /** [lng, lat, h, bearing] at UNIX time t, or null outside the logged part. */
  at(t) {
    const T = this.times;
    if (!(t >= T[0] && t <= T.at(-1))) return null;
    let lo = 0, hi = T.length - 1;
    while (hi - lo > 1) { const m = (lo + hi) >> 1; if (T[m] <= t) lo = m; else hi = m; }
    // Cubic through the logged points: straight segments would put kinks in the predicted pitch.
    const a = this.coords[lo], b = this.coords[hi], dt = T[hi] - T[lo] || 1, k = (t - T[lo]) / dt;
    const slope = (i, c) => {
      const p = Math.max(0, i - 1), q = Math.min(T.length - 1, i + 1);
      return (this.coords[q][c] - this.coords[p][c]) / (T[q] - T[p] || 1);
    };
    const at = (c) => (2 * k ** 3 - 3 * k ** 2 + 1) * a[c] + (k ** 3 - 2 * k ** 2 + k) * dt * slope(lo, c)
      + (3 * k ** 2 - 2 * k ** 3) * b[c] + (k ** 3 - k ** 2) * dt * slope(hi, c);
    const [e, n] = metres(a, b[0], b[1]);
    return [at(0), at(1), at(2), Math.atan2(e, n) / RAD];
  }

  /** Slant distance (m) from a microphone at [lng, lat] on ground height `ground`. */
  range(t, mic, ground) {
    const p = this.at(t);
    if (!p) return null;
    const [e, n] = metres(mic, p[0], p[1]);
    return Math.hypot(e, n, p[2] - ground - 1.5);
  }

  /** How it is flying at t: speeds in m/s, angles in degrees. Differences over a few seconds, since logged positions are coarse. */
  motion(t) {
    const T = this.times, w = 3, a = this.at(Math.max(T[0], t - w)), b = this.at(Math.min(T.at(-1), t + w)), m = this.at(t);
    if (!m) return null;
    const dt = Math.min(T.at(-1), t + w) - Math.max(T[0], t - w) || 1, [e, n] = metres(a, b[0], b[1]), speed = Math.hypot(e, n) / dt;
    const [e1, n1] = metres(a, m[0], m[1]), [e2, n2] = metres(m, b[0], b[1]), moving = Math.hypot(e1, n1) > 1 && Math.hypot(e2, n2) > 1;
    const turn = moving ? (Math.atan2(e2, n2) - Math.atan2(e1, n1) + 3 * Math.PI) % (2 * Math.PI) - Math.PI : 0;
    // Bank angle of a level turn at this speed; nothing in the log says it directly.
    const bank = Math.atan(speed * (turn / (dt / 2)) / 9.81) / RAD, climb = (b[2] - a[2]) / dt;
    // Hovering or parked: it still points the way it last moved.
    let way = [e, n];
    for (let back = 10; speed < 1.5 && back <= 60 && Math.hypot(...way) < 10; back += 10) way = metres(this.at(Math.max(T[0], t - back)), m[0], m[1]);
    return { speed, climb, heading: (Math.atan2(...way) / RAD + 360) % 360, bank: Math.max(-50, Math.min(50, bank)), pitch: Math.atan2(climb, speed || 1) / RAD };
  }

  /** Where to look from the microphone: compass bearing and height above the horizon, in degrees. */
  look(t, mic, ground) {
    const p = this.at(t);
    if (!p) return null;
    const [e, n] = metres(mic, p[0], p[1]);
    return { bearing: (Math.atan2(e, n) / RAD + 360) % 360, up: Math.atan2(p[2] - ground - 1.5, Math.hypot(e, n)) / RAD };
  }

  /** When the sound heard at t left the aircraft: t − range/c, solved by fixed point (converges for v < c). */
  emitted(t, mic, ground) {
    let te = t;
    for (let i = 0; i < 12; i++) {
      const r = this.range(te, mic, ground);
      if (r === null) return null;
      te = t - r / C;
    }
    return te;
  }

  /** Received / emitted frequency at time t: the rate at which emission time passes at the microphone. */
  shift(t, mic, ground) {
    const a = this.emitted(t - 1, mic, ground), b = this.emitted(t + 1, mic, ground);
    return a === null || b === null ? null : (b - a) / 2;
  }
}

/** Pitch curve a microphone at `mic` would hear, scaled to best match the ridge, and how far off it is. */
export function predict(flight, ridge, startUnix, mic, ground) {
  const shifts = ridge.map(([t]) => flight.shift(startUnix + t, mic, ground));
  const ratios = ridge.map(([, f], i) => (shifts[i] ? f / shifts[i] : NaN)).filter(Number.isFinite).sort((a, b) => a - b);
  if (ratios.length < 5) return null;
  const f0 = ratios[ratios.length >> 1];
  const curve = ridge.map(([t], i) => [t, shifts[i] ? f0 * shifts[i] : NaN]).filter((p) => Number.isFinite(p[1]));
  const miss = ridge.map(([, f], i) => (shifts[i] ? Math.abs(f - f0 * shifts[i]) : NaN)).filter(Number.isFinite);
  return { f0, curve, miss: miss.reduce((a, b) => a + b, 0) / miss.length };
}

/** Textbook straight pass at speed v and closest slant distance d: [t − t_closest_heard, f/f0]. */
export function straightPass(v, d, span, n = 161) {
  return Array.from({ length: n }, (_, i) => {
    const t = (i / (n - 1) - 0.5) * span, u = t + d / C;
    const root = Math.sqrt(d * d * (C * C - v * v) + C * C * v * v * u * u);
    return [t, (C * C / (C * C - v * v)) * (1 - v * v * u / root)];
  });
}
