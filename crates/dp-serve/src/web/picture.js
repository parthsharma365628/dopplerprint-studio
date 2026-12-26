// The map as a picture or a short film: what is on screen, with its pins, the answer in words, and the map credits.
import { h } from "./dom.js";
import { css } from "./timeline.js";

/** The same credits the map shows, for what is on it now. */
export const credits = ({ s, map }, paper) => ["DopplerPin", "Flights: adsb.lol (ODbL)", !paper && s.imagery && s.base === "imagery" ? "Imagery: USGS" : `${s.online ? "OpenFreeMap" : "Overture Maps"}, © OpenStreetMap contributors`,
  !paper && (map.getTerrain() || (s.online && s.terrain && s.base === "terrain")) && "Terrain: Mapzen, USGS"].filter(Boolean).join(". ");

/** Draws the current frame. Call it from the map's "render" event, while the frame is still in the canvas. */
export function compose(out, map, { title, line, note }) {
  const src = map.map.getCanvas(), k = src.width / src.clientWidth, W = src.width, foot = Math.round(96 * k), H = src.height + foot, g = out.getContext("2d");
  if (out.width !== W || out.height !== H) { out.width = W; out.height = H; }
  g.drawImage(src, 0, 0);
  g.save(); g.scale(k, k);
  const label = (text, x, y) => { g.font = "600 14px Barlow, sans-serif"; g.textAlign = "left"; g.textBaseline = "middle"; g.lineJoin = "round"; g.lineWidth = 4; g.strokeStyle = css("--halo"); g.strokeText(text, x, y); g.fillStyle = css("--ink"); g.fillText(text, x, y); };
  const box = src.getBoundingClientRect();
  for (const [id, m] of map.pins) {
    const el = m.getElement(), r = (el.querySelector("svg") || el).getBoundingClientRect(), x = r.x - box.x + r.width / 2, y = r.y - box.y + (id === "test" ? r.height : r.height / 2); // the pin you drag points with its tip
    if (!r.width) continue;
    g.beginPath();
    if (id === "truth") { g.moveTo(x, y - 10); g.lineTo(x + 9, y); g.lineTo(x, y + 10); g.lineTo(x - 9, y); g.closePath(); g.fillStyle = css("--ink"); g.fill(); g.lineWidth = 2; g.strokeStyle = css("--halo"); g.stroke(); }
    else if (id === "best") { g.arc(x, y, 19, 0, 7); g.lineWidth = 3; g.strokeStyle = css("--magenta"); g.stroke(); g.beginPath(); g.arc(x, y, 8, 0, 7); g.fillStyle = css("--magenta"); g.fill(); }
    else { g.arc(x, y, 9, 0, 7); g.fillStyle = css("--halo"); g.fill(); g.lineWidth = 3; g.strokeStyle = css(id === "plane" || id === "test" ? "--blue" : id === "guess" ? "--muted" : "--magenta"); g.stroke(); }
    const name = el.querySelector("span"), text = name?.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && name.textContent; if (text) label(text, x + r.width / 2 + 4, y);
  }
  const live = map.s.three && map.scene.live && map.scene.project(map.scene.live.at); if (live && note) label(note, live[0] + 26, live[1] - 26);
  const w = W / k, top = src.height / k;
  g.fillStyle = css("--panel"); g.fillRect(0, top, w, foot / k); g.textAlign = "left"; g.textBaseline = "alphabetic";
  g.fillStyle = css("--ink"); g.font = '600 24px "Barlow Condensed", Barlow, sans-serif'; g.fillText(title, 18, top + 32, w - 36);
  g.font = "400 14px Barlow, sans-serif"; g.fillStyle = css("--muted"); g.fillText(line, 18, top + 56, w - 36);
  g.font = "400 12px Barlow, sans-serif"; g.fillText(credits(map), 18, top + 80, w - 36);
  g.restore();
}

const give = (blob, name) => { const url = URL.createObjectURL(blob); h("a", { href: url, download: name }).click(); setTimeout(() => URL.revokeObjectURL(url), 60000); };

export function still(map, words, name) {
  return new Promise((done, fail) => {
    map.map.once("render", () => {
      try { const cv = h("canvas"); compose(cv, map, words()); cv.toBlob((b) => (b ? (give(b, `${name}.png`), done()) : fail(new Error("The picture couldn't be made."))), "image/png"); } catch (e) { fail(e); }
    });
    map.map.triggerRepaint();
  });
}

export const canFilm = () => typeof MediaRecorder !== "undefined" && !!HTMLCanvasElement.prototype.captureStream;

/** Films from now on. Gives {pause, resume, stop}: `stop` saves the film. The recording's own sound goes with it where the browser allows. */
export function film(map, words, name, sound) {
  const cv = h("canvas"), draw = () => compose(cv, map, words());
  draw();
  const stream = cv.captureStream(30);
  sound?.getAudioTracks().forEach((t) => stream.addTrack(t));
  const type = ["video/mp4;codecs=avc1.42E01E,mp4a.40.2", "video/webm;codecs=vp9,opus", "video/webm"].find((t) => MediaRecorder.isTypeSupported(t));
  const rec = new MediaRecorder(stream, { ...(type && { mimeType: type }), videoBitsPerSecond: 8e6 }), parts = []; // with no type we know, the browser picks one
  let failed = null;
  rec.ondataavailable = (e) => e.data.size && parts.push(e.data);
  rec.onerror = (e) => { failed = e.error || new Error("unknown error"); };
  map.map.on("render", draw); rec.start(1000); map.map.triggerRepaint();
  return {
    pause: () => rec.state === "recording" && rec.pause(), resume: () => rec.state === "paused" && rec.resume(),
    stop: () => new Promise((done, fail) => {
      map.map.off("render", draw);
      const end = () => {
        stream.getVideoTracks().forEach((t) => t.stop());
        const kind = (rec.mimeType || type || parts[0]?.type || "video/webm").split(";")[0], blob = new Blob(parts, { type: kind });
        if (!blob.size) { fail(new Error(`The film couldn't be made${failed ? `: ${failed.message}` : ""}.`)); return; }
        give(blob, `${name}.${kind.split("/")[1] === "mp4" ? "mp4" : kind.split("/")[1] === "webm" ? "webm" : "video"}`); done();
      };
      if (rec.state === "inactive") end(); else { rec.onstop = end; rec.stop(); }
    }),
  };
}
