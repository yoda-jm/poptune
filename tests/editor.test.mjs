// One test per control of docs/spec.md 6, in a real browser. Each gesture is checked on the project, on the
// help tag, and by one undo that restores the project exactly.
//   CHROME=/path/to/chrome node --test tests/editor.test.mjs
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "playwright-core";
import { browser, tune, wav } from "./core.mjs";

// pitches off the lanes by known amounts; notes 2 and 3 touch
const SONG = [[0.5, 0.6, 60.3], [1.4, 0.5, 62.2], [1.9, 0.5, 63.8], [2.9, 0.8, 57.1], [4.2, 0.6, 65.0]];
const R = 44100;
let dir, server, b, p, url;
const errors = [];

before(async () => {
  dir = mkdtempSync(join(process.env.POPTUNE_TMP ?? tmpdir(), "poptune-ed-"));
  server = spawn(process.execPath, [new URL("../web/server/server.mjs", import.meta.url).pathname, "--port", "0", "--dir", join(dir, "projects")]);
  url = await new Promise((ok) => server.stdout.on("data", (d) => ok(/http:\S+/.exec(d)[0])));
  writeFileSync(join(dir, "chant é.wav"), wav(tune(SONG, 5.5)));
  b = await chromium.launch({ executablePath: browser(), args: ["--no-sandbox", "--autoplay-policy=no-user-gesture-required"] });
  const c = await b.newContext({ viewport: { width: 1400, height: 800 }, locale: "fr-FR", acceptDownloads: true });
  p = await c.newPage();
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", (m) => m.type() === "error" && !/409/.test(m.text()) && errors.push(m.text()));
  await p.goto(url);
  await p.setInputFiles("input[type=file]", join(dir, "chant é.wav"));
  await ready();
});
after(async () => {
  await b?.close();
  server?.kill();
  if (dir) rmSync(dir, { recursive: true, force: true });
});

const ready = () => p.waitForFunction(() => poptune.ed.project && !poptune.ed.busy && poptune.ed.w > 900);
const idle = () => p.evaluate(async () => { await poptune.ed.idle(); await new Promise((r) => requestAnimationFrame(() => r())); });
const project = async () => { await idle(); return p.evaluate(() => structuredClone(poptune.ed.project)); };
const notes = async () => (await project()).notes;
const get = (k) => p.evaluate((k) => { const v = poptune.ed[k]; return v instanceof Set ? [...v] : typeof v === "function" ? v() : v; }, k);
const id = (s) => p.locator(`[data-id="${s}"]`);
const item = async (menu, it) => { await id(menu).locator(".pop").click(); await p.locator(`[data-item="${it}"]`).click(); };
const tag = () => p.evaluate(() => document.querySelector(".tag")?.innerText ?? "");
const near = (a, b, e, m = "") => assert.ok(Math.abs(a - b) <= e, `${m} ${a} is not ${b} +-${e}`);
/** every test starts from the analysis, nothing selected, the same view */
async function fresh() {
  await idle();
  await p.evaluate(async () => {
    const e = poptune.ed;
    while (e.depth.undo) { e.undo(); await e.idle(); }
    e.set({ tool: "pointer", cmdTool: "pointer", reduced: false, flex: true, midiOut: false, waveZoom: 1, zooms: [], playhead: 0, menu: null, toolMenu: null });
    e.select([]);
    e.spp = 200; e.t0 = 0; e.top = 72; e.laneH = 24;
    e.emit();
  });
  await idle();
}
/** page position of a part of note i: "body", "left", "right", a hotspot, or [x, y] offsets */
async function place(i, part = "body") {
  const box = await p.locator("canvas").boundingBox();
  const [x, y] = await p.evaluate(([i, part]) => {
    const e = poptune.ed, n = e.notes()[i];
    const c = n.pitch + n.fine + n.semi;
    const [x0, x1] = [e.x(n.start), e.x(n.start + n.len)];
    const [y0, y1] = [e.y(c) - e.laneH / 2, e.y(c) + e.laneH / 2];
    const m = (x0 + x1) / 2;
    return { body: [m + 11, e.y(c)], left: [x0 + 2, e.y(c)], right: [x1 - 2, e.y(c)],
      driftIn: [x0 + 5, y0 - 9], fine: [m, y0 - 9], driftOut: [x1 - 5, y0 - 9],
      gain: [x0 + 5, y1 + 9], vibrato: [m, y1 + 9], formant: [x1 - 5, y1 + 9] }[part];
  }, [i, part]);
  return [box.x + x, box.y + y];
}
const at = async (t, m) => {
  const box = await p.locator("canvas").boundingBox();
  const [x, y] = await p.evaluate(([t, m]) => [poptune.ed.x(t * poptune.ed.rate), poptune.ed.y(m)], [t, m]);
  return [box.x + x, box.y + y];
};
/** press, move by steps, and return the help tag before the release */
async function drag([x, y], dx, dy, { keys = [], release = true } = {}) {
  await p.mouse.move(x, y);
  for (const k of keys) await p.keyboard.down(k);
  await p.mouse.down();
  for (let i = 1; i <= 5; i++) await p.mouse.move(x + (dx * i) / 5, y + (dy * i) / 5);
  await p.waitForFunction(() => !poptune.ed.g || !poptune.ed.g.run);
  await p.waitForTimeout(30);
  const t = await tag();
  if (release) await p.mouse.up();
  for (const k of keys) await p.keyboard.up(k);
  await idle();
  return t;
}
const click = async (i, part = "body", o = {}) => {
  const [x, y] = await place(i, part);
  for (const k of o.modifiers ?? []) await p.keyboard.down(k);
  await p.mouse.click(x, y, { button: o.button });
  for (const k of o.modifiers ?? []) await p.keyboard.up(k);
  await idle();
};
/** do it, check it, and one undo brings the project back */
async function step(act, check) {
  const p0 = await project();
  const r = await act();
  const p1 = await project();
  await check(p1.notes, p0.notes, r, p1);
  assert.notDeepEqual(p1, p0, "nothing changed");
  await p.keyboard.press("Control+z");
  assert.deepEqual(await project(), p0, "one undo");
  await p.keyboard.press("Control+Shift+z");
  assert.deepEqual(await project(), p1, "redo");
  await p.keyboard.press("Control+z");
  await idle();
}
const others = (a, b, i) => assert.deepEqual(a.filter((_, k) => k !== i), b.filter((_, k) => k !== i), "the others stay");
const T = (name, f) => test(name, async () => { await fresh(); await f(); assert.deepEqual(errors.splice(0), []); });
const centre = (n) => n.pitch + n.fine + n.semi;

T("detection of the test tune", async () => {
  const n = await notes();
  assert.equal(n.length, 5);
  SONG.forEach(([s, l, m], i) => { near(n[i].start / R, s, 0.03); near(n[i].len / R, l, 0.06); near(n[i].pitch, m, 0.03); });
});
T("C-01 Edit menu", async () => {
  await click(0);
  await step(() => p.keyboard.press("Alt+ArrowUp"), (a, b) => assert.equal(a[0].semi, b[0].semi + 1));
  await p.keyboard.press("Alt+ArrowUp");
  await idle();
  await item("C-01", "undo");
  assert.equal((await notes())[0].semi, 0);
  await item("C-01", "redo");
  assert.equal((await notes())[0].semi, 1);
  await item("C-01", "all");
  assert.equal((await get("sel")).length, 5);
});
T("C-02 Functions menu", async () => {
  await step(() => item("C-02", "allPerfect"), (a) => a.forEach((n) => near(centre(n), Math.round(centre(n)), 1e-6)));
  await item("C-02", "allPerfect");
  await item("C-02", "allOriginal");
  (await notes()).forEach((n) => assert.equal(n.fine + n.semi, 0));
});
T("C-03 View menu, C-93 language", async () => {
  await item("C-03", "reduced");
  assert.equal(await get("reduced"), true);
  await item("C-03", "reduced");
  await item("C-03", "waves");
  assert.equal(await get("waves"), false);
  await item("C-03", "waves");
  await item("C-03", "fit");
  near(await p.evaluate(() => poptune.ed.span()), 5.5 * R, 0.3 * R);
  await item("C-03", "en");
  assert.equal(await id("C-02").locator(".pop").innerText(), "Functions");
  assert.equal(await p.locator("html").getAttribute("lang"), "en");
  await item("C-03", "fr");
  assert.equal(await id("C-02").locator(".pop").innerText(), "Fonctions");
});
T("C-04 show or hide the notes", async () => {
  await id("C-04").click();
  assert.equal(await get("flex"), false);
  await click(0);
  assert.deepEqual(await get("sel"), []);
  await p.keyboard.press("Control+f");
  assert.equal(await get("flex"), true);
});
T("C-05 mode", async () => assert.equal(await id("C-05").locator("option").count(), 1));
T("C-06 reference tone", async () => {
  await p.evaluate(() => { window.tones = []; poptune.ed.player.tone = (h) => tones.push(h); });
  await id("C-06").click();
  await drag(await place(0), 0, -24);
  const t = await p.evaluate(() => tones);
  near(t[0], 440 * 2 ** (-9 / 12), 0.01);
  assert.ok(t.some((h) => Math.abs(h - 440 * 2 ** (-8 / 12)) < 0.01));
  assert.equal(t.at(-1), 0);
});
T("C-07 follow the playhead", async () => {
  for (const on of [true, false]) {
    await p.evaluate((on) => { const e = poptune.ed; e.spp = 40; e.t0 = 0; e.set({ follow: on }); e.locate(0.9 * e.rate); }, on);
    await p.keyboard.press("Space");
    await p.waitForTimeout(700);
    await p.keyboard.press("Space");
    assert.equal((await get("t0")) > 0, on);
  }
  await id("C-07").click();
  assert.equal(await get("follow"), true);
});
T("C-08 and C-09 tool menus", async () => {
  await item("C-08", "vibrato");
  assert.equal(await get("tool"), "vibrato");
  await item("C-08", "pointer");
  await item("C-09", "scissors");
  const [x, y] = await place(0);
  await p.keyboard.down("Control");
  await p.mouse.click(x, y);
  await p.keyboard.up("Control");
  assert.equal((await notes()).length, 6);
});
T("C-10 snap", async () => {
  await id("C-10").selectOption("beat");
  await drag(await place(3), 40, 0);
  let n = (await notes())[3];
  near(n.start / R, 3.0, 1e-4); // 120 bpm: a beat every 0.5 s
  await p.keyboard.press("Control+z");
  const s = (await notes())[3].start;
  await drag(await place(3), 40, 0, { keys: ["Control", "Shift"] });
  n = (await notes())[3];
  near(n.start - s, 40 * 200, 1);
});
T("C-11 waveform height", async () => {
  const q = await id("C-11").boundingBox();
  const before = await project();
  await drag([q.x + 5, q.y + 5], 0, -50);
  near(await get("waveZoom"), 2, 0.1);
  assert.deepEqual(await project(), before);
});
T("C-12 and C-13 zoom", async () => {
  await id("C-12").fill("0.8");
  assert.ok((await get("spp")) < 60);
  await id("C-13").fill("33");
  near(await get("laneH"), 33, 0.01);
  const [s, h] = [await get("spp"), await get("laneH")];
  await p.locator("canvas").focus();
  await p.keyboard.press("Control+ArrowLeft");
  assert.ok((await get("spp")) > s);
  await p.keyboard.press("Control+ArrowDown");
  assert.ok((await get("laneH")) < h);
});
T("C-14 ruler", async () => {
  const box = await p.locator("canvas").boundingBox();
  const [x] = await at(2, 60);
  await p.mouse.click(x, box.y + 12);
  near((await get("playhead")) / R, 2, 0.01);
  assert.equal(await p.evaluate(() => poptune.ed.position(2.5 * 44100 + 1)), "2.2.1.1");
  assert.equal(await p.evaluate(() => poptune.ed.position(2 * 44100, true)), "2");
});
T("C-20 header", async () => {
  const text = () => id("C-20").innerText();
  assert.match(await text(), /Aucune note/);
  await click(0);
  assert.match(await text(), /Une note[^]*chant é/);
  await click(1, "body", { modifiers: ["Shift"] });
  assert.match(await text(), /2 notes/);
  await p.keyboard.press("Control+a");
  assert.match(await text(), /Toutes les notes sélectionnées \(5\)/);
});
T("C-21, C-22 and C-23 time quantize", async () => {
  await click(3);
  await step(() => id("C-21").selectOption("1/4"), (a, b) => { near(a[3].start, 3 * R, 1); assert.equal(a[3].len, b[3].len); others(a, b, 3); });
  await id("C-21").selectOption("1/4");
  const p1 = await notes();
  await id("C-23").fill("50");
  await id("C-23").blur();
  near((await notes())[3].start, (3 * R + p1[3].srcStart) / 2, 1);
  await click(4);
  await id("C-22").click();
  near((await notes())[4].start, (4 * R + (await notes())[4].srcStart) / 2, 1);
});
T("C-24, C-25 and C-26 scale quantize", async () => {
  await click(2); // 63.8 = E, not in C minor
  await id("C-24").selectOption("0");
  await id("C-25").selectOption("minor");
  await step(() => id("C-26").click(), (a, b) => { assert.equal(Math.round(centre(a[2])), 63); near(a[2].fine, b[2].fine, 1e-9); others(a, b, 2); });
  assert.equal(await id("C-25").locator("option").count(), 13);
});
T("C-27 pitch correction", async () => {
  await click(0);
  await step(async () => { await id("C-27").fill("50"); await id("C-27").blur(); }, (a, b) => { near(centre(a[0]), (b[0].pitch + 60) / 2, 0.001); others(a, b, 0); });
  await id("C-27").fill("100");
  await id("C-27").blur();
  near(centre((await notes())[0]), 60, 1e-6);
  await click(1, "body", { modifiers: ["Shift"] });
  assert.equal(await id("C-27").inputValue(), "50"); // mean of 100 and 0
});
T("C-28 gain", async () => {
  await click(0);
  await step(async () => { await id("C-28").fill("-7"); await id("C-28").blur(); }, (a, b) => { assert.equal(a[0].gain, -7); others(a, b, 0); });
  await p.evaluate(() => poptune.ed.select([]));
  await id("C-28").fill("3");
  await id("C-28").blur();
  assert.ok((await notes()).every((n) => n.gain === 3));
});
T("C-29 keyboard", async () => {
  await p.evaluate(() => { window.tones = []; poptune.ed.player.tone = (h) => tones.push(h); });
  const [, y] = await at(0, 69);
  const box = await p.locator("canvas").boundingBox();
  await p.mouse.click(box.x + 20, y);
  assert.deepEqual(await p.evaluate(() => tones), [440, 0]);
});
T("C-31, C-32 and C-33 formants of the track", async () => {
  await p.locator("summary").click();
  await step(async () => { await id("C-31").fill("0.5"); await id("C-31").blur(); }, (a, b, _, q) => assert.equal(q.track.formantTrack, 0.5));
  await step(async () => { await id("C-32").fill("-30"); await id("C-32").blur(); }, (a, b, _, q) => assert.equal(q.track.formantShift, -30));
  await step(() => id("C-33").selectOption("always"), (a, b, _, q) => assert.equal(q.track.formants, "always"));
});
T("C-36 the engine of the correction", async () => {
  await step(() => id("C-36").selectOption("world"), (a, b, _, q) => assert.equal(q.track.engine, "world"));
});
T("C-34 tempo, meter, first bar", async () => {
  await step(async () => { await id("C-34").fill("90,5"); await id("C-34").press("Enter"); }, (a, b, _, q) => assert.equal(q.track.bpm, 90.5));
  await step(() => id("C-34-meter").selectOption("6/8"), (a, b, _, q) => assert.deepEqual(q.track.meter, [6, 8]));
  await p.evaluate(() => poptune.ed.locate(22050));
  await step(() => id("C-34-first").click(), (a, b, _, q) => assert.equal(q.track.firstBeat, 22050));
});
T("C-40 selection", async () => {
  await click(0);
  assert.deepEqual(await get("sel"), [(await notes())[0].id]);
  await click(2, "body", { modifiers: ["Shift"] });
  assert.equal((await get("sel")).length, 2);
  await click(2, "body", { modifiers: ["Shift"] });
  assert.equal((await get("sel")).length, 1);
  const [x, y] = await at(1.2, 67);
  const [x1, y1] = await at(2.5, 60);
  await drag([x, y], x1 - x, y1 - y);
  assert.deepEqual(await get("sel"), (await notes()).slice(1, 3).map((n) => n.id));
  await p.mouse.click(...(await at(3.9, 70)));
  assert.deepEqual(await get("sel"), []);
  await p.keyboard.press("Control+a");
  assert.equal((await get("sel")).length, 5);
});
T("C-41 drag up and down", async () => {
  await step(async () => drag(await place(0), 0, -48), (a, b, t) => {
    near(centre(a[0]), 62, 1e-6); // two lanes up, on the lane
    assert.match(t, /Position 1\.2[^]*Hauteur D3/);
    others(a, b, 0);
  });
  await step(async () => drag(await place(0), 0, 24, { keys: ["Alt"] }), (a, b) => near(centre(a[0]), centre(b[0]) - 1, 1e-6));
  await click(0);
  await click(1, "body", { modifiers: ["Shift"] });
  await step(async () => drag(await place(1), 0, 24), (a) => { near(centre(a[0]), 59, 1e-6); near(centre(a[1]), 61, 1e-6); });
  await step(() => p.keyboard.press("Alt+ArrowDown"), (a) => near(centre(a[0]), 59, 1e-6));
});
T("C-42 drag left and right", async () => {
  await id("C-10").selectOption("off");
  await idle();
  await step(async () => drag(await place(3), -40, 0), (a, b) => { assert.equal(a[3].start, b[3].start - 8000); assert.equal(a[3].len, b[3].len); others(a, b, 3); });
  // the touching neighbour gives way
  await step(async () => drag(await place(2), 20, 0), (a, b) => { assert.equal(a[1].len, b[1].len + 4000); assert.equal(a[2].start, b[2].start + 4000); });
  await click(3);
  await step(() => p.keyboard.press("Alt+ArrowRight"), (a, b) => assert.equal(a[3].start, b[3].start + 441));
  // further than half of the touching note: the hole before it gives the rest, nothing is crossed
  await step(async () => drag(await place(2), -90, 0), (a, b, t) => {
    assert.equal(a[2].start, b[2].start - 18000);
    assert.equal(a[2].len, b[2].len);
    assert.equal(a[1].len, Math.floor(b[1].len / 2));
    assert.ok(a[1].start < b[1].start);
    assert.deepEqual(a[0], b[0]);
    assert.match(t, /Décalage\s*-0\.408 s/);
    assert.match(t, /Note d'avant\s*50 %/);
  });
});
T("C-56 back to the original time", async () => {
  await id("C-10").selectOption("off");
  await idle();
  assert.equal(await id("C-56").count(), 0);
  const was = await notes();
  await drag(await place(2), -90, 0);
  await drag(await place(4), 40, 0);
  await p.evaluate(() => poptune.ed.select([]));
  assert.match(await id("C-56").innerText(), /étirées : 3[^]*À écouter : 1/);
  await click(2, "body", { button: "right" });
  await step(() => p.locator('.float [data-item="time"]').click(), (a) => {
    assert.deepEqual(a.slice(0, 4), was.slice(0, 4));
    assert.equal(a[4].start, was[4].start + 8000);
  });
  await p.evaluate(() => { poptune.ed.set({ menu: null }); poptune.ed.select([]); });
  await step(() => id("C-56").locator("button").click(), (a) => assert.deepEqual(a, was));
});
T("C-43 and C-44 drag the edges", async () => {
  await id("C-10").selectOption("off");
  await idle();
  await step(async () => drag(await place(3, "left"), 20, 0), (a, b, t) => {
    assert.equal(a[3].start, b[3].start + 4000);
    assert.equal(a[3].start + a[3].len, b[3].start + b[3].len);
    assert.match(t, /Position[^]*Durée/);
    others(a, b, 3);
  });
  await step(async () => drag(await place(3, "right"), 30, 0), (a, b) => { assert.equal(a[3].start, b[3].start); assert.equal(a[3].len, b[3].len + 6000); });
  await step(async () => drag(await place(1, "right"), -10, 0), (a, b) => { assert.equal(a[1].len, b[1].len - 2000); assert.equal(a[2].start, b[2].start - 2000); });
});
for (const [c, spot, name, dy, want] of [
  ["C-45", "driftIn", "Dérive de hauteur", -30, 30],
  ["C-47", "driftOut", "Dérive de hauteur", 45, -45],
  ["C-48", "gain", "Gain", -20, 5],
  ["C-49", "vibrato", "Vibrato", 60, 40],
  ["C-50", "formant", "Décalage des formants", -30, 30],
])
  T(`${c} hotspot ${spot}`, async () => {
    await click(0);
    await step(async () => drag(await place(0, spot), 0, dy), (a, b, t) => {
      assert.equal(a[0][spot], want);
      assert.equal(t.trim(), `${name} ${want}`);
      assert.deepEqual({ ...a[0], [spot]: 0 }, { ...b[0], [spot]: 0 }, "nothing else");
      others(a, b, 0);
    });
    if (spot !== "gain") {
      await step(async () => drag(await place(0, spot), 0, 4 * dy, { keys: ["Shift"] }), (a) => near(a[0][spot], want, 1));
    }
  });
T("C-46 hotspot fine pitch", async () => {
  await click(0);
  await step(async () => drag(await place(0, "fine"), 0, 25), (a, b, t) => { near(centre(a[0]), 60.05, 0.02); assert.match(t, /^Hauteur fine 5$/); others(a, b, 0); });
  await step(async () => drag(await place(0, "fine"), 0, -90), (a) => near(centre(a[0]), 60.5, 0.001)); // stops at 50
});
T("C-51 double-click", async () => {
  await drag(await place(0), 0, -48);
  await step(async () => p.mouse.dblclick(...(await place(0))), (a) => assert.equal(centre(a[0]), a[0].pitch));
});
T("C-52 note menu", async () => {
  await click(0);
  await drag(await place(0, "vibrato"), 0, 40);
  await drag(await place(0, "gain"), 0, 40);
  const open = async (it) => { await click(0, "body", { button: "right" }); await p.locator(`.float [data-item="${it}"]`).click(); };
  await step(() => open("curve"), (a) => { assert.equal(a[0].vibrato, 100); assert.equal(a[0].gain, -10); });
  await step(() => open("perfect"), (a, b) => { near(centre(a[0]), 60, 1e-6); others(a, b, 0); });
  await open("perfect");
  await step(() => open("original"), (a) => assert.equal(a[0].fine, 0));
});
T("C-53 background menu", async () => {
  const open = async (it) => { await p.mouse.click(...(await at(3.95, 70)), { button: "right" }); await p.locator(`.float [data-item="${it}"]`).click(); };
  await step(() => open("allPerfect"), (a) => a.forEach((n) => near(centre(n), Math.round(centre(n)), 1e-6)));
  await drag(await place(3), 40, 0);
  await open("allOriginal");
  assert.ok((await notes())[3].start !== (await notes())[3].srcStart);
  await step(() => open("resetAll"), (a) => assert.ok(a.every((n) => n.start === n.srcStart && n.fine === 0)));
});
T("C-54 a hotspot on several notes", async () => {
  await click(0);
  await drag(await place(0, "gain"), 0, -16);
  await click(1, "body", { modifiers: ["Shift"] });
  await step(async () => drag(await place(1, "gain"), 0, -8), (a) => assert.deepEqual(a.slice(0, 3).map((n) => n.gain ?? 0), [6, 2, 0]));
});
T("C-55 Delete, C-67 pencil", async () => {
  await click(3);
  await step(() => p.keyboard.press("Delete"), (a, b) => assert.deepEqual(a, b.filter((_, i) => i !== 3)));
  await click(3);
  await step(() => item("C-01", "delete"), (a, b) => assert.equal(a.length, b.length - 1));
  const old = (await notes())[3];
  const [x, y] = await place(3);
  await click(3);
  await p.keyboard.press("Delete");
  await idle();
  await p.keyboard.press("t");
  await p.keyboard.press("p");
  assert.equal(await get("tool"), "pencil");
  // the height of the click does not matter
  await step(() => p.mouse.click(x, y - 60), (a) => {
    assert.equal(a.length, 5);
    near(a[3].pitch, old.pitch, 0.05);
    near(a[3].start, old.start, 1500);
    near(a[3].len, old.len, 3000);
  });
  await step(async () => {
    await p.mouse.move(x - 40, y);
    await p.mouse.down();
    await p.mouse.move(x + 40, y, { steps: 4 });
    await p.mouse.up();
  }, (a) => near(a[3].len, 80 * 200, 900));
  const n = (await notes()).length;
  const [x0] = await place(3);
  await p.mouse.click(x0 - 130, y);
  await idle();
  assert.equal((await notes()).length, n, "no note where nothing is sung");
  assert.match(await p.locator(".note").innerText(), /Aucune hauteur/);
});
T("a note held is heard, shift-double-click takes all", async () => {
  await p.evaluate(() => { window.loops = []; const f = poptune.ed.player.loop; poptune.ed.player.loop = (y) => { loops.push(y?.length ?? 0); f(y); }; });
  const [x, y] = await place(3);
  await p.mouse.move(x, y);
  await p.mouse.down();
  await p.waitForFunction(() => window.loops?.at(-1) > 0, null, { timeout: 4000 });
  const before = await p.evaluate(() => poptune.ed.depth.undo);
  await p.mouse.up();
  await idle();
  assert.equal(await p.evaluate(() => poptune.ed.depth.undo), before);
  await p.keyboard.down("Shift");
  await p.mouse.dblclick(x, y);
  await p.keyboard.up("Shift");
  assert.equal((await get("sel")).length, 5);
});
T("Escape cancels a gesture", async () => {
  const b = await project();
  const [x, y] = await place(0);
  await drag([x, y], 0, -48, { release: false });
  assert.notDeepEqual(await p.evaluate(() => poptune.ed.project), b);
  await p.keyboard.press("Escape");
  assert.deepEqual(await project(), b);
  await p.mouse.up();
  assert.equal((await get("depth")).undo, 0);
});
T("C-61 scissors", async () => {
  await item("C-08", "scissors");
  await id("C-10").selectOption("off");
  const [x, y] = await place(0);
  await p.mouse.move(x, y);
  assert.ok((await get("cut")) > 0, "the dotted line");
  await step(() => p.mouse.click(x, y), (a, b) => { assert.equal(a.length, 6); assert.equal(a[0].len + a[1].len, b[0].len); assert.equal(a[1].start, a[0].start + a[0].len); });
  // too short a half is refused, and said
  await click(0, "left");
  assert.equal((await notes()).length, 5);
  assert.match(await p.locator(".note").innerText(), /bord/);
});
T("C-62 join", async () => {
  await click(1);
  await click(2, "body", { modifiers: ["Shift"] });
  const joined = (a, b) => { assert.equal(a.length, 4); assert.equal(a[1].start, b[1].start); assert.equal(a[1].start + a[1].len, b[2].start + b[2].len); };
  await step(() => p.keyboard.press("Control+j"), joined);
  await click(1);
  await click(2, "body", { modifiers: ["Shift"] });
  await item("C-08", "join");
  await step(() => click(1), joined);
});
T("C-63 vibrato tool, C-64 volume tool", async () => {
  await item("C-08", "vibrato");
  await step(async () => drag(await place(0), 0, -50), (a, b, t) => { assert.equal(a[0].vibrato, 150); assert.equal(t.trim(), "Vibrato 150"); others(a, b, 0); });
  await item("C-08", "volume");
  await step(async () => drag(await place(0), 0, 40), (a, b, t) => { assert.equal(a[0].gain, -10); assert.equal(t.trim(), "Gain -10"); });
});
T("C-65 zoom tool", async () => {
  await item("C-08", "zoom");
  const [x, y] = await at(1.2, 67);
  await drag([x, y], 200, 150);
  near((await get("t0")) / R, 1.2, 0.02);
  assert.ok((await get("spp")) < 60);
  await p.mouse.click(x + 100, y + 60);
  assert.equal(await get("spp"), 200);
});
T("C-66 tool menu at the pointer", async () => {
  await p.mouse.move(...(await at(1, 62)));
  await p.keyboard.press("t");
  assert.ok(await id("C-66").isVisible());
  await p.keyboard.press("i");
  assert.equal(await get("tool"), "scissors");
  await p.keyboard.press("t");
  await p.keyboard.press("t");
  assert.equal(await get("tool"), "pointer");
  await p.keyboard.press("t");
  await p.keyboard.press("Escape");
  assert.equal(await id("C-66").count(), 0);
});
T("C-70 play, C-71 start, C-73 original", async () => {
  await p.locator("canvas").focus();
  await p.keyboard.press("Space");
  await p.waitForTimeout(500);
  await p.keyboard.press("Space");
  near((await get("playhead")) / R, 0.5, 0.35);
  await click(3);
  await p.keyboard.press("Enter");
  assert.equal(await get("playhead"), (await notes())[3].start);
  await p.keyboard.down("o");
  assert.equal(await get("comparing"), true);
  await p.keyboard.up("o");
  assert.equal(await get("comparing"), false);
});
T("C-72 the note is heard while it is dragged", async () => {
  await p.evaluate(() => { window.loops = []; const f = poptune.ed.player.loop; poptune.ed.player.loop = (y) => { loops.push(y?.length ?? 0); f(y); }; });
  await drag(await place(0), 0, -24);
  const l = await p.evaluate(() => loops);
  const n = (await notes())[0];
  near(l[0], n.len - 0.03 * R, 0.018 * R);
  assert.equal(l.at(-1), 0);
  // not when it moves in time
  await p.evaluate(() => void (loops.length = 0));
  await drag(await place(3), 40, 0);
  await drag(await place(3, "right"), 20, 0);
  assert.ok((await p.evaluate(() => loops)).every((n) => n === 0));
});
T("C-74 peaks, and the sound follows every edit", async () => {
  await p.keyboard.press("Control+a");
  await drag(await place(0, "gain"), 0, -100);
  await drag(await place(3), 0, -48);
  await p.waitForFunction(() => poptune.ed.left === 0);
  const [same, peak] = await p.evaluate(async () => {
    const e = poptune.ed, y = await e.engine.render(0, e.frames);
    return [y.every((v, i) => v === e.out[i]), e.extent(0, e.frames)[1]];
  });
  assert.ok(same, "the sound played is the sound of the notes");
  assert.ok(peak > 1);
  await fresh();
  await p.waitForFunction(() => poptune.ed.left === 0);
  assert.ok(await p.evaluate(async () => { const e = poptune.ed, y = await e.engine.render(0, e.frames, true); return y.every((v, i) => v === e.out[i]); }));
});
T("C-80 to C-84 reduced view", async () => {
  await item("C-03", "reduced");
  const box = await p.locator("canvas").boundingBox();
  const mid = box.y + 44 + 90;
  const [x] = await at(0.8, 60);
  await step(() => drag([x, mid - 30], 0, 24), (a, b, t) => { near(centre(a[0]), centre(b[0]) - 0.2, 0.001); assert.match(t, /Hauteur fine 10/); });
  await step(() => drag([x, mid], 0, -24), (a, b, t) => { near(centre(a[0]), centre(b[0]) + 2, 1e-6); assert.match(t, /D3/); });
  await drag([x, mid], 0, -24);
  await step(() => p.mouse.dblclick(x, mid - 10), (a) => assert.equal(a[0].semi, 0));
  await step(async () => { await p.mouse.click(x, mid - 10, { button: "right" }); await p.locator('.float [data-item="perfect"]').click(); }, (a) => near(centre(a[0]), 62, 1e-6));
});
T("C-90 MIDI, C-91 sound", async () => {
  let d = p.waitForEvent("download");
  await item("C-01", "midi");
  let f = await d;
  assert.equal(f.suggestedFilename(), "chant é.mid");
  assert.equal(readFileSync(await f.path()).subarray(0, 4).toString(), "MThd");
  for (const i of [1, 2]) {
    d = p.waitForEvent("download");
    await item("C-01", "render");
    f = await d;
    assert.equal(f.suggestedFilename(), `chant é-${i}.wav`);
    const w = readFileSync(join(dir, "projects/chant é.poptune/renders", `chant é-${i}.wav`));
    assert.equal(w.length, 44 + 3 * Math.round(5.5 * R));
  }
});
T("C-92 close and open again", async () => {
  await click(0);
  await drag(await place(0), 0, -48);
  await drag(await place(3), 40, 0);
  const a = await project();
  await item("C-01", "close");
  await p.locator(".projects button").first().click();
  await ready();
  assert.deepEqual((await project()).notes, a.notes);
  await p.waitForFunction(() => poptune.ed.left === 0);
  assert.ok(await p.evaluate(async () => { const e = poptune.ed, y = await e.engine.render(0, e.frames); return y.every((v, i) => v === e.out[i]); }));
  assert.equal((await get("depth")).undo, 2);
  await p.keyboard.press("Control+z");
  assert.equal((await notes())[3].start, a.notes[3].srcStart);
});
T("C-35 voice range: a new analysis", async () => {
  if (!(await id("C-35-low").isVisible())) await p.locator("summary").click();
  await id("C-35-low").fill("100");
  await id("C-35-low").press("Enter");
  await p.waitForFunction(() => !poptune.ed.busy);
  assert.deepEqual(await get("range"), [100, 1100]);
  assert.equal((await notes()).length, 5);
});
T("the texts are all translated", async () => {
  const { missing, unused } = await import("../scripts/i18n.mjs");
  assert.deepEqual([missing, unused], [[], []]);
});

test("the part of a note outside its lane is hollow: above when sharp, below when flat", async () => {
  await fresh();
  const look = () => p.evaluate(() => {
    const e = poptune.ed, c = document.querySelector("canvas"), k = c.width / c.getBoundingClientRect().width;
    const at = (x, y) => { const d = c.getContext("2d").getImageData(Math.round(x * k), Math.round(y * k), 1, 1).data; return d[0] + d[1] + d[2]; };
    return [0, 2].map((i) => {
      const n = e.notes()[i], y = e.y(n.pitch + n.fine + n.semi), x = e.x(n.start) + 3;
      return [y - e.laneH / 2 + 3, y + e.laneH / 2 - 3].map((v) => at(x, v) > 120);
    });
  });
  for (const chosen of [false, true]) {
    await p.evaluate((c) => { poptune.ed.select(c ? poptune.ed.notes().map((n) => n.id) : []); }, chosen);
    await idle();
    assert.deepEqual(await look(), [[false, true], [true, false]], `selected: ${chosen}`);
  }
});
