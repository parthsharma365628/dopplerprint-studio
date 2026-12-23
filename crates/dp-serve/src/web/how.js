// "How it works": a hands-on version of the one idea behind the tool, then its limits.
import { h } from "./dom.js";
import { straightPass } from "./flight.js";
import { STAGES } from "./explain.js";

const NS = "http://www.w3.org/2000/svg";
const s = (tag, attrs, text) => { const e = document.createElementNS(NS, tag); for (const k in attrs) e.setAttribute(k, attrs[k]); if (text) e.textContent = text; return e; };

function toy() {
  const svg = s("svg", { viewBox: "0 0 720 330", role: "img", "aria-label": "Pitch heard over one minute as a plane passes" });
  const out = h("p", { className: "readout" });
  const slider = (id, label, min, max, step, value, unit) => {
    const o = h("output", { htmlFor: id }), i = h("input", { type: "range", id, min, max, step, value, oninput: () => draw() });
    return { row: h("label", { htmlFor: id }, h("span", {}, label, o), i), get v() { return +i.value; }, show() { o.textContent = `${i.value} ${unit}`; } };
  };
  const v = slider("toy-v", "Plane speed", 60, 400, 10, 200, "km/h"), d = slider("toy-d", "Closest distance", 200, 3000, 100, 600, "m");
  function draw() {
    v.show(); d.show();
    const pts = straightPass(v.v / 3.6, d.v, 60), X = (t) => 60 + (t + 30) / 60 * 640, Y = (r) => 150 - (r - 1) * 330;
    const before = pts[0][1], after = pts.at(-1)[1];
    svg.replaceChildren(
      ...[[200, 1 + 0.3], [160, 1], [120, 0.7]].map(([, r]) => s("line", { x1: 60, x2: 700, y1: Y(r), y2: Y(r), class: "grid" })),
      s("text", { x: 52, y: Y(1.3) + 5, "text-anchor": "end" }, "+30%"), s("text", { x: 52, y: Y(1) + 5, "text-anchor": "end" }, "true"), s("text", { x: 52, y: Y(0.7) + 5, "text-anchor": "end" }, "−30%"),
      s("line", { x1: X(0), x2: X(0), y1: 20, y2: 275, class: "now" }), s("text", { x: X(0) + 8, y: 34 }, "closest, as heard"),
      s("path", { d: pts.map(([t, r], i) => `${i ? "L" : "M"}${X(t).toFixed(1)} ${Y(r).toFixed(1)}`).join(""), class: "curve" }),
      ...[-30, -15, 0, 15, 30].map((t) => s("text", { x: X(t), y: 300, "text-anchor": "middle" }, t ? `${t > 0 ? "+" : "−"}${Math.abs(t)} s` : "0")));
    out.textContent = `The pitch falls from ${Math.round((before - 1) * 100)}% above true to ${Math.round((1 - after) * 100)}% below. ${d.v > 1500 ? "Far away, the fall is slow and gentle." : "Up close, the fall is sudden."}`;
  }
  queueMicrotask(draw);
  return h("div", { className: "toy" }, h("div", { className: "toy-controls" }, v.row, d.row, out), svg);
}

export const howPage = (on) => [
  h("div", { className: "sheet" },
    h("button", { type: "button", className: "close", onclick: on.close }, "Back to the map"),
    h("h1", {}, "A passing plane leaves a curve in your recording"),
    h("p", {}, "As a propeller plane goes by, its engine note drops. Speed sets how far it drops. Distance sets how quickly. Try both."),
    toy(),
    h("p", {}, "Planes also broadcast where they are, and that is logged publicly. So for any spot on the ground, the tool can work out the exact curve a microphone there would have recorded. The spot whose curves match yours is where you were."),
    h("h2", {}, "What happens to your recording"),
    h("ol", {}, STAGES.map(([, name, text]) => h("li", {}, h("strong", {}, name), h("span", {}, text)))),
    h("h2", {}, "Reading the map"),
    h("dl", { className: "wide" },
      h("dt", {}, "Magenta shading"), h("dd", {}, "How well each spot explains the sound. Darker is better. It is relative, not a percentage."),
      h("dt", {}, "Dashed outline"), h("dd", {}, "The region that should hold the true spot 9 times in 10."),
      h("dt", {}, "Blue line and rings"), h("dd", {}, "The matched flight, and its sound spreading out at real speed. The dashed ray joins you to where the plane was when it made the sound you hear now."),
      h("dt", {}, "Ring with a question mark"), h("dd", {}, "A candidate that was turned down. Never an answer.")),
    h("h2", {}, "How good is it?"),
    h("p", {}, "In the authors' test on 40 real recordings near Livermore, California, it picked the right aircraft in 34, with a middle error of 207 m. Those runs knew the start time to 2 seconds and were told when each flyover happened. Expect much less from an ordinary clip. In ", h("a", { href: "https://arxiv.org/abs/2611.08791", target: "_blank", rel: "noopener" }, "a later study"), " of 73 clips, it gave an answer for 16, and only 4 of those were within 1 km. Treat an answer as a lead to check, not proof."),
    h("ul", { className: "plain" },
      h("li", {}, "One plane flying straight always leaves two mirror-image spots."),
      h("li", {}, "A start time an hour out can match the wrong plane, so check the time zone."),
      h("li", {}, "Jets, wind noise and aircraft that don't broadcast their position usually end in “can't tell”."),
      h("li", {}, "It covers the 48 connected US states.")),
    h("h2", {}, "Use it fairly"),
    h("p", {}, "This can show where a person was. Use it on your own recordings, or with permission. Recordings are analysed on this computer. The map background, place names, terrain, weather and flight logs come from public internet services, which can see the area being looked at but never the sound."),
    h("p", { className: "hint" }, "Built on ", h("a", { href: "https://github.com/Hexay/dopplerprint", target: "_blank", rel: "noopener" }, "dopplerprint by Hexay"), " (MIT). Flight data from adsb.lol (ODbL). Map data © OpenStreetMap contributors.")),
];
