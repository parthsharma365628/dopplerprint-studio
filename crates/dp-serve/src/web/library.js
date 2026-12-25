// "My recordings": a list you can search and narrow down, with every located one on the map.
import { h } from "./dom.js";
import { STATUS } from "./explain.js";

const when = (s) => new Date(s * 1000).toLocaleString([], { dateStyle: "medium", timeStyle: "short" });
export const statusOf = (j) => j.outcome?.status || j.state;
/** Where a located recording was made. Anything else has no place on the map. */
export const spotOf = (j) => (statusOf(j) === "found" && j.outcome.summary?.best ? [j.outcome.summary.best.lon, j.outcome.summary.best.lat] : null);
const heard = (j) => (j.outcome?.summary?.aircraft || []).map((a) => a.label).filter(Boolean);
const text = (j) => [j.file_name, j.form.near, j.form.claim, STATUS[statusOf(j)], when(j.created), ...heard(j)].join(" ").toLowerCase();

const SHOW = [["all", "All", () => true], ["found", "Located", (j) => statusOf(j) === "found"], ["other", "Not located", (j) => j.state === "done" && statusOf(j) !== "found"], ["busy", "Running", (j) => j.state !== "done"]];

/** `on` is {remove(job), show(jobs), point(job | null), more()}: `more` loads older recordings and draws the list again; `show` gets the jobs listed now, `point` the one under the pointer. `kept` holds the choices made here, for the next drawing. */
export function library(jobs, on, total, kept = {}) {
  kept.kind ??= "all"; kept.find ??= "";
  const list = h("ul", { className: "list jobs" }), none = h("p", { className: "hint", role: "status" });
  const row = (j) => {
    const s = statusOf(j), planes = heard(j), c = j.outcome?.summary?.confidence;
    return h("li", { onpointerenter: () => on.point(j), onpointerleave: () => on.point(null), onfocusin: () => on.point(j), onfocusout: () => on.point(null) },
      h("a", { href: `#job-${j.id}` }, h("strong", {}, j.file_name), h("span", {}, when(j.created), j.form.near || j.form.claim ? `, ${j.form.near || `claimed ${j.form.claim}`}` : ""),
        planes.length > 0 && h("span", {}, `Heard ${[...new Set(planes)].join(", ")}`),
        h("em", { className: `tag ${s}` }, STATUS[s] || s, s === "found" && c ? `, ${c} confidence` : "", j.attempt > 1 ? `, search ${j.attempt}` : "")),
      h("button", { type: "button", className: "plain", "aria-label": `Delete ${j.file_name}`, onclick: () => on.remove(j) }, "Delete"));
  };
  const draw = () => {
    const test = SHOW.find(([k]) => k === kept.kind)[2], words = kept.find.trim().toLowerCase(), hits = jobs.filter((j) => test(j) && words.split(/\s+/).every((w) => text(j).includes(w)));
    list.replaceChildren(...hits.map(row)); list.hidden = !hits.length;
    none.textContent = hits.length ? "" : "Nothing matches. Try fewer words, or show all.";
    on.show(hits);
  };
  const kinds = SHOW.filter(([k, , test]) => k === "all" || jobs.some(test));
  const tabs = h("div", { className: "seg", role: "group", "aria-label": "Which recordings" }, kinds.map(([k, t, test]) => h("button", { type: "button", "aria-pressed": String(k === kept.kind), "data-show": k,
    onclick: (e) => { kept.kind = k; for (const b of tabs.children) b.setAttribute("aria-pressed", b === e.currentTarget); draw(); } }, `${t} ${jobs.filter(test).length}`)));
  const out = [jobs.length > 3 && h("input", { type: "search", id: "find", value: kept.find, placeholder: "Find by name, place or aircraft", "aria-label": "Find a recording", oninput: (e) => { kept.find = e.target.value; draw(); } }),
    kinds.length > 2 && tabs, list, none, total > jobs.length && h("p", { className: "hint" }, `Showing and searching the newest ${jobs.length} of ${total}. `,
      h("button", { type: "button", id: "older", onclick: async (e) => { e.target.disabled = true; try { await on.more(); } finally { e.target.disabled = false; } } }, "Load older ones"))];
  draw();
  return out;
}
