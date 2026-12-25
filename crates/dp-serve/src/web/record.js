// Recording in the page: the sound as it is, with its start taken from this computer's clock.
import { h } from "./dom.js";
import { cut } from "./trim.js";
import { metresText } from "./explain.js";

const LONGEST = 20 * 60; // seconds
/** Why this page can't record, or null. Browsers give out the microphone only on https or on the computer the page came from. */
const cannot = () => (!globalThis.isSecureContext ? "You can record here only in a browser on the computer that runs Dopplerprint, or on a phone that scanned its code (“Record with your phone”). Otherwise record with another app and add the file."
  : !navigator.mediaDevices?.getUserMedia || typeof MediaRecorder === "undefined" ? "This browser can't record. Add a file instead." : null);
const pad = (n) => String(n).padStart(2, "0");

/** Starts recording. `tick({seconds, level})` runs ten times a second. Gives {stop}, which resolves to {file, start: Date}, or drops the sound with stop(false). */
async function record(tick) {
  // Speech clean-up would remove exactly the steady engine note this is about.
  const mic = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false } });
  let ctx;
  // A phone that falls asleep stops recording.
  const awake = navigator.wakeLock?.request("screen").catch(() => null);
  const off = () => { awake?.then((l) => l?.release()); mic.getTracks().forEach((t) => t.stop()); ctx?.close(); };
  try { return await listen(); } catch (e) { off(); throw e; }

  async function listen() {
    const type = ["audio/webm;codecs=pcm", "audio/webm;codecs=opus", "audio/mp4"].find((t) => MediaRecorder.isTypeSupported(t));
    const rec = new MediaRecorder(mic, { ...(type && { mimeType: type }), audioBitsPerSecond: 192000 }), parts = [];
    ctx = new AudioContext();
    const ear = ctx.createAnalyser(), wave = new Float32Array(ear.fftSize = 2048);
    ctx.createMediaStreamSource(mic).connect(ear);
    rec.ondataavailable = (e) => e.data.size && parts.push(e.data);
    const begun = new Promise((r, fail) => { rec.onstart = () => r(Date.now()); rec.onerror = (e) => fail(e.error || e); }), ended = new Promise((r) => { rec.onstop = r; });
    rec.start(1000);
    const from = await begun, timer = setInterval(() => {
      ear.getFloatTimeDomainData(wave);
      tick({ seconds: (Date.now() - from) / 1000, level: Math.sqrt(wave.reduce((s, v) => s + v * v, 0) / wave.length), over: rec.state === "inactive" });
    }, 100);
    return { stop: async (keep = true) => {
      if (rec.state !== "inactive") rec.stop();
      await ended; clearInterval(timer); off();
      const start = new Date(from), name = `Recorded ${start.getFullYear()}-${pad(start.getMonth() + 1)}-${pad(start.getDate())} ${pad(start.getHours())}.${pad(start.getMinutes())}.wav`;
      return keep ? { start, file: await cut(new File(parts, name, { type: rec.mimeType, lastModified: Date.now() }), 0, Infinity, name) } : null;
    } };
  }
}

/** The "Record here" button with its meter. `done({file, start})` gets the recording. */
export function recorder(done) {
  const why = cannot(), say = h("small", { id: "rec-note", role: "status" }, why || "Start before the plane is near and stop after it has gone. The start time fills in by itself."), level = h("meter", { id: "rec-level", min: 0, max: 1, value: 0, hidden: true, "aria-label": "Loudness" });
  const button = h("button", { type: "button", id: "rec", disabled: !!why }, "Record here");
  let on = null;
  const leaving = (e) => e.preventDefault();
  const stop = async () => {
    const now = on; on = null; button.disabled = true; level.hidden = true; removeEventListener("beforeunload", leaving);
    try { const r = await now.stop(); say.textContent = "Recorded. The start time comes from this device's clock, so check that the clock is right."; done(r); }
    catch { say.textContent = "Nothing could be recorded. Check the microphone, or add a file."; }
    button.disabled = false; button.textContent = "Record here";
  };
  button.addEventListener("click", async () => {
    if (on) { stop(); return; }
    button.disabled = true; say.textContent = "The browser asks whether this page may use the microphone.";
    try {
      on = await record(({ seconds, level: v, over }) => {
        if (!on) return;
        // 60 dB of range, as the ear hears it.
        level.value = Math.max(0, 1 + Math.log10(v + 1e-9) / 3);
        const t = `${Math.floor(seconds / 60)}:${pad(Math.floor(seconds % 60))}`;
        if (say.textContent !== t) say.textContent = t;
        if (over || seconds > LONGEST) stop();
      });
      button.textContent = "Stop recording"; level.hidden = false; addEventListener("beforeunload", leaving);
    } catch (e) { say.textContent = e.name === "NotAllowedError" ? "The microphone is blocked for this page. Allow it in the browser's address bar, or add a file." : e.name === "NotFoundError" ? "No microphone was found. Add a file instead." : "This browser couldn't record from the microphone. Add a file instead."; }
    button.disabled = false;
  });
  return h("div", { id: "rec-row" }, h("p", { className: "row" }, button, level), say);
}

/** Where recordings were really made, for those who asked to check the answer. Kept in this browser only: job id → [lng, lat]. */
const KEY = "dopplerprint-spots";
const all = () => { try { const v = JSON.parse(localStorage.getItem(KEY)); return v && typeof v === "object" ? v : {}; } catch { return {}; } };
export const spots = {
  get(id) { const s = all()[id]; return Array.isArray(s) && s.length === 2 && s.every(Number.isFinite) ? { lon: s[0], lat: s[1], mine: true } : null; },
  set(id, at) { const s = all(); if (at) s[id] = at; else delete s[id]; try { localStorage.setItem(KEY, JSON.stringify(s)); } catch { /* private window */ } },
};
/** What a known true spot says about the answer. */
export const truthText = (truth, distance, found) => (truth.mine
  ? found ? `You were ${metresText(distance)} from here, at the diamond on the map. That spot is kept in this browser only and was not used in the search.` : "You were at the diamond on the map. That spot is kept in this browser only and was not used in the search."
  : found ? `This is a sample with a known answer: the microphone was ${metresText(distance)} from here, at the diamond on the map.`
    : "This is a sample with a known answer: the microphone was at the diamond on the map, but the time given was half an hour out. Saying nothing is the right result.");
