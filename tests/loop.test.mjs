// C-72: a held note loops with the voice of the take, without a click at the seam, at a change or at the release.
import { test } from "node:test";
import assert from "node:assert/strict";
import { seamless } from "../web/editor/src/loop.ts";
import { tune } from "./core.mjs";

const R = 44100;
let Player;
globalThis.sampleRate = R;
globalThis.AudioWorkletProcessor = class { port = { postMessage() {} }; };
globalThis.registerProcessor = (_, c) => (Player = c);
await import("../web/editor/src/worklet.js");

/** largest second difference: a click stands far above what the voice itself does */
const edge = (y) => { let m = 0; for (let i = 2; i < y.length; i++) m = Math.max(m, Math.abs(y[i] - 2 * y[i - 1] + y[i - 2])); return m; };
const note = (m, len = 0.4) => Float32Array.from(tune([[0.1, len + 0.2, m]], len + 0.4)).slice(0.2 * R, (0.2 + len) * R);
function run(p, n) {
  const o = [];
  for (let i = 0; i < n; i += 128) { const c = [new Float32Array(128), new Float32Array(128)]; p.process([], [c]); o.push(...c[0]); }
  return Float32Array.from(o);
}

test("the loop has no click, at any pitch", () => {
  for (const m of [40.3, 47.1, 55.55, 60, 66.6, 74.2]) {
    const y = note(m);
    const l = seamless(y, R);
    const three = Float32Array.from([...l, ...l, ...l]);
    assert.ok(edge(three) <= 1.2 * edge(y), `${m}: ${edge(three)} against ${edge(y)}`);
    assert.ok(l.length > y.length - 0.05 * R, "almost the whole note");
    // the level holds at the seam
    const rms = (v) => Math.sqrt(v.reduce((s, x) => s + x * x, 0) / v.length);
    assert.ok(rms(l.slice(0, 0.03 * R)) > 0.8 * rms(y) && rms(l.slice(0, 0.03 * R)) < 1.2 * rms(y), `level at ${m}`);
  }
});
test("no click at the start, at a new version, at the release, nor at play and stop", () => {
  const p = new Player();
  const send = (data) => p.port.onmessage({ data });
  const [a, b] = [note(60.3), note(62.1)];
  const top = Math.max(edge(a), edge(b));
  const song = Float32Array.from([...a, ...a, ...a]);
  send({ set: { out: song, src: song } });
  const out = [];
  send({ loop: seamless(a, R) });
  out.push(...run(p, 0.71 * R));
  send({ loop: seamless(b, R) });
  out.push(...run(p, 0.33 * R));
  send({ loop: null });
  const tail = run(p, 0.1 * R);
  out.push(...tail);
  assert.ok(tail.slice(0.02 * R).every((v) => v === 0), "silent 20 ms after the release");
  send({ play: 5000 });
  out.push(...run(p, 0.1 * R));
  send({ play: 9123 });
  out.push(...run(p, 0.1 * R));
  send({ stop: true });
  out.push(...run(p, 0.1 * R));
  assert.ok(edge(out) <= 1.3 * top, `${edge(out)} against ${top}`);
});
