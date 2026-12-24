// One clock for sound, spectrogram and map. Runs silently when there is no audio or it is muted by autoplay.

export class Player extends EventTarget {
  constructor() {
    super();
    Object.assign(this, { audio: new Audio(), dur: 0, t: 0, playing: false, speed: 1, silent: false, has: false, loop: false, url: null, tone: null, only: false });
    this.audio.preservesPitch = true;
    const step = (now) => {
      requestAnimationFrame(step);
      const dt = Math.min(0.1, (now - (this.last || now)) / 1000);
      this.last = now;
      if (!this.playing) return;
      this.t = this.sounding ? this.audio.currentTime : this.t + dt * this.speed;
      if (this.t >= this.dur || (this.sounding && this.audio.ended)) {
        if (this.loop) { this.seek(0); return; }
        this.t = this.dur; this.pause();
      }
      this.tune(); this.emit("tick");
    };
    requestAnimationFrame(step);
  }
  get sounding() { return this.has && !this.silent; }
  emit(name) { this.dispatchEvent(new Event(name)); }

  load(blob, dur) {
    this.pause();
    if (this.url) URL.revokeObjectURL(this.url);
    this.url = blob ? URL.createObjectURL(blob) : null;
    this.has = !!blob; this.dur = dur; this.t = 0; this.loop = false; this.tone = null; if (this.only) this.engineOnly(false);
    if (blob) this.audio.src = this.url; else this.audio.removeAttribute("src");
    this.emit("state"); this.emit("tick");
  }
  /** Lets through only the engine's note and its overtones. `tone(t)` gives the lowest note in Hz at t seconds, or null. */
  engineOnly(on) {
    this.only = on && !!this.tone;
    if (this.only && !this.ctx) {
      // Once an element plays into a graph it stays there, so the plain path runs through the graph as well.
      const ctx = this.ctx = new AudioContext(), src = ctx.createMediaElementSource(this.audio);
      this.dry = ctx.createGain(); this.wet = ctx.createGain(); this.out = ctx.createGain();
      src.connect(this.dry).connect(this.out);
      this.bands = Array.from({ length: 10 }, () => { const f = ctx.createBiquadFilter(), g = ctx.createBiquadFilter(); for (const x of [f, g]) { x.type = "bandpass"; x.Q.value = 14; } src.connect(f).connect(g).connect(this.wet); return [f, g]; });
      this.wet.connect(this.out); this.out.connect(ctx.destination);
    }
    if (this.ctx) { this.ctx.resume(); this.dry.gain.value = this.only ? 0 : 1; this.wet.gain.value = this.only ? 5 : 0; this.tune(true); }
    this.emit("state");
  }
  tune(now) {
    if (!this.only) return;
    const f0 = this.tone?.(this.t), at = this.ctx.currentTime;
    this.bands.forEach((pair, i) => { const f = f0 ? Math.min(20000, f0 * (i + 1)) : 20; for (const x of pair) x.frequency.setTargetAtTime(f, at, now ? 0.001 : 0.05); });
  }
  /** The sound as a stream, for a film. */
  stream() {
    if (!this.sounding) return null;
    if (!this.ctx) return this.audio.captureStream?.() || this.audio.mozCaptureStream?.() || null;
    if (!this.tap) { this.tap = this.ctx.createMediaStreamDestination(); this.out.connect(this.tap); }
    return this.tap.stream;
  }
  async play() {
    this.ctx?.resume();
    if (!this.dur) return;
    if (this.t >= this.dur - 0.05) this.t = 0;
    this.playing = true;
    if (this.sounding) {
      this.audio.currentTime = this.t; this.audio.playbackRate = this.speed;
      try { await this.audio.play(); } catch (e) { if (e.name !== "AbortError") this.has = false; }
    }
    this.emit("state");
  }
  pause() { this.playing = false; this.audio.pause(); this.emit("state"); }
  toggle() { if (this.playing) this.pause(); else this.play(); }
  seek(t) { this.t = Math.max(0, Math.min(this.dur, t)); if (this.has) this.audio.currentTime = this.t; this.emit("tick"); }
  setSpeed(x) { this.speed = x; this.audio.playbackRate = x; }
  setSilent(on) { this.silent = on; if (this.playing) { if (on) this.audio.pause(); else this.play(); } this.emit("state"); }
}
