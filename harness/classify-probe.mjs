// Classify each probe input's isolated mismatch (fresh oracle per input) with the
// intentional-divergence classifiers. Usage: node classify-probe.mjs <probe.json>
// Prints `same`, `intentional <kind>`, `oracle_leak` or `unclassified <reason>` per
// input; exits nonzero on any unclassified mismatch or oracle leak.
import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { canonJSON } from "./lib/compare.mjs";
import { classifyIntentional, createFreshParsers } from "./lib/intentional-divergence.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const parsers = createFreshParsers({
  lsdocPath: process.env.LSDOC_PARSE || join(here, "..", "target", "debug", "lsdoc-parse"),
});
let bad = 0;
try {
  for (const c of JSON.parse(readFileSync(resolve(process.argv[2]), "utf8"))) {
    const format = c.format || "md";
    const lsdoc = parsers.lsdoc(c.input, format, "block");
    const oracle = parsers.oracleBlock(c.input, format);
    if (oracle.err) { bad++; console.log(`oracle-error ${c.id}`); continue; }
    if (canonJSON(oracle.projection) === canonJSON(lsdoc)) { console.log(`same ${c.id}`); continue; }
    const r = classifyIntentional({ input: c.input, format, entrypoint: "block", lsdocOriginal: lsdoc, parsers });
    if (r.status !== "intentional") bad++;
    console.log(`${r.status} ${r.kind ?? r.reason} ${c.id} ${JSON.stringify(c.input)}`);
  }
} finally {
  parsers.close();
}
process.exit(bad ? 1 : 0);
