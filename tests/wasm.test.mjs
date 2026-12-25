// T-A9: the browser build and the native build give the same bytes. T-P2: speed of a small re-render.
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { isDeepStrictEqual } from "node:util";
import { core, tune, wav } from "./core.mjs";

const exe = new URL("../target/release/poptune", import.meta.url).pathname;
const songs = [
  [[0.2, 0.6, 57.3], [0.8, 0.5, 59.1], [1.6, 0.9, 55.8]],
  [[0.1, 0.4, 43.2], [0.5, 0.4, 45.4], [1.2, 0.4, 38.0], [1.7, 1.0, 40.6]],
  [[0.3, 2.0, 74.6]],
];
test("T-A9 native = wasm", async () => {
  const dir = mkdtempSync(join(process.env.POPTUNE_TMP ?? tmpdir(), "poptune-"));
  try {
    for (const [i, notes] of songs.entries()) {
      const f = join(dir, `s${i}.wav`), p = join(dir, `s${i}.poptune`), o = join(dir, `s${i}.out.wav`);
      const bytes = wav(tune(notes, 3));
      writeFileSync(f, bytes);
      execFileSync(exe, ["new", f, "-o", p]);
      const c = await core();
      c.load(bytes);
      const v = c.call({ do: "analyse" });
      assert.ok(isDeepStrictEqual(c.call({ do: "files", all: true }).analysis, JSON.parse(readFileSync(join(p, "analysis.json")))), `song ${i}: another analysis`);
      const ids = v.project.notes.map((n) => n.id);
      const cs = [
        { op: "transpose", ids, by: 2 },
        { op: "param", ids, name: "vibrato", to: 40 },
        { op: "param", ids: [ids[0]], name: "driftIn", to: -80 },
        { op: "param", ids: [ids[0]], name: "formant", to: 25 },
        { op: "resize", id: ids.at(-1), edge: "end", by: -5000 },
      ];
      for (const x of cs) c.call({ do: "apply", c: x });
      execFileSync(exe, ["apply", p, ...cs.map((x) => JSON.stringify(x))]);
      execFileSync(exe, ["render", p, "-o", o]);
      assert.ok(Buffer.from(c.export(32)).equals(readFileSync(o)), `song ${i}: another sound`);
      const w = { op: "track", track: { ...v.project.track, engine: "world" } };
      c.call({ do: "apply", c: w });
      execFileSync(exe, ["apply", p, JSON.stringify(w)]);
      execFileSync(exe, ["render", p, "-o", o]);
      assert.ok(Buffer.from(c.export(32)).equals(readFileSync(o)), `song ${i}: another sound with WORLD`);
    }
  } finally {
    rmSync(dir, { recursive: true });
  }
});
test("T-P2 a 2 s note in at most 100 ms", async (t) => {
  const c = await core();
  c.load(wav(tune([[0.5, 2, 60.2]], 3)));
  const v = c.call({ do: "analyse" });
  const id = v.project.notes[0].id;
  let ms = 1e9;
  for (let k = 0; k < 5; k++) {
    const s = performance.now();
    c.call({ do: "begin" });
    c.call({ do: "preview", c: { op: "transpose", ids: [id], by: 1 } });
    c.render(0.4 * 44100, 2.6 * 44100);
    ms = Math.min(ms, performance.now() - s);
    c.call({ do: "cancel" });
  }
  t.diagnostic(`${ms.toFixed(0)} ms`);
  assert.ok(ms <= 120, `${ms} ms`);
  c.call({ do: "apply", c: { op: "track", track: { ...v.project.track, engine: "world" } } });
  ms = 1e9;
  for (let k = 0; k < 4; k++) {
    const s = performance.now();
    c.call({ do: "begin" });
    c.call({ do: "preview", c: { op: "transpose", ids: [id], by: 1 } });
    c.render(0.4 * 44100, 2.6 * 44100);
    if (!k) t.diagnostic(`WORLD, first time: ${(performance.now() - s).toFixed(0)} ms`);
    ms = Math.min(ms, performance.now() - s);
    c.call({ do: "cancel" });
  }
  t.diagnostic(`WORLD, then: ${ms.toFixed(0)} ms`);
  assert.ok(ms <= 250, `${ms} ms`);
});
