// Choices that belong to the person, not to a recording. Kept in this browser only.

const KEY = "dopplerprint", DEFAULTS = { theme: "auto", units: "metric", view: "3d", stretch: 1, dock: "sound", open: true };
const saved = () => { try { return JSON.parse(localStorage.getItem(KEY)) || {}; } catch { return {}; } };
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

export function applyTheme() {
  const t = prefs.get("theme"), root = document.documentElement;
  if (t === "auto") delete root.dataset.theme; else root.dataset.theme = t;
}
