// The local server: the built editor and the project folders. It listens on this machine only.
//   node web/server/server.mjs [--port 5190] [--dir projects]
// To open it from a phone or another computer of the same network, on demand:
//   ... --lan 192.168.1.20 --cert cert.pem --key key.pem [--lan-port 5191] [--lan-name my-machine.lan]
// Over HTTPS, because browsers only play the sound in a secure page. Anyone on that network can then open and
// change the projects; an address outside the private ranges is refused.
import { createServer } from "node:http";
import { createServer as createSecure } from "node:https";
import { BlockList } from "node:net";
import { createReadStream, createWriteStream, readFileSync } from "node:fs";
import { mkdir, readdir, rename, stat } from "node:fs/promises";
import { pipeline } from "node:stream/promises";
import { extname, join, resolve, sep } from "node:path";
import { parseArgs } from "node:util";

const ROOT = resolve(import.meta.dirname, "../..");
const { values: opt } = parseArgs({ options: { port: { type: "string", default: "5190" }, dir: { type: "string" }, lan: { type: "string" }, "lan-port": { type: "string", default: "5191" }, "lan-name": { type: "string" }, cert: { type: "string" }, key: { type: "string" } } });
const DIR = resolve(opt.dir ?? join(ROOT, "projects"));
const DIST = join(ROOT, "web/editor/dist");
const TYPES = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".svg": "image/svg+xml", ".json": "application/json" };
// letters, digits and plain punctuation; never a path
const NAME = /^[\p{L}\p{N}_()+#&,' -][\p{L}\p{N}\p{M}_()+#&,'. -]{0,120}$/u;
const PART = /^(project|analysis|history)\.json$|^source\.(wav|aif|aiff|aifc)$|^renders\/[\p{L}\p{N}\p{M}_()+#&,'. -]{1,140}\.(wav|mid)$/u;

const send = (res, code, body, type = "application/json") => {
  res.writeHead(code, { "content-type": type, "cache-control": "no-store" });
  res.end(typeof body === "string" ? body : JSON.stringify(body));
};
const file = async (res, path) => {
  const s = await stat(path).catch(() => null);
  if (!s?.isFile()) return send(res, 404, { error: "not found" });
  res.writeHead(200, { "content-type": TYPES[extname(path)] ?? "application/octet-stream", "content-length": s.size, "cache-control": "no-store" });
  await pipeline(createReadStream(path), res);
};

const home = new BlockList();
for (const [a, n] of [["10.0.0.0", 8], ["172.16.0.0", 12], ["192.168.0.0", 16], ["127.0.0.0", 8]]) home.addSubnet(a, n);

async function handle(req, res) {
  // a page from elsewhere cannot reach the folders, even through a name that points at this machine
  const lan = !!req.socket.encrypted;
  const own = (lan ? [opt.lan, opt["lan-name"]].filter(Boolean) : ["127.0.0.1", "localhost"]).map((h) => `${h}:${lan ? lanPort : port}`);
  if (lan && !home.check(req.socket.remoteAddress ?? "")) return send(res, 403, { error: "local network only" });
  if (!own.includes(req.headers.host)) return send(res, 403, { error: "local use only" });
  if (req.headers.origin && !own.some((h) => req.headers.origin === `http${lan ? "s" : ""}://${h}`)) return send(res, 403, { error: "local use only" });
  const path = decodeURIComponent(new URL(req.url, "http://x").pathname);
  if (path === "/api/projects") {
    const list = [];
    for (const d of await readdir(DIR, { withFileTypes: true })) {
      if (!d.isDirectory() || !d.name.endsWith(".poptune")) continue;
      const s = await stat(join(DIR, d.name, "project.json")).catch(() => null);
      if (s) list.push({ name: d.name.slice(0, -8), time: s.mtimeMs });
    }
    return send(res, 200, list.sort((a, b) => b.time - a.time));
  }
  const m = path.match(/^\/api\/projects\/([^/]+)\/(.+)$/);
  if (m) {
    if (!NAME.test(m[1]) || !PART.test(m[2])) return send(res, 400, { error: "bad name" });
    const folder = join(DIR, `${m[1]}.poptune`);
    const f = join(folder, m[2]);
    if (req.method === "GET") return file(res, f);
    if (req.method !== "PUT") return send(res, 405, { error: "GET or PUT" });
    // the source and past renders are never written over
    if (/^(source|renders)/.test(m[2]) && (await stat(f).catch(() => null))) return send(res, 409, { error: "exists" });
    await mkdir(resolve(f, ".."), { recursive: true });
    const part = `${f}.${process.pid}.${++count}.part`;
    await pipeline(req, createWriteStream(part));
    await rename(part, f);
    return send(res, 200, { ok: true });
  }
  if (path.startsWith("/api/")) return send(res, 404, { error: "not found" });
  const f = resolve(DIST, `.${path === "/" ? "/index.html" : path}`);
  if (!f.startsWith(DIST + sep)) return send(res, 404, "", "text/plain");
  if (!(await stat(join(DIST, "index.html")).catch(() => null))) return send(res, 500, "npm run build first", "text/plain");
  return file(res, f);
}

let count = 0;
let port = Number(opt.port);
await mkdir(DIR, { recursive: true });
const answer = (req, res) =>
  handle(req, res).catch((e) => {
    if (!res.headersSent) send(res, 500, { error: String(e.message ?? e) });
    else res.destroy();
  });
const server = createServer(answer);
server.listen(port, "127.0.0.1", () => {
  port = server.address().port;
  console.log(`PopTune: http://127.0.0.1:${port}  (projects: ${DIR})`);
});

let lanPort = Number(opt["lan-port"]);
if (opt.lan) {
  if (!opt.cert || !opt.key) throw new Error("--lan needs --cert and --key");
  const secure = createSecure({ cert: readFileSync(opt.cert), key: readFileSync(opt.key) }, answer);
  secure.listen(lanPort, opt.lan, () => {
    lanPort = secure.address().port;
    console.log(`PopTune on the network: https://${opt.lan}:${lanPort}`);
  });
}
