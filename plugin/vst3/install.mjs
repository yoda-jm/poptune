// Builds the VST3 plugin and puts it where hosts look for it: node plugin/vst3/install.mjs [--dir folder]
import { execFileSync } from "node:child_process";
import { cpSync, mkdirSync, rmSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
if (process.platform !== "linux") throw new Error("this script only knows Linux; see plugin/README.md");
const at = process.argv.indexOf("--dir");
const dir = at > 0 ? process.argv[at + 1] : join(homedir(), ".vst3");
execFileSync("cargo", ["build", "--release", "--locked"], { cwd: here, stdio: "inherit" });
const out = join(dir, "PopTune.vst3", "Contents", `${process.arch === "arm64" ? "aarch64" : "x86_64"}-linux`);
mkdirSync(out, { recursive: true });
// a host that has the old file open keeps it
rmSync(join(out, "PopTune.so"), { force: true });
cpSync(join(here, "target/release/libpoptune_plugin.so"), join(out, "PopTune.so"));
console.log(join(dir, "PopTune.vst3"));
