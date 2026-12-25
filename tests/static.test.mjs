// The editor as a static page under a path, without the local server: projects are kept in the browser.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
import { chromium } from "playwright-core";
import { browser, tune, wav } from "./core.mjs";

const DIST = join(import.meta.dirname, "../web/editor/dist");
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm" };
let dir, server, b, p, url;
const errors = [];
before(async () => {
  dir = mkdtempSync(join(process.env.POPTUNE_TMP ?? tmpdir(), "poptune-st-"));
  writeFileSync(join(dir, "essai.wav"), wav(tune([[0.5, 0.6, 60.3], [1.4, 0.5, 62.2]], 2.5)));
  server = createServer(async (q, r) => {
    const f = /^\/some\/path\/([\w./-]*)$/.exec(new URL(q.url, "http://x").pathname)?.[1];
    const body = f === undefined || f.includes("..") ? null : await readFile(join(DIST, f || "index.html")).catch(() => null);
    r.writeHead(body ? 200 : 404, { "content-type": TYPES[extname(f || ".html")] ?? "text/html" }).end(body ?? "none");
  });
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  url = `http://127.0.0.1:${server.address().port}/some/path/`;
  b = await chromium.launch({ executablePath: browser(), args: ["--no-sandbox"] });
  p = await (await b.newContext({ locale: "fr-FR", acceptDownloads: true })).newPage();
  p.on("pageerror", (e) => errors.push(e.message));
  await p.goto(url);
});
after(async () => {
  await b?.close();
  server?.close();
  if (dir) rmSync(dir, { recursive: true, force: true });
});
const ready = () => p.waitForFunction(() => poptune.ed.project && !poptune.ed.busy);
const listed = () => p.locator(".projects li").count();

test("open, correct, save, reopen, export and delete without a server", async () => {
  await p.setInputFiles("input[type=file]", join(dir, "essai.wav"));
  await ready();
  await p.evaluate(() => poptune.ed.select([poptune.ed.notes()[0].id]));
  await p.keyboard.press("Alt+ArrowUp");
  const moved = await p.evaluate(async () => {
    await poptune.ed.idle();
    const { id, semi } = poptune.ed.notes()[0];
    await poptune.ed.close();
    return { id, semi };
  });
  assert.equal(moved.semi, 1);
  await p.reload();
  await p.locator(".projects li button").first().click();
  await ready();
  assert.deepEqual(await p.evaluate(() => { const { id, semi } = poptune.ed.notes()[0]; return { id, semi }; }), moved);
  const [d] = await Promise.all([p.waitForEvent("download"), p.click('[data-id="C-91"]')]);
  assert.equal(d.suggestedFilename(), "essai-1.wav");
  // 24-bit mono, the length of the source
  assert.equal((await readFile(await d.path())).length, 44 + 3 * Math.round(2.5 * 44100));
  // the same file again is another project; the address opens one
  await p.evaluate(() => poptune.ed.close());
  await p.setInputFiles("input[type=file]", join(dir, "essai.wav"));
  await ready();
  await p.goto(`${url}?project=${encodeURIComponent("essai 2")}`);
  await ready();
  assert.equal(await p.evaluate(() => poptune.ed.name), "essai 2");
  await p.goto(url);
  await p.waitForSelector(".projects li");
  assert.equal(await listed(), 2);
  p.once("dialog", (x) => x.accept());
  await p.locator(".projects .remove").first().click();
  await p.waitForFunction(() => document.querySelectorAll(".projects li").length === 1);
  await p.reload();
  await p.waitForSelector(".projects li");
  assert.equal(await listed(), 1);
  assert.deepEqual(errors, []);
});
