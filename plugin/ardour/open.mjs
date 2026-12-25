// Shows a project of an Ardour session in the browser, after finding its notes if it is new: node open.mjs FOLDER PROJECT
// One editor server for each session; it ends with Ardour.
import { spawn, spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { readFile, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";

const [dir, project] = process.argv.slice(2);
const note = join(dir, "server.txt");
const browse = (what) =>
  spawn(process.env.POPTUNE_BROWSER ?? (process.platform === "darwin" ? "open" : "xdg-open"), [what], { stdio: "ignore", detached: true })
    .on("error", (e) => console.error(e.message))
    .unref();
const show = (url) => browse(`${url}/?project=${encodeURIComponent(project)}`);

const folder = join(dir, `${project}.poptune`);
const sound = join(folder, "source.wav");
if (!existsSync(join(folder, "project.json"))) {
  const r = spawnSync(join(import.meta.dirname, "../../target/release/poptune"), ["new", sound, "-o", folder], { encoding: "utf8" });
  if (r.status !== 0 && !existsSync(join(folder, "project.json"))) {
    const why = join(dir, "last-error.txt");
    await writeFile(why, `PopTune could not open "${project}".\n${r.stderr || r.error?.message}\n`);
    // the next try starts from the region again
    await rm(sound, { force: true });
    browse(why);
    process.exit(2);
  }
}

const url = await readFile(note, "utf8").catch(() => "");
// another program may have the port by now: it must know this project
const up = url && (await fetch(`${url}/api/projects`).then((r) => r.json(), () => [])).some?.((p) => p.name === project);
if (up) show(url);
else {
  const server = spawn(process.execPath, [join(import.meta.dirname, "../../web/server/server.mjs"), "--port", "0", "--dir", dir], { stdio: ["ignore", "pipe", "ignore"] });
  server.stdout.once("data", async (d) => {
    const at = /http:[^\s/]*\/\/[\d.:]+/.exec(d)[0];
    await writeFile(note, at);
    show(at);
  });
  const end = async () => {
    server.kill();
    await rm(note, { force: true });
    process.exit();
  };
  server.on("exit", end);
  for (const s of ["SIGTERM", "SIGINT", "SIGHUP"]) process.on(s, end);
  const ardour = process.ppid;
  setInterval(() => process.ppid !== ardour && end(), 2000);
}
