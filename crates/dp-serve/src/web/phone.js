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

const STEP = {
  waiting: "Waiting for a phone. None has reached this computer yet.",
  reached: "Something on the network reached this computer. If that was your phone, go past its warning now: on an iPhone, “Show Details”, then “visit this website”. On Android, “Advanced”, then “Proceed”.",
  open: "Your phone is connected. Press “Record here” on it.",
};
/** How long nobody may arrive before the help opens by itself. */
const PATIENCE = 25000;

// The page that shows the code is open on the computer itself.
const WINDOWS = /Windows/.test(navigator.userAgent);

const help = () => {
  const firewall = WINDOWS ? "Let the app through the Windows firewall. If you once pressed Cancel when Windows asked, it doesn't ask again. Search the Start menu for “Allow an app through Windows Firewall”, press “Change settings”, and tick both Private and Public beside DopplerPin. If it isn't listed, add DopplerPin.exe from the app's folder with “Allow another app”."
    : "If this computer has a firewall, let DopplerPin through it.";
  const others = ["Check that the phone is on the same Wi-Fi as this computer, not on mobile data or a guest network.", "Turn off any VPN, on this computer and on the phone."];
  return h("details", { id: "phone-help" }, h("summary", {}, "The phone can't connect?"),
    h("p", {}, "Try these in order, and open the link on the phone again after each:"),
    h("ol", {}, (WINDOWS ? [firewall, ...others] : [...others, firewall]).map((t) => h("li", {}, t)),
      h("li", {}, "Some Wi-Fi networks, such as those of colleges, hotels and offices, keep devices apart. Then turn on the phone's own hotspot, connect this computer to it, and show the code again. Flight data this computer downloads then uses your mobile data.")),
    h("p", {}, "You can always record with the phone's own app and send the file to this computer."));
};

/** The panel on Locate. `state` is `phone` of /api/info: absent on the phone itself. */
export function phone() {
  const body = h("div", {}), el = h("details", { id: "phone", hidden: true }, h("summary", {}, "Record with your phone"), body);
  let watching = 0, shown = null;
  const button = (text, on) => h("button", { type: "button", id: on ? "phone-on" : "phone-off", onclick: () => set(on) }, text);
  const off = (error) => body.replaceChildren(h("p", {}, "Your phone can record and show the answer while this computer does the search. Both have to be on the same Wi-Fi."),
    h("p", {}, "This opens DopplerPin to phones that scan the code, until you turn it off or close DopplerPin. They can see and delete your recordings, so use it only on a network you trust, such as your home Wi-Fi."),
    ...(WINDOWS ? [h("p", { className: "note" }, "The first time, Windows asks whether dopplerprint may use the network. Press Allow. Otherwise the phone can't connect, and Windows doesn't ask again.")] : []),
    h("p", {}, button("Show the code", true)), h("p", { className: "error", role: "alert" }, error || ""));
  const on = (r, error) => {
    const { url, code, ip, fingerprint, addresses = [] } = shown = r;
    const step = h("p", { id: "phone-step", className: "note", role: "status" }, STEP.waiting), aid = help(), used = addresses.find((a) => a.ip === ip);
    const named = (a) => `${a.name} (${a.ip})${a.unlikely ? ", probably a VPN or virtual network" : ""}`;
    body.replaceChildren(picture(code), step, ...(error ? [h("p", { className: "error", role: "alert" }, error)] : []),
      h("ol", {}, h("li", {}, "Point the phone's camera at the code and open the link."),
        h("li", {}, "The phone warns that the connection isn't private. That is expected, because this computer made its own certificate. Open the details and continue. Do this only here, for the address below."),
        h("li", {}, "Press “Record here” on the phone.")),
      ...(used?.unlikely ? [h("p", { className: "note" }, "This looks like the address of a VPN or virtual network, which a phone usually can't reach. Turn the VPN off or connect to Wi-Fi, then show the code again.")] : []),
      ...(addresses.length > 1 ? [h("label", {}, "This computer's connection", h("select", { id: "phone-ip", onchange: (e) => set(true, e.target.value) }, addresses.map((a) => new Option(named(a), a.ip, a.ip === ip, a.ip === ip)))),
        h("p", { className: "hint" }, "Choose the one the phone is on too. The code changes with it, so scan it again.")] : []),
      aid, ...(fingerprint ? [h("details", { id: "phone-print" }, h("summary", {}, "Is it really this computer?"),
        h("p", {}, "Someone else on the same network could pretend to be this computer, and the phone's warning would look the same. To be sure, open the certificate's details in the warning, before you go on, and compare its SHA-256 fingerprint with this one:"),
        h("p", {}, h("code", {}, fingerprint)), h("p", {}, "If they differ, or the phone doesn't show it and you don't know everyone on this network, don't go on."))] : []),
      h("p", { className: "hint" }, `The address is ${new URL(url).host}. Anyone with the code gets in, so don't share a picture of it.`),
      h("p", {}, button("Turn it off", false)));
    watch(step, aid);
  };
  /** Follows how far the phone gets, for as long as this code is on show. */
  async function watch(step, aid) {
    const mine = ++watching, since = Date.now();
    let last = "waiting";
    while (mine === watching && last !== "open") {
      await new Promise((r) => setTimeout(r, 1500));
      if (mine !== watching || !el.isConnected || !el.open) continue;
      const now = (await api.phoneStep().catch(() => null))?.step;
      if (mine !== watching) return;
      if (STEP[now] && now !== last) { last = now; step.textContent = STEP[now]; if (now === "open") aid.open = false; }
      if (last === "waiting" && Date.now() - since > PATIENCE && !aid.dataset.shown) { aid.dataset.shown = "1"; aid.open = true; }
    }
  }
  async function set(want, ip) {
    watching++;
    for (const b of body.querySelectorAll("button, select")) b.disabled = true;
    try { const r = await api.phone(want, ip); if (r.url) on(r); else { shown = null; off(); } }
    // The code from before still works when another connection couldn't be used.
    // And when nobody can say that it is off, it isn't shown as off.
    catch (e) { const now = await api.phoneStep().then((s) => !!s?.step, () => null); if (shown && now !== false) on(shown, want ? e.message : `It may still be on: ${e.message}`); else { shown = null; off(e.message); } }
  }
  return { el, show(state) { el.hidden = !state; if (state) { if (state.on) set(true); else off(); } } };
}
