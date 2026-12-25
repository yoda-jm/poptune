// T-R1: nothing recorded, nothing of Apple's and nothing heavy is ready to enter the repository.
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { statSync } from "node:fs";
import { join } from "node:path";
test("T-R1 no recording in the repository", () => {
  const root = join(import.meta.dirname, "..");
  const files = execFileSync("git", ["ls-files", "-co", "--exclude-standard", "-z"], { cwd: root }).toString().split("\0").filter(Boolean);
  assert.ok(files.includes("README.md"));
  assert.deepEqual(files.filter((f) => /\.(wav|aiff?|mp3|flac|m4a|ogg|logicx|poptune)$/i.test(f) || /^(refs|projects|listening)\//.test(f)), []);
  assert.deepEqual(files.filter((f) => statSync(join(root, f)).size > 200_000), []);
});
