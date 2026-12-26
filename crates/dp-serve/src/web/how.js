// The guide: how to use the tool, a hands-on version of the one idea behind it, then its limits.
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

const steps = (...rows) => h("ol", { className: "guide-steps" }, rows.map(([name, text]) => h("li", {}, h("strong", {}, name), h("span", {}, text))));

export const guidePage = () =>
  h("div", { className: "sheet" },
    h("h1", {}, "How to use it"),
    h("p", {}, "You need three things: a recording with a plane passing by, the time it started, and a rough idea of where it was made. Not sure what you'll get? ", h("a", { href: "#samples" }, "Open a sample first"), "."),
    h("h2", {}, "Make a recording"),
    steps(["Pick the right plane", "Propeller planes and helicopters work. Jets rarely do, because their sound has no clear note."],
      ["Record the whole pass", "Start before the plane is close and stop when it has gone. Keep the phone still, out of the wind, and turn off noise removal if you can. Two planes on different paths are better than one."],
      ["Know when it started", "Check your phone's clock. Within a minute is good. You can also record from the Locate page, which fills in the time for you."]),
    h("h2", {}, "Fill in the form"),
    steps(["Choose the file", "WAV, MP3, FLAC, OGG or M4A, or a video from a phone, whose picture is left out. The sound is drawn straight away: look for lines that step down from left to right. Those are planes."],
      ["Give the start time", "Write the date day first, dd/mm/yy. Use the time zone of the place where it was recorded. If the file's metadata has a time, it is filled in for you and you can change it. If you only know the day, choose “Any time of day” under “Give or take”. That takes longer and is easier to get wrong."],
      ["Give a rough place", "Type a town or coordinates, or click the map. The search covers the circle you see."],
      ["Leave the rest alone", "The settings under “More options” are for when a first search didn't work."]),
    h("p", {}, h("a", { className: "button primary", href: "#new" }, "Locate a recording")),
    h("h2", {}, "Read the answer"),
    h("dl", { className: "wide" },
      h("dt", {}, "Recorded near…"), h("dd", {}, "A place was found. The outline on the map should hold the true spot 9 times in 10, so look at its size and at the confidence, not only at the pin."),
      h("dt", {}, "Can't tell"), h("dd", {}, "Nothing fitted well enough, so no place is named. The page says why and what to try next."),
      h("dt", {}, "Possible planes"), h("dd", {}, "Several flights fit about equally well. Each gets a tab with its own map. At most one of them is right.")),
    h("p", {}, "Press play to hear the recording while the plane flies past on the map. Switch to 3D to see its height, or use “Try a spot” to see what a microphone elsewhere would have heard."),
    h("h2", {}, "The other way round: find a plane"),
    h("p", {}, "If two or three people record the same plane from known places, the sound alone gives its path, speed and height, with no flight log. It has only been tested on simulated planes so far. ", h("a", { href: "#plane" }, "Find a plane"), " explains how to record for it."),
    h("h2", {}, "Why it works"),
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
    h("p", { className: "hint" }, "Built on ", h("a", { href: "https://github.com/Hexay/dopplerprint", target: "_blank", rel: "noopener" }, "dopplerprint by Hexay"), " (MIT). Flight data from adsb.lol (ODbL). Map data © OpenStreetMap contributors."));
