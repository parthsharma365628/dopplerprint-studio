// Plain-language text for the engine's codes and stages.

export const STATUS = {
  queued: "Waiting", running: "Working", found: "Located", needs_input: "Needs details", inconclusive: "Can't tell", error: "Failed",
};

export const STAGES = [
  ["audio", "Read the recording", "Decode the sound and turn it into a picture of pitch over time."],
  ["passes", "Listen for aircraft", "Find engine tones that fall in pitch as something flies past."],
  ["download", "Get the flight log", "Fetch that day's public aircraft positions. About 3.5 GB the first time, then kept on this computer."],
  ["nationwide", "Search the whole country", "No place was given, so look for flights anywhere that fit. This is the slow way."],
  ["search", "Test every spot on the ground", "Work out what each spot would have heard, and compare it with the recording."],
  ["decoys", "Check it isn't chance", "Run the same search against flights from other times. The real answer should win clearly. This can take several minutes for a wide search."],
];

/** What to try next, by reason code. */
export const TIPS = {
  no_passes: "Use a clip where a propeller plane or helicopter can be heard coming and going. Jets high up rarely work.",
  no_flights: "Check the date, time zone and place. If they are right, no logged aircraft was close enough.",
  no_match: "Check the time zone first: a start time an hour out is the most common cause. Then widen “give or take”.",
  unknown_aircraft: "The aircraft may not have been broadcasting its position. Check the start time, or try a clip with another plane in it.",
  weak_fit: "A longer clip that includes the whole flyover gives the engine more to work with.",
  single_pass: "Add a rough place, or use a longer recording with a second aircraft in it.",
  chance_match: "Narrow “give or take” or the search radius if you can. Fewer flights to choose from means fewer lucky matches.",
  unchecked: "There wasn't enough flight data from other times to rule out luck. Running again after a full day is downloaded may fix it.",
};

const LEVEL = {
  high: "No other spot comes close to explaining the recording as well.",
  medium: "One other spot explains the recording fairly well too.",
  low: "Another spot explains the recording almost as well, so treat this as one of several candidates.",
};
export const confidenceText = (c) => LEVEL[c?.level] || "";

export const ENGINE = { piston: "propeller plane", turboprop: "turboprop", helicopter: "helicopter", jet: "jet, weaker evidence", unknown: "type unknown" };

export const metresText = (m) => (m < 995 ? `${Math.round(m / 10) * 10} m` : `${(m / 1000).toFixed(m < 9950 ? 1 : 0)} km`);
export const areaText = (km2) => (km2 < 0.1 ? `${Math.round(km2 * 100)} hectares` : `${km2.toFixed(km2 < 10 ? 1 : 0)} km²`);
export const coordText = (lat, lon) => `${lat.toFixed(5)}, ${lon.toFixed(5)}`;
export const sentence = (s) => (s ? s[0].toUpperCase() + s.slice(1) + (/[.!?]$/.test(s) ? "" : ".") : "");
export const secondsText = (s) => { const a = Math.abs(s); return a < 90 ? `${Math.round(a)} seconds` : a < 5400 ? `${Math.round(a / 60)} minutes` : `${(a / 3600).toFixed(1)} hours`; };
