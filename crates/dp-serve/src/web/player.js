// One clock for sound, spectrogram and map. Runs silently when there is no audio or it is muted by autoplay.

export class Player extends EventTarget {
  constructor() {
    super();
    Object.assign(this, { audio: new Audio(), dur: 0, t: 0, playing: false, speed: 1, silent: false, has: false, loop: false, url: null });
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
      this.emit("tick");
    };
    requestAnimationFrame(step);
  }
  get sounding() { return this.has && !this.silent; }
  emit(name) { this.dispatchEvent(new Event(name)); }

  load(blob, dur) {
    this.pause();
    if (this.url) URL.revokeObjectURL(this.url);
    this.url = blob ? URL.createObjectURL(blob) : null;
    this.has = !!blob; this.dur = dur; this.t = 0; this.loop = false;
    if (blob) this.audio.src = this.url; else this.audio.removeAttribute("src");
    this.emit("state"); this.emit("tick");
  }
  async play() {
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
