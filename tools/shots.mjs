// The pictures of site/ and README.md, made with the real editor on a synthetic voice (no recording).
//   CHROME=/path/to/chrome node tools/shots.mjs        after `npm run build`
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "playwright-core";
import { browser, wav } from "../tests/core.mjs";

const root = join(import.meta.dirname, "..");
const R = 44100;
// start, length, pitch, vibrato depth: a voice that scoops, drifts and wavers
const TUNE = [[0.3, 0.42, 57.25, 0], [0.72, 0.4, 59.1, 0], [1.12, 0.75, 60.82, 0.3], [2.05, 0.36, 60.2, 0], [2.41, 0.38, 62.3, 0], [2.79, 0.95, 63.75, 0.35], [3.95, 0.4, 62.15, 0], [4.35, 0.42, 59.78, 0], [4.77, 1.1, 57.2, 0.3]];
const pitch = (t) => {
  const i = Math.max(0, TUNE.findLastIndex((n) => t >= n[0]));
  const [a, len, m, vib] = TUNE[i];
  const u = Math.max(0, t - a);
  const from = i && TUNE[i - 1][0] + TUNE[i - 1][1] > a - 0.02 ? TUNE[i - 1][2] : m - 0.9;
  return m + (from - m) * Math.exp(-u / 0.028) - 0.12 * (u / len) + vib * Math.min(1, Math.max(0, u - 0.25) / 0.3) * Math.sin(2 * Math.PI * 5.6 * u);
};
const loud = (t) => {
  const n = TUNE.find(([a, l]) => t >= a && t < a + l);
  if (!n) return 0;
  const u = t - n[0];
  return Math.min(1, u / 0.03, (n[1] - u) / 0.05) * (0.55 + 0.45 * Math.sin((Math.PI * u) / n[1]));
};
const x = new Float32Array(6.3 * R);
let ph = 0;
for (let i = 0; i < x.length; i++) {
  const t = i / R, f = 440 * 2 ** ((pitch(t) - 69) / 12);
  ph += (2 * Math.PI * f) / R;
  let s = 0;
  for (let h = 1; h * f < 5000; h++) {
    const g = [[650, 90, 1], [1100, 110, 0.6], [2700, 170, 0.25]].reduce((a, [c, w, k]) => a + k / (1 + ((h * f - c) / w) ** 2), 0.03);
    s += (g / h ** 0.5) * Math.sin(h * ph);
  }
  x[i] = 0.22 * loud(t) * s;
}

const dir = mkdtempSync(join(process.env.POPTUNE_TMP ?? tmpdir(), "poptune-shots-"));
const server = spawn(process.execPath, [join(root, "web/server/server.mjs"), "--port", "0", "--dir", join(dir, "p")]);
const b = await chromium.launch({ executablePath: browser(), args: ["--no-sandbox"] });
try {
  const url = await new Promise((ok) => server.stdout.on("data", (d) => ok(/http:\S+/.exec(d)[0])));
  {
    const [locale, name] = ["en-GB", "Demo voice"];
    writeFileSync(join(dir, `${name}.wav`), wav(x));
    const p = await (await b.newContext({ locale, viewport: { width: 1280, height: 720 }, deviceScaleFactor: 2 })).newPage();
    await p.goto(url);
    await p.setInputFiles("input[type=file]", join(dir, `${name}.wav`));
    await p.waitForFunction(() => poptune.ed.project && !poptune.ed.busy);
    const [cx, cy] = await p.evaluate(async () => {
      const e = poptune.ed;
      e.edit({ op: "correct", ids: e.notes().slice(0, 4).map((n) => n.id), amount: 100 });
      await e.idle();
      e.t0 = 0;
      e.spp = (6.2 * e.rate) / (e.w - 46);
      e.laneH = 34;
      e.top = 67;
      const n = e.notes()[5];
      e.select([n.id]);
      return [e.x(n.start + n.len / 2), e.y(n.pitch + n.fine + n.semi)];
    });
    const box = await p.locator("canvas").boundingBox();
    await p.mouse.move(box.x + cx, box.y + cy);
    await p.waitForTimeout(600);
    await p.screenshot({ path: join(root, `site/images/editor.png`) });
  }
} finally {
  await b.close();
  server.kill();
  rmSync(dir, { recursive: true, force: true });
}
