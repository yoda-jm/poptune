// The local server answers to its own names only, and on the network only when asked to, over HTTPS.
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { request } from "node:https";
import { tmpdir } from "node:os";
import { join } from "node:path";

const get = (url, headers = {}) =>
  new Promise((ok, no) => request(url, { rejectUnauthorized: false, headers }, (r) => (r.resume(), ok(r.statusCode))).on("error", no).end());

test("the network address: its own name only, no page from elsewhere", async () => {
  const dir = mkdtempSync(join(process.env.POPTUNE_TMP ?? tmpdir(), "poptune-lan-"));
  const [cert, key] = [join(dir, "c.pem"), join(dir, "k.pem")];
  execFileSync("openssl", ["req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes", "-days", "2", "-subj", "/CN=test", "-keyout", key, "-out", cert], { stdio: "ignore" });
  const args = ["--port", "0", "--dir", join(dir, "p"), "--lan", "127.0.0.1", "--lan-port", "0", "--cert", cert, "--key", key];
  const s = spawn(process.execPath, [new URL("../web/server/server.mjs", import.meta.url).pathname, ...args]);
  try {
    let out = "";
    const url = await new Promise((ok) => s.stdout.on("data", (d) => { out += d; const m = /https:\S+/.exec(out); if (m) ok(m[0]); }));
    const api = `${url}/api/projects`;
    assert.equal(await get(api), 200);
    assert.equal(await get(api, { origin: url }), 200);
    assert.equal(await get(api, { host: "elsewhere.example" }), 403);
    assert.equal(await get(api, { origin: "https://elsewhere.example" }), 403);
  } finally {
    s.kill();
    rmSync(dir, { recursive: true, force: true });
  }
});
