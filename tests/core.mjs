// The wasm core in Node, as the editor's worker drives it.
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
export async function core(file = new URL("../web/editor/src/gen/poptune.wasm", import.meta.url)) {
  const { instance } = await WebAssembly.instantiate(readFileSync(file));
  const w = instance.exports;
  const put = (b, f) => {
    const p = w.alloc(b.length);
    new Uint8Array(w.memory.buffer, p, b.length).set(b);
    const n = f(p, b.length);
    w.release(p, b.length);
    return read(n);
  };
  const read = (n) => {
    const b = new Uint8Array(w.memory.buffer, w.out(), Math.abs(n)).slice();
    if (n < 0) throw new Error(new TextDecoder().decode(b));
    return b;
  };
  return {
    w,
    load: (b) => JSON.parse(new TextDecoder().decode(put(b, w.load))),
    raw: (q) => new TextDecoder().decode(put(new TextEncoder().encode(JSON.stringify(q)), w.call)),
    call(q) { return JSON.parse(this.raw(q)); },
    render: (a, b, src = false) => { const p = w.render(a, b, src); return new Float32Array(w.memory.buffer, p, b - a).slice(); },
    export: (bits) => read(w.export(bits)),
    midi: () => read(w.midi()),
  };
}
/** A sung-like test tune: harmonics under formants. notes: [start s, length s, MIDI] */
export function tune(notes, secs, rate = 44100) {
  const x = new Float32Array(Math.round(secs * rate));
  const env = (f) => [[700, 110], [1220, 120], [2600, 160]].reduce((s, [c, b]) => s + 1 / Math.sqrt(1 + ((f - c) / b) ** 2), 0) / (1 + f / 800);
  for (const [s, l, m] of notes) {
    const a = Math.round(s * rate), n = Math.round(l * rate), f0 = 440 * 2 ** ((m - 69) / 12);
    for (let i = 0; i < n; i++) {
      const g = Math.min(1, Math.min(i, n - i) / (0.008 * rate));
      let v = 0;
      for (let h = 1; h * f0 < 6000; h++) v += env(h * f0) * Math.cos((2 * Math.PI * h * f0 * i) / rate);
      x[a + i] += 0.12 * g * v * Math.sqrt(f0 / 200);
    }
  }
  return x;
}
export function wav(x, rate = 44100) {
  const b = Buffer.alloc(44 + x.length * 4);
  b.write("RIFF", 0); b.writeUInt32LE(36 + x.length * 4, 4); b.write("WAVEfmt ", 8); b.writeUInt32LE(16, 16);
  b.writeUInt16LE(3, 20); b.writeUInt16LE(1, 22); b.writeUInt32LE(rate, 24); b.writeUInt32LE(rate * 4, 28);
  b.writeUInt16LE(4, 32); b.writeUInt16LE(32, 34); b.write("data", 36); b.writeUInt32LE(x.length * 4, 40);
  x.forEach((v, i) => b.writeFloatLE(v, 44 + 4 * i));
  return b;
}
/** the browser of the tests: $CHROME, else the last headless shell of Playwright */
export function browser() {
  if (process.env.CHROME) return process.env.CHROME;
  const dir = join(homedir(), ".cache/ms-playwright");
  const all = existsSync(dir) ? readdirSync(dir).filter((d) => d.startsWith("chromium_headless_shell")).sort() : [];
  return all.length ? join(dir, all.at(-1), "chrome-headless-shell-linux64/chrome-headless-shell") : undefined;
}
