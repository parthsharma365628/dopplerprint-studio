// Plain-language text for the engine's codes and stages, and numbers in the units the person chose.
import { prefs } from "./prefs.js";
import { dayFirst } from "./when.js";

export const STATUS = {
  queued: "Waiting", running: "Working", found: "Located", needs_input: "Needs details", inconclusive: "Can't tell", error: "Failed",
};

export const STAGES = [
  ["audio", "Read the recording", "Decode the sound and turn it into a picture of pitch over time."],
  ["passes", "Listen for aircraft", "Find engine tones that fall in pitch as something flies past."],
  ["download", "Get the flight log", "Fetch public aircraft positions: 0.1 to 0.6 GB for the flights near a place, or about 3.5 GB for a whole day. Kept on this computer."],
  ["nationwide", "Search the whole country", "No place was given, so look for flights anywhere that fit. This is the slow way."],
  ["search", "Test every spot on the ground", "Work out what each spot would have heard, and compare it with the recording."],
  ["decoys", "Check it isn't chance", "Run the same search against flights from other times. The real answer should win clearly. This can take several minutes for a wide search."],
];

/** What to try next, by reason code. */
/** Said when the engine finds that noise nearly hides the plane. */
export const NOISY = "It is hard to make out over the noise. Wind, traffic, voices and other noisy sounds can change the answer.";

export const TIPS = {
  no_passes: "Use a clip where a propeller plane or helicopter can be heard coming and going. Jets high up rarely work.",
  no_flights: "Check the date, time zone and place. If they are right, no logged aircraft was close enough.",
  no_match: "Check the time zone first: a start time an hour out is the most common cause. Then widen “give or take”.",
  unknown_aircraft: "The aircraft may not have been broadcasting its position. Check the start time, or try a clip with another plane in it.",
  weak_fit: "A longer clip that includes the whole flyover gives the engine more to work with.",
  single_pass: "Add a rough place, or use a longer recording with a second aircraft in it.",
  chance_match: "Narrow “give or take” or the search radius if you can. Fewer flights to choose from means fewer lucky matches.",
  far_spots: "Places more than a kilometre apart fit this sound about as well. If you know the start time to within a few seconds, search again with that. A longer recording with a second plane in it also helps.",
  other_time: "A plane at another of the times searched fits as well. If you can narrow down the date, the time of day or the place, search again with that.",
  not_with_others: "Check this recording's start time and time zone. If they are right, open one of the other recordings and search from there without this one.",
  unchecked: "There wasn't enough flight data from other times to rule out luck. Running again after a full day is downloaded may fix it.",
  any_time: "Give the time of day within an hour if you can. Then the search can compare with other times and may settle on one plane.",
};

/** What to try after a search that broke off. Nothing about the recording or its time was judged, so no tips on those. */
export function failedTip(message = "") {
  if (/you stopped/i.test(message)) return "Change the details if you like, then search again.";
  if (/https?:|connect|timed out|dns|network/i.test(message)) return "This is about the internet connection, not your recording. Check it, then search again. What was already downloaded is kept.";
  if (/os error|denied|disk|no space/i.test(message)) return "This is about a file on this computer, not your recording. Close other copies of DopplerPin, check that its “data” folder can be written to and the disk isn't full, then search again.";
  return "Search again. If the same message comes back, something is wrong in the program or its flight data, not in your recording.";
}

const LEVEL = {
  high: "No other spot comes close to explaining the recording as well.",
  medium: "One other spot explains the recording fairly well too.",
  low: "Another spot explains the recording almost as well, so treat this as one of several candidates.",
};
export const confidenceText = (c) => LEVEL[c?.level] || "";

export const ENGINE = { piston: "propeller plane", turboprop: "turboprop", helicopter: "helicopter", jet: "jet, weaker evidence", unknown: "type unknown" };

const us = () => prefs.get("units") === "us", FT = 0.3048, MI = 1609.344;
const round = (x, n) => (Math.round(x / n) * n).toLocaleString("en-US");
export const metresText = (m) => (us() ? (m < 0.19 * MI ? `${round(m / FT, 10)} ft` : `${(m / MI).toFixed(m < 9.95 * MI ? 1 : 0)} mi`)
  : m < 995 ? `${round(m, 10)} m` : `${(m / 1000).toFixed(m < 9950 ? 1 : 0)} km`);
export const heightText = (m) => (us() ? `${round(m / FT, 10)} ft` : `${round(m, 5)} m`);
export const speedText = (v) => (us() ? `${Math.round(v / 0.514444)} knots` : `${Math.round(v * 3.6)} km/h`);
export const climbText = (v) => (us() ? `${round(Math.abs(v) / FT * 60, 50)} ft/min` : `${Math.abs(v).toFixed(1)} m/s`);
export const areaText = (km2) => (us() ? (km2 < 0.26 ? `${Math.round(km2 * 247.105)} acres` : `${(km2 / 2.58999).toFixed(km2 < 26 ? 1 : 0)} sq mi`)
  : km2 < 0.1 ? `${Math.round(km2 * 100)} hectares` : `${km2.toFixed(km2 < 10 ? 1 : 0)} km²`);
const POINTS = ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"];
/** "SW" or, in a sentence, "south-west". */
export const compass = (deg, words) => { const p = POINTS[Math.round((deg % 360) / 45) % 8]; return words ? p : p.split("-").map((x) => x[0].toUpperCase()).join(""); };
/** A round top and step, in metres, for an axis reaching `m`. */
export function axis(m, height) {
  const unit = us() ? (height || m < 0.5 * MI ? FT : MI) : 1, x = Math.max(m / unit, 1), p = 10 ** Math.floor(Math.log10(x / 2)), step = [1, 2, 2.5, 5, 10].map((k) => k * p).find((k) => x / k <= 3);
  return { step: step * unit, max: Math.max(x, step) * unit * 1.02 };
}
export const coordText = (lat, lon) => `${lat.toFixed(5)}, ${lon.toFixed(5)}`;
export const sentence = (s) => (s ? dayFirst(s[0].toUpperCase() + s.slice(1) + (/[.!?]$/.test(s) ? "" : ".")) : "");
export const secondsText = (s) => { const a = Math.abs(s); return a < 90 ? `${Math.round(a)} seconds` : a < 5400 ? `${Math.round(a / 60)} minutes` : `${(a / 3600).toFixed(1)} hours`; };
