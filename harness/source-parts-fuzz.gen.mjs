// Fuzz inputs for the source-part invariants in `tests/source_parts.rs`: the first 2000
// inputs per format of `node fuzz.mjs <n> 99 [org]`, written to
// `tests/fixtures/source-parts-fuzz.json`. Usage: node source-parts-fuzz.gen.mjs
import { writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import { makeGenInput } from "./lib/fuzzgen.mjs";

const N = 2000;
const out = [];
for (const format of ["md", "org"]) {
  const gen = makeGenInput(format, 99);
  for (let i = 0; i < N; i++) out.push({ input: gen(), format });
}
const dir = dirname(fileURLToPath(import.meta.url));
writeFileSync(
  join(dir, "..", "tests", "fixtures", "source-parts-fuzz.json"),
  JSON.stringify(out, null, 0) + "\n",
);
