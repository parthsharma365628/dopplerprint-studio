// "Use your phone": shows the code that opens this site on a phone in the same network. The phone records, this computer searches.
import { h } from "./dom.js";
import * as api from "./api.js";

/** The code's rows of 0 and 1 as a picture, with the empty margin that cameras need. */
function picture(rows) {
  const NS = "http://www.w3.org/2000/svg", n = rows.length + 8, svg = document.createElementNS(NS, "svg"), path = document.createElementNS(NS, "path");
  path.setAttribute("d", rows.flatMap((r, y) => [...r].map((c, x) => (c === "1" ? `M${x + 4} ${y + 4}h1v1h-1z` : ""))).join(""));
  svg.append(path);
  for (const [k, v] of Object.entries({ viewBox: `0 0 ${n} ${n}`, role: "img", "aria-label": "Code to scan with the phone's camera", "shape-rendering": "crispEdges" })) svg.setAttribute(k, v);
  return svg;
}

/** The panel on Locate. `state` is `phone` of /api/info: absent on the phone itself. */
export function phone() {
  const body = h("div", {}), el = h("details", { id: "phone", hidden: true }, h("summary", {}, "Record with your phone"), body);
  const button = (text, on) => h("button", { type: "button", id: on ? "phone-on" : "phone-off", onclick: () => set(on) }, text);
  const off = (error) => body.replaceChildren(h("p", {}, "Your phone can record and show the answer while this computer does the search. Both have to be on the same Wi-Fi."),
    h("p", {}, "This opens DopplerPin to phones that scan the code, until you turn it off or close DopplerPin. They can see and delete your recordings, so use it only on a network you trust."),
    h("p", {}, button("Show the code", true)), h("p", { className: "error", role: "alert" }, error || ""));
  const on = ({ url, code }) => body.replaceChildren(picture(code),
    h("ol", {}, h("li", {}, "Point the phone's camera at the code and open the link."),
      h("li", {}, "The phone warns that the connection isn't private. That is expected, because this computer made its own certificate. Open the details and continue. Do this only here, for the address below."),
      h("li", {}, "Press “Record here” on the phone.")),
    h("p", { className: "hint" }, `If nothing opens, allow DopplerPin (dopplerprint) in this computer's firewall for private networks. The address is ${new URL(url).host}. Anyone with the code gets in, so don't share a picture of it.`),
    h("p", {}, button("Turn it off", false)));
  async function set(want) {
    for (const b of body.querySelectorAll("button")) b.disabled = true;
    try { const r = await api.phone(want); if (r.url) on(r); else off(); } catch (e) { off(e.message); }
  }
  return { el, show(state) { el.hidden = !state; if (state) { if (state.on) set(true); else off(); } } };
}
