// Every call to the local engine goes through here; docs/WEB.md lists the endpoints.

import { prefs } from "./prefs.js";

export class ApiError extends Error {
  constructor(message, status) { super(message); this.status = status; }
}

async function call(path, options = {}) {
  let r;
  try { r = await fetch(path, { cache: "no-store", ...options }); }
  catch { throw new ApiError("Can't reach the engine. Check that DopplerPin is still running.", 0); }
  const body = await r.json().catch(() => null);
  if (!r.ok) throw new ApiError(body?.error || `The engine answered with an error (HTTP ${r.status}).`, r.status);
  if (body === null) throw new ApiError("The engine sent an answer this page can't read.", r.status);
  return body;
}

/** A search's form with where it runs, from Settings. The usual choice goes without saying. */
const DEVICES = { "cpu card": null, "cpu cpu": "cpu", "card card": "cuda", "card cpu": "cuda-light" };
const here = ({ device: _, ...form }) => {
  const device = DEVICES[`${prefs.get("light")} ${prefs.get("heavy")}`];
  return device ? { ...form, device } : form;
};

const job = (id) => `/api/jobs/${encodeURIComponent(id)}`;

export const info = () => call("/api/info");
/** The newest recordings, without their files, and how many there are in all: {jobs, total}. With `before`, the ones older than that recording. */
export const jobs = (before) => call(`/api/jobs${before ? `?before=${encodeURIComponent(before)}` : ""}`);
export const getJob = (id) => call(job(id));
export const remove = (id) => call(job(id), { method: "DELETE" });
const post = (path, body) => call(path, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
/** Turns the address for a phone on this network on or off: {url, code: rows of 0 and 1, ip, addresses: [{ip, name, unlikely}]}, or {url: null}. */
export const phone = (on, ip) => post("/api/phone", { on, ...(ip && { ip }) });
/** How far a phone got: {step: "waiting", "reached", "open" or null}. */
export const phoneStep = () => call("/api/phone");
export const rerun = (id, form) => post(`${job(id)}/rerun`, here(form));
/** Propeller planes about to pass a place: {area, planes: [{name, type_code, engine, in_s, distance_m, altitude_m}]}. */
export const overhead = (near, ground_m, source) => post("/api/overhead", { near, ground_m, source });
/** What a search would take: {days, windows, checkable, download_gb, disk_gb, used_gb, limit_gb, free_gb?, search_s: [without, with the chance check], device}. */
export const estimate = (form) => post("/api/estimate", here(form));
// Tells the server which checks come from this page: a newer one replaces the one before.
const PAGE = Math.random().toString(36).slice(2);
/** What can be told about a file before a search: {saved: {t, wall, is_start} | null, heard: {duration_s, verdict, passes_s, why} | null, error}. */
export const look = (file, signal, page = "") => call("/api/look", { signal, method: "POST", headers: { "Content-Type": "application/octet-stream", "X-Filename": encodeURIComponent(file.name), "X-Page": PAGE + page }, body: file });
/** The path of a plane heard in two or three recordings: {status: "found", "several" or "unknown", message, duration_s, recordings, curve, flights}. */
export const findPlane = ({ clocks, recordings, files }, signal) => call("/api/plane", { signal, method: "POST", headers: { "Content-Type": "application/octet-stream", "X-Plane": encodeURIComponent(JSON.stringify({ clocks, recordings })), "X-Page": `${PAGE}plane` }, body: new Blob(files) });
/** Keeps a flight log for searches: {id, name, holds: {aircraft, from, to, positions}}. */
export const sendLog = (file) => call("/api/logs", { method: "POST", headers: { "Content-Type": "application/octet-stream", "X-Filename": encodeURIComponent(file.name) }, body: file });
/** How passes are found in a recording, step by step. */
export const trace = (id, settings) => post(`${job(id)}/trace`, { settings });
/** The pass a hand-drawn curve gives. */
export const fitCurve = (id, settings, points, snap) => post(`${job(id)}/fit`, { settings, points, snap });

/** Uploads with progress (0..1), which fetch can't report. */
export function upload(file, form, onProgress) {
  return new Promise((resolve, reject) => {
    const x = new XMLHttpRequest();
    x.open("POST", "/api/jobs");
    x.setRequestHeader("Content-Type", "application/octet-stream");
    x.setRequestHeader("X-Filename", encodeURIComponent(file.name));
    x.setRequestHeader("X-Locate", encodeURIComponent(JSON.stringify(here(form))));
    x.upload.onprogress = (e) => e.lengthComputable && onProgress(e.loaded / e.total);
    x.onload = () => {
      let body = {};
      try { body = JSON.parse(x.responseText); } catch { /* reported below */ }
      if (x.status === 202) resolve(body);
      else reject(new ApiError(body.error || `The upload failed (HTTP ${x.status}).`, x.status));
    };
    x.onerror = () => reject(new ApiError("The upload was interrupted. Check that DopplerPin is still running.", 0));
    x.send(file);
  });
}

/** A finished job's result files, in the shape the bundled samples use. */
export async function loadResult(j) {
  const missing = [];
  // Each file stands alone: without the map layers or the picture the answer is still the answer.
  const get = (kind, what) => (j.files[kind] ? call(j.files[kind]).catch((e) => { console.warn(`${kind}:`, e.message); missing.push(what); return null; }) : null);
  const [result, geojson, spectrogram] = await Promise.all([get("json", "full details"), get("geojson", "map layers"), get("spectrogram", "picture of the sound")]);
  return { result: result?.status ? result : fromSummary(j.outcome), geojson, spectrogram, missing };
}

/** One possible match of a finished job, with its own values and map: {result, geojson}. */
export async function loadPossible(j, rank) {
  const [result, geojson] = await Promise.all(["json", "geojson"].map((ext) => call(`${job(j.id)}/files/possible-${rank}.${ext}`)));
  return { result, geojson };
}

/** Backends that write no report (`serve --demo`) still give an outcome summary. */
function fromSummary(o) {
  const s = o.summary || {};
  return {
    status: o.status, message: o.message, location: s.best, confidence: s.confidence ? { level: s.confidence } : null,
    alternatives: s.alternative ? [s.alternative] : [],
    aircraft: (s.aircraft || []).map((a, i) => ({ event: i + 1, t_audio_s: a.t_audio_s, icao24: a.label, registration: a.label, type_code: a.type_code, engine: a.jet ? "jet" : "unknown" })),
  };
}

export async function audioBlob(url) {
  const r = await fetch(url);
  if (!r.ok) throw new ApiError("The recording can't be loaded for playback.", r.status);
  return r.blob();
}

/** Bundled example; works without the engine. */
export async function loadSample(id) {
  const r = await fetch(`samples/${id}.json`);
  if (!r.ok) throw new ApiError("That sample can't be loaded.", r.status);
  return r.json();
}
