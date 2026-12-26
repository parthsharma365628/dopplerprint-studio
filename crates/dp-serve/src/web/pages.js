// The pages around the tool: the welcome page, the samples, and the strip that says where you are and leads back.
import { h } from "./dom.js";
import { STATUS } from "./explain.js";
import { statusOf } from "./library.js";

export const SAMPLES = [
  { id: "two-passes", title: "Two legs of one flight", note: "The plane curves around the spot, so only one place fits.", ends: "Located, with one place left", alt: "Map with one small outlined area beside a curving flight", audio: "two-passes" },
  { id: "one-pass", title: "One straight pass", note: "The sound fits two mirror-image spots, one on each side of the flight.", ends: "Located, but two places are left", alt: "Map with two outlined areas, one on each side of a straight flight", audio: "one-pass" },
  { id: "wrong-hour", title: "What a wrong start time does", note: "The same sound as the straight pass, searched with a clock set half an hour wrong on purpose. The app should refuse to name a place, and it does.", ends: "No answer, on purpose", alt: "Map of the searched area with no answer marked", audio: "one-pass" },
];
/** Said over the map of a sample that is meant to have no answer. */
export const ON_PURPOSE = "This map is empty on purpose. The clock was set half an hour wrong, so no logged flight fits, and the app won't guess. The circle is the area it searched.";
/** The guided look: a sample that is found, one that can't settle the side, and one where the right answer is no answer. */
export const TOUR = [
  ["two-passes", "A recording that gives its spot away", "Press play. The magenta lines below are the engine note, and it drops as the plane goes by. The search tried every spot in the area and kept the ones where the logged flight would sound like this. The plane curved around the microphone, so only one place fits."],
  ["one-pass", "One straight pass fits two places", "This time the plane flew straight past once. A microphone the same distance away on the other side would have heard the same thing, so the outline covers both sides and the confidence is lower. A second plane on another path usually settles it."],
  ["wrong-hour", "Sometimes the right answer is no answer", "The same sound again, but the start time given is half an hour out. No flight in the log explains the curves well enough, so no location is given. With your own recordings, check the start time and time zone first."],
];
export const madeOf = () => h("p", { className: "hint" }, "Samples use a real logged flight over Marion, Ohio. The engine sound was simulated for a known spot, then located by the real engine.");

/** The welcome page. `latest` holds the newest recordings, if there are any. */
export function welcome(latest) {
  const way = (href, title, text, main) => h("a", { href, className: main ? "way main" : "way" }, h("strong", {}, title), h("span", {}, text));
  return [h("h1", {}, "Find where a recording was made from the planes you can hear in it"),
    h("p", { className: "lead" }, "A passing plane's engine note falls in a way that depends on where you stand. Compare that with public flight logs and the recording gives away its spot."),
    h("div", { className: "ways" },
      way("#new", "Locate a recording", "Use a clip of your own with a plane passing by.", true),
      way("#samples", "See samples", "Open three finished results, no download."),
      way("#guide", "How to use it", "From recording to reading the answer.")),
    latest.length > 0 && h("section", { id: "latest" }, h("h2", {}, "Your latest recordings"),
      h("ul", { className: "list" }, latest.map((j) => h("li", {}, h("a", { href: `#job-${j.id}` }, h("strong", {}, j.file_name), h("em", { className: `tag ${statusOf(j)}` }, STATUS[statusOf(j)] || statusOf(j)))))),
      h("p", {}, h("a", { href: "#recordings" }, "See all my recordings")))];
}

export const samplesPage = () => h("div", { className: "sheet" },
  h("h1", {}, "Samples"),
  h("p", {}, "Finished results to look around in, each with its sound, map and 3D view. They are not your recordings, and they open without an engine or a download."),
  h("ul", { className: "samples" }, SAMPLES.map((s) => h("li", {}, h("a", { href: `#example-${s.id}` },
    h("img", { src: `samples/${s.id}.jpg`, alt: s.alt, width: 640, height: 400 }),
    h("div", {}, h("h2", {}, s.title), h("p", {}, s.note), h("p", { className: "ends" }, s.ends), h("span", { className: "button" }, "Open this sample")))))),
  h("section", { className: "note stack" }, h("h2", {}, "New to this?"), h("p", {}, "The guided tour opens all three in order and points out what to notice in each."), h("p", {}, h("a", { className: "button", href: "#tour-1" }, "Take the guided tour"))),
  madeOf());

/** The strip above every inner page: back to a named place, and what this is when it isn't the user's own. */
export function strip(view, id) {
  const sample = view === "example" || (view === "plane" && id === "example") || view === "tour" || /^example-/.test(id);
  const [href, text] = view === "home" ? [] : view === "trace" ? [sample ? `#${id}` : `#job-${id}`, "Back to the result"] : view === "again" ? [`#job-${id}`, "Back to the result"]
    : view === "job" ? ["#recordings", "Back to my recordings"] : view === "several" ? ["#new", "Back to Locate"] : view === "plane" && id ? ["#plane", "Back to Find a plane"] : sample ? ["#samples", "Back to samples"] : ["#home", "Back to home"];
  return href && { sample, kids: [h("a", { href, className: "back" }, text), sample && h("strong", {}, "Sample, not your recording"), sample && h("a", { href: view === "plane" ? "#plane" : "#new", className: "own" }, view === "plane" ? "Try your own" : "Locate your own")] };
}
/** The tab each view belongs to. */
export const TAB = { new: "new", several: "new", again: "new", plane: "plane", recordings: "recordings", job: "recordings", samples: "samples", example: "samples", tour: "samples", guide: "guide", how: "guide", home: "home" };
export const NAMES = { home: "", new: "Locate a recording", again: "Locate a recording", several: "Several recordings", plane: "Find a plane", recordings: "My recordings", job: "Result", samples: "Samples", example: "Sample", tour: "Guided tour", guide: "Guide", how: "Guide", trace: "Curves" };
