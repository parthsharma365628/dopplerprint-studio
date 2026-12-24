// The flight in three dimensions, drawn inside the map: its path at true height, the plane, the sound spreading
// out from it, and the line along which you hear it. A MapLibre custom layer in plain WebGL 2, no extra library.
//
// Everything is in metres east, north and up from the microphone, so 32-bit numbers stay exact enough.
import { metres } from "./flight.js";

const LINE_VS = `#version 300 es
in vec3 a; in vec3 b; in float ka; in float kb;
uniform mat4 m; uniform vec2 view; uniform float width, near;
out float k; out float along;
void main() {
  vec4 p = m * vec4(a, 1.), q = m * vec4(b, 1.);
  if (p.w < near && q.w < near) { gl_Position = vec4(2., 2., 2., 1.); return; }
  if (p.w < near) p = mix(p, q, (near - p.w) / (q.w - p.w)); else if (q.w < near) q = mix(q, p, (near - q.w) / (p.w - q.w));
  vec2 d = (q.xy / q.w - p.xy / p.w) * view; d = length(d) < 1e-6 ? vec2(1., 0.) : normalize(d);
  bool end = gl_VertexID > 1; vec4 c = end ? q : p;
  float side = (gl_VertexID & 1) == 0 ? -1. : 1.;
  c.xy += vec2(-d.y, d.x) * side * width / view * c.w;
  k = end ? kb : ka; along = end ? length(b - a) : 0.;
  gl_Position = c;
}`;
const LINE_FS = `#version 300 es
precision highp float;
in float k; in float along; uniform vec4 color, color2; uniform float dash, shift; out vec4 o;
void main() {
  if (dash > 0. && fract((along - shift) / dash) > .55) discard;
  vec4 c = mix(color2, color, k); o = vec4(c.rgb * c.a, c.a);
}`;
const SOLID_VS = `#version 300 es
in vec3 pos; in vec3 normal; in vec4 tint;
uniform mat4 m, model; out vec4 c; out vec3 n;
void main() { c = tint; n = mat3(model) * normal; gl_Position = m * model * vec4(pos, 1.); }`;
const SOLID_FS = `#version 300 es
precision highp float;
in vec4 c; in vec3 n; uniform vec4 color; out vec4 o;
void main() {
  float light = length(n) < 1e-9 ? 1. : .62 + .38 * dot(normalize(n), normalize(vec3(-.35, .25, .9)));
  vec4 x = vec4(color.rgb * c.rgb * light, color.a * c.a); o = vec4(x.rgb * x.a, x.a);
}`;
// A sphere of sound: brightest at its edge, as a soap bubble is, and cut off at the ground.
const SHELL_VS = `#version 300 es
in vec3 pos; uniform mat4 m; uniform vec4 ball; uniform float stretch; out vec3 p; out vec3 n;
void main() { n = pos; p = ball.xyz + pos * ball.w * vec3(1., 1., stretch); gl_Position = m * vec4(p, 1.); }`;
const SHELL_FS = `#version 300 es
precision highp float;
in vec3 p; in vec3 n; uniform vec3 eye; uniform vec4 color; uniform float ground; out vec4 o;
void main() {
  if (p.z < ground) discard;
  float rim = pow(1. - abs(dot(normalize(n), normalize(eye - p))), 3.);
  float a = color.a * (.05 + .95 * rim); o = vec4(color.rgb * a, a);
}`;

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);

export const mul = (a, b) => {
  const o = new Float64Array(16);
  for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) for (let k = 0; k < 4; k++) o[c * 4 + r] += a[k * 4 + r] * b[c * 4 + k];
  return o;
};
/** The point the camera sits at: the one that every clip axis but depth sends to zero. */
export function eyeOf(m) {
  const row = (r) => [m[r], m[4 + r], m[8 + r], m[12 + r]], [a, b, c] = [row(0), row(1), row(3)];
  const det = (i, j, k) => a[i] * (b[j] * c[k] - b[k] * c[j]) - a[j] * (b[i] * c[k] - b[k] * c[i]) + a[k] * (b[i] * c[j] - b[j] * c[i]);
  const w = -det(0, 1, 2);
  return [det(1, 2, 3) / w, -det(0, 2, 3) / w, det(0, 1, 3) / w];
}

// ---- shapes, nose along +y, about one unit long ----
function mesh() {
  const v = [];
  const tri = (a, b, c, t) => {
    const u = b.map((x, i) => x - a[i]), w = c.map((x, i) => x - a[i]), n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
    for (const p of [a, b, c]) v.push(...p, ...n, ...t);
  };
  const quad = (a, b, c, d, t) => { tri(a, b, c, t); tri(a, c, d, t); };
  /** A body through rings [y, half width, half height, centre height], from the nose back. */
  const body = (rings, t, n = 10) => {
    const at = ([y, w, h, z], i) => { const a = i / n * 2 * Math.PI; return [w * Math.cos(a), y, z + h * Math.sin(a)]; };
    for (let r = 0; r + 1 < rings.length; r++) for (let i = 0; i < n; i++) quad(at(rings[r], i), at(rings[r], i + 1), at(rings[r + 1], i + 1), at(rings[r + 1], i), t);
  };
  /** A flat blade between two edges [x, y front, y back, z], `th` thick. Mirrored for the other wing unless `one`. */
  const blade = (p, q, th, t, one) => {
    for (const s of one ? [1] : [1, -1]) {
      const c = ([x, f, , z], up) => [x * s, f, z + up], d = ([x, , k, z], up) => [x * s, k, z + up];
      const o = s > 0 ? quad : (a, b, e, g, k) => quad(g, e, b, a, k);
      o(d(p, th), d(q, th), c(q, th), c(p, th), t); o(c(p, 0), c(q, 0), d(q, 0), d(p, 0), t);
      o(c(p, 0), c(p, th), c(q, th), c(q, 0), t); o(d(p, 0), d(q, 0), d(q, th), d(p, th), t); o(d(q, 0), c(q, 0), c(q, th), d(q, th), t);
    }
  };
  const fin = (y0, y1, y2, y3, z0, z1, th, t) => {
    const a = [th, y0, z0], b = [th, y1, z0], c = [th, y2, z1], d = [th, y3, z1], m = ([x, y, z]) => [-x, y, z];
    quad(a, d, c, b, t); quad(m(b), m(c), m(d), m(a), t); quad(a, m(a), m(d), d, t); quad(d, m(d), m(c), c, t);
  };
  return { v, body, blade, fin, quad };
}
const PAINT = [1, 1, 1, 1], TRIM = [0.35, 0.42, 0.52, 1], BLUR = [1, 1, 1, 0.3];
const disc = (m, at, r, axis, t, n = 20) => {
  const p = (i) => { const a = i / n * 2 * Math.PI, c = r * Math.cos(a), s = r * Math.sin(a); return axis === "y" ? [at[0] + c, at[1], at[2] + s] : [at[0] + c, at[1] + s, at[2]]; };
  for (let i = 0; i < n; i++) m.quad(at, p(i), p(i + 1), at, t);
};
const SHAPES = {
  piston() {
    const m = mesh();
    m.body([[0.44, 0.02, 0.02, 0], [0.42, 0.05, 0.055, 0], [0.26, 0.065, 0.075, 0.005], [0.14, 0.07, 0.1, 0.03], [-0.06, 0.066, 0.095, 0.03], [-0.2, 0.045, 0.06, 0.015], [-0.5, 0.012, 0.025, 0.02]], PAINT);
    m.blade([0, 0.17, -0.03, 0.115], [0.65, 0.13, -0.01, 0.135], 0.016, PAINT); m.blade([0.62, 0.135, -0.012, 0.133], [0.68, 0.11, 0, 0.14], 0.018, TRIM);
    m.blade([0, -0.36, -0.48, 0.03], [0.22, -0.39, -0.48, 0.03], 0.012, PAINT); m.fin(-0.3, -0.49, -0.52, -0.43, 0.03, 0.2, 0.008, TRIM);
    disc(m, [0, 0.445, 0], 0.13, "y", BLUR);
    return m.v;
  },
  turboprop() {
    const m = mesh();
    m.body([[0.5, 0.01, 0.01, 0], [0.44, 0.045, 0.045, 0], [0.3, 0.065, 0.068, 0], [-0.2, 0.065, 0.068, 0], [-0.5, 0.012, 0.02, 0.03]], PAINT);
    m.blade([0, 0.1, -0.06, -0.03], [0.55, 0.06, -0.03, 0.02], 0.014, PAINT); m.fin(-0.34, -0.5, -0.54, -0.44, 0.03, 0.22, 0.008, TRIM); m.blade([0, -0.43, -0.53, 0.21], [0.2, -0.46, -0.54, 0.21], 0.01, PAINT);
    const pod = mesh(); pod.body([[0.2, 0.02, 0.02, 0], [0.16, 0.034, 0.034, 0], [-0.08, 0.024, 0.026, 0]], TRIM); disc(pod, [0, 0.2, 0], 0.1, "y", BLUR);
    for (const s of [1, -1]) for (let i = 0; i < pod.v.length; i += 10) m.v.push(pod.v[i] + s * 0.2, pod.v[i + 1], pod.v[i + 2] - 0.005, ...pod.v.slice(i + 3, i + 10));
    return m.v;
  },
  jet() {
    const m = mesh();
    m.body([[0.5, 0.008, 0.008, -0.01], [0.45, 0.034, 0.034, 0], [0.36, 0.052, 0.055, 0], [-0.22, 0.052, 0.055, 0], [-0.5, 0.01, 0.018, 0.03]], PAINT);
    m.blade([0, 0.13, -0.08, -0.03], [0.48, -0.14, -0.2, 0.015], 0.012, PAINT); m.blade([0, -0.37, -0.48, 0.02], [0.18, -0.47, -0.52, 0.03], 0.008, PAINT); m.fin(-0.32, -0.48, -0.54, -0.46, 0.04, 0.2, 0.006, TRIM);
    const pod = mesh(); pod.body([[0.1, 0.026, 0.026, 0], [0.06, 0.03, 0.03, 0], [-0.05, 0.02, 0.02, 0]], TRIM);
    for (const s of [1, -1]) for (let i = 0; i < pod.v.length; i += 10) m.v.push(pod.v[i] + s * 0.17, pod.v[i + 1] + 0.03, pod.v[i + 2] - 0.055, ...pod.v.slice(i + 3, i + 10));
    return m.v;
  },
  helicopter() {
    const m = mesh();
    m.body([[0.3, 0.02, 0.02, -0.02], [0.24, 0.07, 0.08, 0], [0.1, 0.095, 0.11, 0.02], [-0.08, 0.075, 0.085, 0.03], [-0.18, 0.03, 0.035, 0.05], [-0.6, 0.012, 0.015, 0.07]], PAINT);
    m.fin(-0.5, -0.58, -0.66, -0.6, 0.06, 0.2, 0.008, TRIM); m.blade([0.06, 0.2, -0.12, -0.13], [0.09, 0.2, -0.12, -0.13], 0.014, TRIM); m.body([[0.02, 0.012, 0.012, 0.14], [-0.02, 0.012, 0.012, 0.14]], TRIM);
    disc(m, [0, 0.02, 0.17], 0.56, "z", BLUR, 28);
    return m.v;
  },
};
const shapeOf = (engine) => (SHAPES[engine] ? engine : "piston");

function ball(n = 40, rows = 20) {
  const v = [], at = (i, j) => { const a = i / n * 2 * Math.PI, b = (j / rows - 0.5) * Math.PI; return [Math.cos(b) * Math.cos(a), Math.cos(b) * Math.sin(a), Math.sin(b)]; };
  for (let j = 0; j < rows; j++) for (let i = 0; i < n; i++) v.push(...at(i, j), ...at(i + 1, j), ...at(i + 1, j + 1), ...at(i, j), ...at(i + 1, j + 1), ...at(i, j + 1));
  return v;
}

export class Scene {
  constructor() {
    Object.assign(this, { id: "flight3d", type: "custom", renderingMode: "3d", on: false, tracks: true, base: 0, stretch: 1, colors: null, origin: null, paths: [], live: null, m: null });
  }

  onAdd(map, gl) {
    this.map = map; this.gl = gl;
    try { this.start(gl); this.ok = true; } catch (e) { this.ok = false; console.warn("3D view:", e.message); }
    this.onready?.();
  }
  /** Compiles everything the view draws with. Throws where the browser or graphics card can't. */
  start(gl) {
    if (typeof WebGL2RenderingContext === "undefined" || !(gl instanceof WebGL2RenderingContext)) throw new Error("needs WebGL 2");
    const program = (vs, fs) => {
      const p = gl.createProgram();
      for (const [t, src] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) { const x = gl.createShader(t); gl.shaderSource(x, src); gl.compileShader(x); gl.attachShader(p, x); gl.deleteShader(x); }
      gl.linkProgram(p);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p) || "shader failed");
      const u = {}, a = {};
      for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) { const { name } = gl.getActiveUniform(p, i); u[name] = gl.getUniformLocation(p, name); }
      for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_ATTRIBUTES); i++) { const { name } = gl.getActiveAttrib(p, i); if (!name.startsWith("gl_")) a[name] = gl.getAttribLocation(p, name); }
      return { p, u, a };
    };
    this.line = program(LINE_VS, LINE_FS); this.solid = program(SOLID_VS, SOLID_FS); this.shell = program(SHELL_VS, SHELL_FS);
    this.shapes = {}; this.ball = this.buffer(ball(), [["pos", 3]], this.shell);
    this.moving = this.buffer([], [["a", 3], ["ka", 1], ["b", 3], ["kb", 1]], this.line, 1, 16);
    this.stale = true;
  }
  onRemove(map, gl) {
    if (this.ok) {
      for (const x of [this.line, this.solid, this.shell]) gl.deleteProgram(x.p);
      for (const b of [this.ball, this.moving, ...Object.values(this.shapes), ...(this.built || []).flatMap((x) => [x.line, x.wall, x.shadow])]) this.free(b);
    }
    this.built = null; this.gl = null;
  }

  /** A vertex array over `data`. `step` is the stride in bytes when instances overlap, as the points of a line do. */
  buffer(data, layout, prog, divisor = 0, step = 0) {
    const gl = this.gl, vao = gl.createVertexArray(), vbo = gl.createBuffer(), size = layout.reduce((s, [, n]) => s + n, 0);
    gl.bindVertexArray(vao); gl.bindBuffer(gl.ARRAY_BUFFER, vbo); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(data), gl.DYNAMIC_DRAW);
    let off = 0;
    for (const [name, n] of layout) {
      const at = prog.a[name];
      if (at !== undefined) { gl.enableVertexAttribArray(at); gl.vertexAttribPointer(at, n, gl.FLOAT, false, step || size * 4, off); gl.vertexAttribDivisor(at, divisor); }
      off += n * 4;
    }
    gl.bindVertexArray(null); gl.bindBuffer(gl.ARRAY_BUFFER, null);
    return { vao, vbo, n: data.length / size };
  }
  free(b) { if (b) { this.gl.deleteVertexArray(b.vao); this.gl.deleteBuffer(b.vbo); } }

  /**
   * `paths` are [{pts: [[lng, lat, up]], hit, wall}] with `up` in metres above the ground at `origin`.
   * With `sea`, `up` is above sea level instead: the engine had no terrain for the area.
   * `wall` adds the see-through curtain down to the ground.
   */
  load({ origin, paths, sea = false }) { Object.assign(this, { origin, paths, sea, live: null, base: 0, stale: true }); this.map?.triggerRepaint(); }
  /** What moves: {at: [lng, lat, up], motion, engine, mic, from: [lng, lat, up] | null, shells: [[lng, lat, up, radius, strength]], pulse}. */
  show(live) { this.live = live; this.map?.triggerRepaint(); }
  set(patch) { Object.assign(this, patch, { stale: true }); this.map?.triggerRepaint(); }

  /** Metres of (stretched) terrain at a point; 0 on the flat map. */
  land(p) { return this.map.getTerrain() ? this.map.queryTerrainElevation([p[0], p[1]]) ?? this.base ?? 0 : 0; }
  local(p) { const [e, n] = metres(this.origin, p[0], p[1]); return [e, n, this.base + p[2] * this.stretch]; }

  build() {
    const gl = this.gl;
    this.base = this.sea ? 0 : this.land(this.origin); this.stale = false;
    this.built?.forEach((b) => { this.free(b.line); this.free(b.wall); this.free(b.shadow); });
    this.built = this.paths.map(({ pts, hit, wall }) => {
      const p = pts.map((x) => this.local(x)), foot = pts.map((x, i) => [p[i][0], p[i][1], this.land(x)]);
      const strip = (q) => this.buffer(q.flatMap((x) => [...x, 1]), [["a", 3], ["ka", 1], ["b", 3], ["kb", 1]], this.line, 1, 16);
      const v = [];
      if (wall) for (let i = 0; i + 1 < p.length; i++) {
        const q = [[p[i], 0.42], [p[i + 1], 0.42], [foot[i + 1], 0.06], [p[i], 0.42], [foot[i + 1], 0.06], [foot[i], 0.06]];
        for (const [x, a] of q) v.push(...x, 0, 0, 0, 1, 1, 1, a);
      }
      return { hit, wide: wall, n: p.length - 1, line: strip(p), shadow: hit ? strip(foot.map(([e, n, u]) => [e, n, u + 2])) : null, wall: v.length ? this.buffer(v, [["pos", 3], ["normal", 3], ["tint", 4]], this.solid) : null };
    });
    gl.bindVertexArray(null);
  }

  /** Screen position (CSS px) of [lng, lat, up], or null when it is behind the camera. */
  project(p) {
    if (!this.m || !this.origin) return null;
    const [x, y, z] = this.local(p), m = this.m, c = [0, 1, 3].map((r) => m[r] * x + m[4 + r] * y + m[8 + r] * z + m[12 + r]);
    if (c[2] <= this.near) return null;
    const { clientWidth: w, clientHeight: h } = this.map.getCanvas();
    return [(c[0] / c[2] + 1) / 2 * w, (1 - c[1] / c[2]) / 2 * h];
  }

  render(gl, args) {
    if (!this.ok || !this.on || !this.origin || !this.colors) return;
    const { MercatorCoordinate } = globalThis.maplibregl, o = MercatorCoordinate.fromLngLat(this.origin, 0), s = o.meterInMercatorCoordinateUnits();
    this.m = mul(args.defaultProjectionData.mainMatrix, [s, 0, 0, 0, 0, -s, 0, 0, 0, 0, s, 0, o.x, o.y, 0, 1]);
    if (this.stale) this.build();
    const m = new Float32Array(this.m), cv = gl.canvas, view = [cv.width, cv.height], px = view[0] / cv.clientWidth, eye = eyeOf(this.m);
    // Clip-space w is a length in map pixels; `unit` turns it into metres.
    const w = (p) => this.m[3] * p[0] + this.m[7] * p[1] + this.m[11] * p[2] + this.m[15];
    const unit = Math.hypot(this.m[3], this.m[7], this.m[11]);
    this.near = unit * 8;
    const { blue, magenta, grey, halo, ink } = this.colors;
    gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.enable(gl.DEPTH_TEST); gl.depthFunc(gl.LEQUAL); gl.disable(gl.CULL_FACE); gl.disable(gl.STENCIL_TEST);

    const line = (b, n, width, color, { color2 = color, dash = 0, shift = 0 } = {}) => {
      const { p, u } = this.line;
      gl.useProgram(p); gl.uniformMatrix4fv(u.m, false, m); gl.uniform2fv(u.view, view); gl.uniform1f(u.width, width * px); gl.uniform1f(u.near, this.near);
      gl.uniform4fv(u.color, color); gl.uniform4fv(u.color2, color2); gl.uniform1f(u.dash, dash); gl.uniform1f(u.shift, shift);
      gl.bindVertexArray(b.vao); gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, n);
    };
    const c = (hex, a = 1) => [...rgb(hex), a];
    const I = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
    const solid = (b, model, color) => {
      const { p, u } = this.solid;
      gl.useProgram(p); gl.uniformMatrix4fv(u.m, false, m); gl.uniformMatrix4fv(u.model, false, model); gl.uniform4fv(u.color, color);
      gl.bindVertexArray(b.vao); gl.drawArrays(gl.TRIANGLES, 0, b.n);
    };
    const segments = (list) => {
      gl.bindBuffer(gl.ARRAY_BUFFER, this.moving.vbo); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(list.flatMap((x) => [...x, 1])), gl.DYNAMIC_DRAW); gl.bindBuffer(gl.ARRAY_BUFFER, null);
      return this.moving;
    };

    gl.depthMask(true);
    if (this.tracks) for (const b of this.built) {
      if (b.shadow) line(b.shadow, b.n, 1.6, c(ink, 0.35));
      line(b.line, b.n, b.wide ? 3.4 : b.hit ? 2 : 1.4, c(b.hit ? blue : grey, b.wide ? 1 : 0.75));
    }
    const l = this.live;
    let plane = null;
    if (l) {
      const at = this.local(l.at), size = Math.max(9, w(at) / unit * 0.105 * Math.min(1, 640 / cv.clientHeight + 0.25));
      const shape = shapeOf(l.engine);
      plane = this.shapes[shape] ||= this.buffer(SHAPES[shape](), [["pos", 3], ["normal", 3], ["tint", 4]], this.solid);
      const R = Math.PI / 180, [h, t, r] = [l.motion.heading * R, l.motion.pitch * R, l.motion.bank * R];
      const [sh, ch, st, ct, sr, cr] = [Math.sin(h), Math.cos(h), Math.sin(t), Math.cos(t), Math.sin(r), Math.cos(r)];
      const f = [sh * ct, ch * ct, st], right0 = [ch, -sh, 0], up0 = [-sh * st, -ch * st, ct];
      const right = right0.map((x, i) => x * cr - up0[i] * sr), up = up0.map((x, i) => x * cr + right0[i] * sr);
      solid(plane, [...right.map((x) => x * size), 0, ...f.map((x) => x * size), 0, ...up.map((x) => x * size), 0, ...at, 1], c(blue));
      const foot = [at[0], at[1], this.land(l.at)];
      line(segments([at, foot]), 1, 1.2, c(ink, 0.6), { dash: 60 * this.stretch });
    }
    gl.depthMask(false);
    if (this.tracks) for (const b of this.built) if (b.wall) solid(b.wall, I, c(blue));
    if (l) {
      const { p, u } = this.shell;
      if (l.shells.length) {
        gl.useProgram(p); gl.uniformMatrix4fv(u.m, false, m); gl.uniform1f(u.stretch, this.stretch); gl.uniform1f(u.ground, this.map.getTerrain() ? -1e5 : 0); gl.uniform3fv(u.eye, eye);
        gl.bindVertexArray(this.ball.vao);
        for (const [x, y, z, r, a] of l.shells) { gl.uniform4fv(u.ball, [...this.local([x, y, z]), r]); gl.uniform4fv(u.color, c(blue, a)); gl.drawArrays(gl.TRIANGLES, 0, this.ball.n); }
      }
      if (l.from) {
        const from = this.local(l.from), mic = this.map.getTerrain() ? [...this.local([...l.mic, 0]).slice(0, 2), this.land(l.mic) + 2] : this.local([...l.mic, 1.5]), far = Math.hypot(...from.map((x, i) => x - mic[i])), dash = Math.max(20, far / 26);
        gl.disable(gl.DEPTH_TEST);
        line(segments([from, mic]), 1, 4.6, c(halo, 0.75)); line(segments([from, mic]), 1, 2.4, c(magenta), { dash, shift: (l.pulse * 343) % dash });
      }
    }
    gl.depthMask(true); gl.enable(gl.DEPTH_TEST); gl.bindVertexArray(null);
    this.onframe?.();
  }
}
