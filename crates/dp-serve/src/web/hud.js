// What the plane is doing right now: where to look for it in the sky, how high, how fast, which way.
import { h } from "./dom.js";
import { compass, heightText, speedText, climbText, metresText } from "./explain.js";

const NS = "http://www.w3.org/2000/svg", R = 62;
const s = (tag, attrs, text) => { const e = document.createElementNS(NS, tag); for (const k in attrs) e.setAttribute(k, attrs[k]); if (text) e.textContent = text; return e; };
/** The sky as seen lying on your back with north ahead: overhead in the middle, the horizon at the rim. */
const spot = ({ bearing, up }) => { const r = R * (90 - Math.max(0, up)) / 90, a = bearing * Math.PI / 180; return [r * Math.sin(a), -r * Math.cos(a)]; };

export class Hud {
  constructor(root) {
    this.root = root;
    this.path = s("path", { class: "sky-path" }); this.dot = s("circle", { r: 6, class: "sky-dot" }); this.ray = s("line", { x1: 0, y1: 0, class: "sky-ray" });
    this.sky = s("svg", { viewBox: "-80 -80 160 160", role: "img", "aria-label": "Where the plane is in the sky" });
    this.sky.append(s("circle", { r: R, class: "sky-rim" }), s("circle", { r: R * 2 / 3, class: "sky-ring" }), s("circle", { r: R / 3, class: "sky-ring" }),
      ...["N", "E", "S", "W"].map((t, i) => s("text", { x: [0, 72, 0, -72][i], y: [-70, 1, 72, 1][i] }, t)), this.path, this.ray, this.dot);
    this.say = h("p", { className: "sky-say" });
    this.rows = Object.fromEntries([["height", "Above ground"], ["speed", "Ground speed"], ["heading", "Flying"], ["climb", "Climbing"], ["range", "Distance"], ["delay", "Sound arrives"], ["shift", "Pitch"]].map(([k, t]) => [k, [h("dt", {}, t), h("dd", {})]]));
    root.append(this.sky, h("div", {}, this.say, h("dl", {}, Object.values(this.rows))));
  }
  /** The arc the plane draws across the sky during the recording. `looks` holds null where it isn't logged. */
  arc(looks) {
    let pen = false;
    this.path.setAttribute("d", looks.map((l) => { if (!l || l.up < 0) { pen = false; return ""; } const [x, y] = spot(l), c = `${pen ? "L" : "M"}${x.toFixed(1)} ${y.toFixed(1)}`; pen = true; return c; }).join(""));
  }
  show(f) {
    this.root.hidden = !f;
    if (!f) return;
    const [x, y] = spot(f.look), up = Math.round(f.look.up);
    for (const [k, v] of [["cx", x], ["cy", y]]) this.dot.setAttribute(k, v.toFixed(1));
    this.ray.setAttribute("x2", x.toFixed(1)); this.ray.setAttribute("y2", y.toFixed(1));
    this.say.textContent = up > 75 ? "Look almost straight up" : `Look ${compass(f.look.bearing, true)}, ${Math.max(0, up)}° up`;
    const set = (k, v) => { this.rows[k][1].textContent = v; };
    this.rows.height[0].textContent = f.sea ? "Above sea level" : "Above ground";
    set("height", heightText(f.height)); set("speed", speedText(f.speed)); set("heading", f.speed < 1.5 ? "hardly moving" : `${compass(f.heading)}, ${String(Math.round(f.heading) % 360).padStart(3, "0")}°`);
    this.rows.climb[0].textContent = f.climb < -0.5 ? "Descending" : f.climb > 0.5 ? "Climbing" : "Level";
    set("climb", climbText(f.climb)); set("range", metresText(f.range));
    set("delay", f.delay === null ? "not logged" : `${f.delay.toFixed(1)} s late`);
    set("shift", f.shift ? `${Math.abs((f.shift - 1) * 100).toFixed(1)}% ${f.shift >= 1 ? "high" : "low"}` : "not logged");
  }
}
