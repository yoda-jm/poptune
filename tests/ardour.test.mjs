// What the Ardour scripts rely on outside of Ardour: their installation, and the program that opens the editor.
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { tune, wav } from "./core.mjs";

const here = join(import.meta.dirname, "../plugin/ardour");
const until = async (f) => {
  for (let i = 0; i < 200; i++, await new Promise((r) => setTimeout(r, 100))) if (f()) return;
  assert.fail("nothing after 20 s");
};
test("the scripts are written whole, the editor opens on the region's project and ends with Ardour", { skip: process.platform === "win32" }, async () => {
  const dir = mkdtempSync(join(process.env.POPTUNE_TMP ?? tmpdir(), "poptune-ar-"));
  try {
    execFileSync(process.execPath, [join(here, "install.mjs"), "--dir", join(dir, "scripts")]);
    for (const f of ["edit", "back"]) {
      const s = readFileSync(join(dir, `scripts/poptune_${f}.lua`), "utf8");
      assert.doesNotMatch(s, /@[A-Z]+@/);
      assert.match(s, /^ardour \{/);
    }
    const p = join(dir, "voix d'essai.poptune");
    mkdirSync(p);
    writeFileSync(join(p, "source.wav"), wav(tune([[0.5, 0.6, 60.3]], 1.5)));
    const seen = join(dir, "seen");
    writeFileSync(join(dir, "browser"), `#!/bin/sh\necho "$1" >> "${seen}"\n`);
    chmodSync(join(dir, "browser"), 0o755);
    // a shell that stands for Ardour
    const ardour = spawn("sh", ["-c", '"$@" & sleep 100', "sh", process.execPath, join(here, "open.mjs"), dir, "voix d'essai"], { env: { ...process.env, POPTUNE_BROWSER: join(dir, "browser") }, stdio: "ignore", detached: true });
    await until(() => existsSync(seen) && readFileSync(seen, "utf8").endsWith("\n"));
    const url = new URL(readFileSync(seen, "utf8").trim());
    assert.equal(url.searchParams.get("project"), "voix d'essai");
    const api = `${url.origin}/api/projects`;
    assert.deepEqual((await (await fetch(api)).json()).map((x) => x.name), ["voix d'essai"]);
    // the sound is named from the project's folder, where the editor reads it
    const { audio } = JSON.parse(readFileSync(join(p, "project.json"), "utf8"));
    assert.equal(audio.path, "source.wav");
    ardour.kill();
    await until(() => !existsSync(join(dir, "server.txt")));
    await assert.rejects(fetch(api));
    try { process.kill(-ardour.pid); } catch { /* already gone */ }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
