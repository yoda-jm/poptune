// Puts the two scripts where Ardour finds them: node plugin/ardour/install.mjs [--dir FOLDER]
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { parseArgs } from "node:util";

const { dir } = parseArgs({ options: { dir: { type: "string" } } }).values;
const here = import.meta.dirname;
const root = join(here, "../..");
for (const f of ["target/release/poptune", "web/editor/dist/index.html"])
  if (!existsSync(join(root, f))) throw new Error(`${f} is missing: run "npm run build" and "cargo build --release" first`);

const config = process.platform === "darwin" ? join(homedir(), "Library/Preferences") : (process.env.XDG_CONFIG_HOME ?? join(homedir(), ".config"));
const dirs = dir ? [dir] : existsSync(config) ? readdirSync(config).filter((d) => /^ardour\d+$/i.test(d)).map((d) => join(config, d, "scripts")) : [];
if (!dirs.length) throw new Error(`no Ardour settings in ${config}: start Ardour once, or give --dir`);
const lua = (s) => s.replace(/["\\]/g, "\\$&");
const common = readFileSync(join(here, "common.lua"), "utf8").replace("@ROOT@", () => lua(root));
for (const d of dirs) {
  mkdirSync(d, { recursive: true });
  for (const f of ["edit", "back"]) {
    const to = join(d, `poptune_${f}.lua`);
    writeFileSync(to, readFileSync(join(here, `${f}.lua`), "utf8").replace("@COMMON@\n", () => common).replace("@NODE@", () => lua(process.execPath)));
    console.log(to);
  }
}
