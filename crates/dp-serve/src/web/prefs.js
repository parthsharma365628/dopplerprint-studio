// Choices that belong to the person, not to a recording. Kept in this browser only.

const KEY = "dopplerprint", DEFAULTS = { theme: "auto", units: "metric", view: "3d", stretch: 1, dock: "sound", light: "cpu", heavy: "card" };
const ALLOWED = { theme: ["auto", "light", "dark"], units: ["metric", "us"], view: ["3d", "map"], stretch: [1, 2, 4], dock: ["sound", "flight"], light: ["cpu", "card"], heavy: ["cpu", "card"] };
/** What was kept, without anything this version doesn't know. */
const saved = () => { try { return Object.fromEntries(Object.entries(JSON.parse(localStorage.getItem(KEY)) || {}).filter(([k, v]) => ALLOWED[k]?.includes(v))); } catch { return {}; } };
const now = { ...DEFAULTS, ...saved() };

class Prefs extends EventTarget {
  get(k) { return now[k]; }
  set(k, v) {
    if (now[k] === v) return;
    now[k] = v;
    try { localStorage.setItem(KEY, JSON.stringify(now)); } catch { /* private window: lasts until the page closes */ }
    this.dispatchEvent(new CustomEvent("change", { detail: k }));
  }
}
export const prefs = new Prefs();
// A choice made in another tab counts here too, except where it would change what this one is showing.
addEventListener("storage", (e) => { if (e.key === KEY || e.key === null) { const to = { ...DEFAULTS, ...saved() }; for (const k of ["theme", "units", "light", "heavy"]) if (now[k] !== to[k]) { now[k] = to[k]; prefs.dispatchEvent(new CustomEvent("change", { detail: k })); } } });

export function applyTheme() {
  const t = prefs.get("theme"), root = document.documentElement;
  if (t === "auto") delete root.dataset.theme; else root.dataset.theme = t;
}
