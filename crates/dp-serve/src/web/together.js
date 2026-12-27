// Several recordings made at the same spot, searched as one: choosing them, and what each one added.
import { h } from "./dom.js";
import { ENGINE } from "./explain.js";
import { dayFirst } from "./when.js";

const sound = (j) => j.source || j.id;
const MOST = 7;

/** Whether a search of `r` took more than one recording, and more than one counted. */
export const joint = (r) => (r?.recordings || []).filter((p) => p.role === "backs").length > 1;

const ROLE = {
  backs: ["Backs this spot", ""],
  left_out: ["Left out", "It doesn't back this spot. Its start time may be wrong, it may be from somewhere else, or its plane may be missing from the flight log."],
  no_passes: ["Not used", "No aircraft was heard in it."],
  no_flights: ["Not used", "No flight was logged near the place at its time."],
};

const CAUSES = "Its start time may be wrong, it may be from somewhere else, or its plane may be missing from the flight log.";
/** Why one was left out. Older results don't say. */
const WHY = {
  chance: `Its sound fits flights from other times about as well, so it says nothing about the spot. ${CAUSES}`,
  weak: `It has no clear match with a flight here. ${CAUSES}`,
  unchecked: "It matches a flight here, but too few planes flew at other times to tell that from chance.",
  alone: "It fits a spot that the first recording doesn't fit, and one recording can't overrule the first. Search it by itself to see that spot.",
};

/** The recordings behind a search of several. `job` holds their names in the same order; `bare` leaves out those of the others, and every time and plane. */
export function recordings(r, job, bare = false) {
  const parts = r?.recordings || [], also = job?.form?.also || [];
  if (parts.length < 2) return null;
  const n = parts.filter((p) => p.role === "backs").length, found = r.status === "found";
  const say = n > 1 ? `${n} of ${parts.length} recordings fit one spot together. Each was matched with the flights of its own time.` : "The recordings didn't back each other up, so this rests on one of them at most.";
  return h("section", { id: "together" }, h("h2", {}, "Recordings searched together"), h("p", {}, say),
    h("ul", { className: "list" }, parts.map((p, i) => {
      const [title, usual] = ROLE[p.role] || [p.role, ""], why = WHY[p.why] || usual, id = also[i - 1]?.id, name = i ? (!bare && also[i - 1]?.name) || `Recording ${i + 1}` : job?.file_name || "This recording";
      const planes = (p.aircraft || []).map((a) => `${a.registration || a.icao24.toUpperCase()} (${a.type_code || ENGINE[a.engine] || a.engine})`);
      const body = [h("strong", {}, name), !bare && h("span", {}, p.clock ? `Started ${dayFirst(p.clock.start_utc)}` : `Start given: ${dayFirst(new Date(p.start.nominal * 1000).toISOString().replace("T", " ").slice(0, 19))} UTC`), !bare && planes.length > 0 && h("span", {}, `Heard ${planes.join(", ")}`), why && h("span", {}, why),
        h("em", { className: `tag ${p.role === "backs" && found ? "found" : ""}` }, p.role === "backs" && !found ? "Fits the best candidate" : title)];
      return h("li", {}, id ? h("a", { href: `#job-${id}` }, body) : h("div", {}, body));
    })));
}

/** Lets a person say which other recordings were made at the same spot. `picked` (a Set of ids) keeps the choice between drawings; `search(list)` gets [{id, name}]. */
export function partners(job, jobs, picked, search) {
  const newest = new Map();
  for (const j of jobs) if (sound(j) !== sound(job) && j.state === "done" && j.form.start && !newest.has(sound(j))) newest.set(sound(j), j);
  // Those with the same place first, as they are the likeliest.
  const near = (j) => (j.form.near || j.form.claim || "").trim().toLowerCase(), own = near(job);
  const list = [...newest.values()].sort((a, b) => (near(b) === own) - (near(a) === own));
  if (!list.length || !job.form.start) return null;
  const go = h("button", { type: "button", id: "join", onclick: async () => {
    go.disabled = true;
    try { await search(list.filter((j) => picked.has(j.id)).map((j) => ({ id: j.id, name: j.file_name }))); } finally { draw(); }
  } }), full = h("p", { className: "hint", role: "status" });
  const draw = () => {
    go.disabled = !picked.size || picked.size > MOST; go.textContent = picked.size ? `Search these ${picked.size + 1} as one` : "Search as one";
    full.textContent = picked.size > MOST ? `At most ${MOST + 1} recordings can be searched together.` : "";
  };
  for (const id of [...picked]) if (!list.some((j) => j.id === id)) picked.delete(id);
  draw();
  return h("details", { id: "partners" }, h("summary", {}, "Other recordings from this spot?"),
    h("p", {}, "If you recorded more at exactly the same spot, on any day, search them as one. Planes on other paths can rule out the mirror spot, and several faint matches can add up. A recording that doesn't fit is left out."),
    own ? [h("fieldset", {}, h("legend", {}, "Made at the same spot"), list.map((j) => h("label", { className: "check" },
      h("input", { type: "checkbox", checked: picked.has(j.id), onchange: (e) => { if (e.target.checked) picked.add(j.id); else picked.delete(j.id); draw(); } }),
      h("span", {}, `${j.file_name}, ${dayFirst(j.form.start.replace("T", " ").replace(/(\.\d+)?([+-]\d\d:\d\d|Z)$/, ""))}${near(j) ? `, ${j.form.near || j.form.claim}` : ""}`)))),
    full, h("p", {}, go), h("p", { className: "hint" }, "It searches around the place given for this recording, and can take a few times as long as searching each one alone.")]
      : h("p", { className: "note" }, "This recording has no place to search near yet. Use “Change details and run again” to add one first."));
}
