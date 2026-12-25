// Every French text of the editor has its English. `node scripts/i18n.mjs` lists what is missing or unused.
import { readdirSync, readFileSync } from "node:fs";
const dir = new URL("../web/editor/src/", import.meta.url);
const used = new Set();
for (const f of readdirSync(dir).filter((f) => /\.tsx?$/.test(f)))
  for (const m of readFileSync(new URL(f, dir), "utf8").matchAll(/\btr\(\s*"((?:[^"\\]|\\.)*)"/g)) used.add(JSON.parse(`"${m[1]}"`));
const { en } = await import(new URL("i18n/en.ts", dir));
export const missing = [...used].filter((k) => !(k in en));
export const unused = Object.keys(en).filter((k) => !used.has(k));
if (process.argv[1] === import.meta.filename) {
  for (const k of missing) console.log("missing:", k);
  for (const k of unused) console.log("unused:", k);
  process.exit(missing.length || unused.length ? 1 : 0);
}
