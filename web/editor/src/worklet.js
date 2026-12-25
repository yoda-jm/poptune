/** Plays the rendered sound, a note in a loop while it is held, and the reference tone.
 *  Nothing starts, stops or changes at once: every voice has a 10 ms fade, so there is no click. */
class Player extends AudioWorkletProcessor {
  constructor() {
    super();
    Object.assign(this, { out: null, src: null, song: null, loop: null, old: [], compare: false, mix: 0, tone: 0, level: 0, phase: 0, tick: 0 });
    this.port.onmessage = ({ data: m }) => {
      if (m.set) {
        this.drop("song");
        this.drop("loop");
        Object.assign(this, { out: m.set.out, src: m.set.src, tone: 0, old: [] });
      }
      if (m.y && this.out) this.out.set(m.y, m.a);
      if (m.play !== undefined) {
        this.drop("loop");
        this.drop("song");
        this.song = { at: m.play, g: 0 };
      }
      if (m.stop) this.drop("song");
      if (m.compare !== undefined) this.compare = m.compare;
      if (m.loop !== undefined) {
        // a new version of the same note goes on from the same place
        const at = this.loop && m.loop ? this.loop.at % m.loop.length : 0;
        this.drop("loop");
        if (m.loop?.length) this.loop = { y: m.loop, at, g: 0 };
      }
      if (m.tone !== undefined) this.tone = m.tone;
    };
  }
  /** lets a voice fade out */
  drop(k) {
    if (this[k]) this.old.push(this[k]);
    this[k] = null;
  }
  read(s) {
    if (s.y) {
      if (s.at >= s.y.length) s.at = 0;
      return s.y[s.at++];
    }
    if (!this.out || s.at >= this.out.length) return 0;
    const v = (1 - this.mix) * this.out[s.at] + this.mix * this.src[s.at];
    s.at++;
    return v;
  }
  process(_, [out]) {
    const o = out[0];
    const n = o.length;
    const e = 1 / (0.01 * sampleRate);
    for (let i = 0; i < n; i++) {
      let v = 0;
      this.mix += Math.max(-0.005, Math.min(0.005, (this.compare ? 1 : 0) - this.mix));
      for (const s of [this.song, this.loop])
        if (s) {
          s.g = Math.min(1, s.g + e);
          v += s.g * this.read(s);
        }
      if (this.old.length) {
        for (const s of this.old) {
          s.g -= e;
          if (s.g > 0) v += s.g * this.read(s);
        }
        this.old = this.old.filter((s) => s.g > 0);
      }
      if (this.song && this.out && this.song.at >= this.out.length) {
        this.song = null;
        this.port.postMessage({ end: true });
      }
      this.level += ((this.tone ? 0.12 : 0) - this.level) * 0.002;
      if (this.tone) this.freq = this.tone;
      if (this.level > 1e-4 && this.freq) {
        this.phase = (this.phase + this.freq / sampleRate) % 1;
        const p = 2 * Math.PI * this.phase;
        v += this.level * (Math.sin(p) + 0.3 * Math.sin(2 * p) + 0.1 * Math.sin(3 * p));
      }
      o[i] = v;
    }
    for (let c = 1; c < out.length; c++) out[c].set(o);
    if (this.song && (this.tick += n) >= 1024) {
      this.tick = 0;
      this.port.postMessage({ pos: this.song.at });
    }
    return true;
  }
}
registerProcessor("poptune-player", Player);
