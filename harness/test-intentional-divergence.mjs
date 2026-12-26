import assert from "node:assert/strict";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { dirname } from "node:path";
import {
  BACKTICK_KEY_KIND,
  classifyIntentional,
  classifyNestedDollar,
  createFreshParsers,
  NESTED_DOLLAR_KIND,
} from "./lib/intentional-divergence.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const parsers = createFreshParsers({
  lsdocPath: process.env.LSDOC_PARSE || join(here, "..", "target", "debug", "lsdoc-parse"),
});

const classify = (input, entrypoint = "inline", projection = null, format = "md") => {
  const lsdocOriginal = projection ?? parsers.lsdoc(input, format, entrypoint);
  const before = JSON.stringify(lsdocOriginal);
  const result = classifyNestedDollar({ input, format, entrypoint, lsdocOriginal, parsers });
  assert.equal(JSON.stringify(lsdocOriginal), before, "classifier mutated its input projection");
  return { result, projection: lsdocOriginal };
};

try {
  for (const input of [
    "*$x$*",
    "*a $x$ b $y$ c*",
    "[*$x$*](u)",
    "_[*$x$*](u)_",
    "*$x_{i}$*",
    "*$a[[Foo]]b$*",
    "*_a_$x$*",
  ]) {
    const { result } = classify(input);
    assert.equal(result.status, "intentional", input);
    assert.equal(result.kind, NESTED_DOLLAR_KIND, input);
  }

  const block = classify("*$a[[Foo]]b$*", "block");
  assert.equal(block.result.status, "intentional");
  assert.deepEqual(block.projection.refs.page, [], "opaque math must not retain the page ref");
  assert.deepEqual(
    parsers.oracleBlock("*$a[[Foo]]b$*", "md").projection.refs.page,
    ["Foo"],
    "the accepted ref delta must be a proven removal",
  );

  assert.equal(classify("$x$").result.status, "unclassified");
  assert.equal(classify("*[$x$](u)*").result.status, "unclassified");
  assert.equal(classify("*$x$*", "inline", null, "org").result.status, "unclassified");

  const valid = parsers.lsdoc("*$x$*", "md", "inline");
  const malformedSpan = structuredClone(valid);
  malformedSpan[0].children[0].span = [1, 999];
  assert.equal(classify("*$x$*", "inline", malformedSpan).result.status, "unclassified");

  const unknownMode = structuredClone(valid);
  unknownMode[0].children[0].mode = "Unknown";
  assert.equal(classify("*$x$*", "inline", unknownMode).result.status, "unclassified");

  const overlap = structuredClone(valid);
  overlap[0].children.push(structuredClone(overlap[0].children[0]));
  assert.equal(classify("*$x$*", "inline", overlap).result.status, "unclassified");

  const siblingChange = structuredClone(valid);
  siblingChange.push({ k: "plain", text: "unrelated", span: [5, 5] });
  assert.equal(classify("*$x$*", "inline", siblingChange).result.status, "unclassified");

  const linked = parsers.lsdoc("[*$x$*](u)", "md", "inline");
  const badFull = structuredClone(linked);
  badFull[0].full = "not-source-identical";
  assert.equal(classify("[*$x$*](u)", "inline", badFull).result.status, "unclassified");

  const refAddition = parsers.lsdoc("*$a[[Foo]]b$*", "md", "block");
  refAddition.refs.page.push("Invented");
  assert.equal(
    classify("*$a[[Foo]]b$*", "block", refAddition).result.status,
    "unclassified",
  );

  const invalidStandalone = [{
    k: "emphasis",
    emph: "Italic",
    children: [{ k: "latex", mode: "Inline", body: " x", span: [1, 5] }],
    span: [0, 6],
  }];
  assert.equal(
    classify("*$ x$*", "inline", invalidStandalone).result.reason,
    "standalone-shape",
  );

  const backslashDelimited = [{
    k: "emphasis",
    emph: "Italic",
    children: [{ k: "latex", mode: "Inline", body: "x", span: [1, 6] }],
    span: [0, 7],
  }];
  assert.equal(
    classify("*\\(x\\)*", "inline", backslashDelimited).result.reason,
    "source",
  );

  const leakProjection = parsers.lsdoc("*$x$*", "md", "inline");
  const leakParsers = {
    ...parsers,
    oracleInline(input, format) {
      if (input === "*$x$*") return { inline: structuredClone(leakProjection), err: null };
      return parsers.oracleInline(input, format);
    },
  };
  assert.deepEqual(
    classifyNestedDollar({
      input: "*$x$*",
      format: "md",
      entrypoint: "inline",
      lsdocOriginal: leakProjection,
      parsers: leakParsers,
    }),
    { status: "oracle_leak", reason: "isolated-match" },
  );

  const structuralProjection = parsers.lsdoc("*$x$*", "md", "block");
  const structuralParsers = {
    ...parsers,
    oracleBlock(input, format) {
      const result = parsers.oracleBlock(input, format);
      result.projection.blocks.push({ kind: "hr" });
      return result;
    },
  };
  assert.equal(
    classifyNestedDollar({
      input: "*$x$*",
      format: "md",
      entrypoint: "block",
      lsdocOriginal: structuralProjection,
      parsers: structuralParsers,
    }).reason,
    "structure",
  );

  // D52: the key of a Markdown property never begins with a backtick.
  const classifyKey = (input, projection = null, format = "md", using = parsers) => {
    const lsdocOriginal = projection ?? parsers.lsdoc(input, format, "block");
    return classifyIntentional({ input, format, entrypoint: "block", lsdocOriginal, parsers: using });
  };
  for (const input of [
    "- `a:: b` tail",
    "k:: v\n`a:: b`\nl:: w",
    "```x:: y\n`a:: b\n```", // the second key shows only once the first is text
    "`a:: b;;,,` c", // the first masks occur in the input
    "`a:: *$x$*", // with D48 in the same line
    "`a:: b`\n$`a:: b`", // the same text ends the key of a property both read
  ]) {
    const result = classifyKey(input);
    assert.equal(result.status, "intentional", input);
    assert.equal(result.kind, BACKTICK_KEY_KIND, input);
  }
  const keyed = "- `a:: b` tail";
  // mldoc's own reading, an unrelated change beside the class, and a changed span all fail.
  assert.equal(classifyKey(keyed, parsers.oracleBlock(keyed, "md").projection).status, "oracle_leak");
  const extraBlock = parsers.lsdoc(keyed, "md", "block");
  extraBlock.blocks.push({ kind: "hr" });
  assert.equal(classifyKey(keyed, extraBlock).reason, "mask-proof");
  const movedSpan = parsers.lsdoc(keyed, "md", "block");
  movedSpan.blocks[0].span = [0, 1];
  assert.equal(classifyKey(keyed, movedSpan).reason, "mask-proof");
  // An ordinary property lsdoc failed to read is not of the class.
  const lost = "k:: v";
  const lostTree = { blocks: [{ kind: "paragraph", inline: [{ k: "plain", text: lost }] }], refs: { page: [], block: [] } };
  assert.equal(classifyKey(lost, lostTree).status, "unclassified");
  // Nor is it beside a backtick key.
  const both = "`a:: b`\n\nk:: v";
  const bothTree = parsers.lsdoc(both, "md", "block");
  bothTree.blocks.pop();
  assert.equal(classifyKey(both, bothTree).status, "unclassified");
  // Org has no such property.
  assert.equal(classifyKey(keyed, extraBlock, "org").status, "unclassified");

  console.log("intentional-divergence classifier: focused fail-closed tests passed");
} finally {
  parsers.close();
}
