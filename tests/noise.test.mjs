// The breaths and sibilants in the editor (C-37, C-38, C-39, the strip at the bottom).
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "playwright-core";
import { browser, tune, wav } from "./core.mjs";

const R = 44100;
let dir, server, b, p;
const errors = [];

/** Three notes; an "s" between the first two, a breath before the third. */
function take() {
  const x = tune([[0.3, 0.8, 60], [1.2, 0.7, 62], [2.7, 0.8, 57]], 3.8);
  let [seed, prev, smooth, low] = [1, 0, 0, 0];
  for (let i = 0; i < x.length; i++) {
    seed = (seed * 48271) % 2147483647;
    const w = 0.17 * (seed / 1073741824 - 1);
    const hiss = w - prev;
    prev = w;
    smooth += 0.25 * (w - smooth);
    low += 0.12 * (smooth - low);
    const t = i / R;
    x[i] += 0.001 * w + (t >= 1.1 && t < 1.2 ? 0.5 * hiss : t >= 2.1 && t < 2.5 ? 0.5 * (smooth - low) : 0);
  }
  return x;
}
const ready = () => p.waitForFunction(() => poptune.ed.project && !poptune.ed.busy && poptune.ed.w > 700);
const idle = () => p.evaluate(async () => { await poptune.ed.idle(); await new Promise((r) => requestAnimationFrame(() => r())); });
const noises = async () => { await idle(); return p.evaluate(() => structuredClone(poptune.ed.project.noises)); };
const gains = async () => (await noises()).map((z) => z.gain ?? 0);
const id = (s) => p.locator(`[data-id="${s}"]`);
const undo = () => p.evaluate(async () => { poptune.ed.undo(); await poptune.ed.idle(); });
/** middle of noise i in the strip */
const spot = async (i) => {
  const box = await p.locator("canvas").first().boundingBox();
  const [x, y] = await p.evaluate((i) => { const e = poptune.ed, [a, b] = e.noises[i]; return [(e.x(a) + e.x(b)) / 2, e.h - 18]; }, i);
  return [box.x + x, box.y + y];
};

before(async () => {
  dir = mkdtempSync(join(process.env.POPTUNE_TMP ?? tmpdir(), "poptune-noise-"));
  server = spawn(process.execPath, [new URL("../web/server/server.mjs", import.meta.url).pathname, "--port", "0", "--dir", join(dir, "projects")]);
  const url = await new Promise((ok) => server.stdout.on("data", (d) => ok(/http:\S+/.exec(d)[0])));
  writeFileSync(join(dir, "take.wav"), wav(take()));
  b = await chromium.launch({ executablePath: browser(), args: ["--no-sandbox"] });
  p = await (await b.newContext({ viewport: { width: 1200, height: 800 }, locale: "en-GB" })).newPage();
  p.on("pageerror", (e) => errors.push(e.message));
  await p.goto(url);
  await p.setInputFiles("input[type=file]", join(dir, "take.wav"));
  await ready();
});
after(async () => {
  await b?.close();
  server?.kill();
  if (dir) rmSync(dir, { recursive: true, force: true });
});

test("found, and set by kind", async () => {
  assert.deepEqual((await noises()).map((z) => z.kind), ["sibilant", "breath"]);
  await id("C-37").fill("-9");
  await id("C-37").blur();
  assert.deepEqual(await gains(), [0, -9]);
  await id("C-38").fill("4");
  await id("C-38").blur();
  assert.deepEqual(await gains(), [4, -9]);
  await undo();
  await undo();
  assert.deepEqual(await gains(), [0, 0]);
});

test("one alone, dragged in the strip", async () => {
  const [x, y] = await spot(1);
  await p.mouse.move(x, y);
  await p.mouse.down();
  await p.mouse.move(x, y + 20, { steps: 4 });
  await p.mouse.move(x, y + 40, { steps: 4 });
  await idle();
  assert.match(await p.evaluate(() => document.querySelector(".tag").innerText), /Breath\s*-10 dB/);
  if (process.env.SHOT) await p.screenshot({ path: process.env.SHOT });
  await p.mouse.up();
  assert.deepEqual(await gains(), [0, -10]);
  assert.equal(await id("C-37").inputValue(), "-10");
  await p.mouse.dblclick(x, y);
  assert.deepEqual(await gains(), [0, 0]);
  await undo();
  assert.deepEqual(await gains(), [0, -10]);
  await undo();
  assert.deepEqual(await gains(), [0, 0]);
});

test("a project saved before keeps its notes and its sound until they are asked for", async () => {
  await p.evaluate(() => poptune.ed.close());
  const f = join(dir, "projects", "take.poptune", "project.json");
  const q = JSON.parse(readFileSync(f, "utf8"));
  delete q.noises;
  writeFileSync(f, JSON.stringify(q));
  await p.evaluate(() => poptune.ed.open("take"));
  await ready();
  assert.equal(await noises(), undefined);
  assert.deepEqual(await p.evaluate(() => poptune.ed.project.notes.map((n) => [n.start, n.len])), q.notes.map((n) => [n.start, n.len]));
  await id("C-39").click();
  assert.equal((await noises()).length, 2);
  assert.deepEqual(errors, []);
});
