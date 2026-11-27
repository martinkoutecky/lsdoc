import assert from "node:assert/strict";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { dirname } from "node:path";
import {
  classifyIntentional,
  classifyLineStartHtml,
  classifyNestedDollar,
  createFreshParsers,
  LINE_START_HTML_KIND,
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

  // D52 line-start inline HTML.
  const classifyHtml = (input, projection = null, format = "md", entrypoint = "block") => {
    const lsdocOriginal = projection ?? parsers.lsdoc(input, format, entrypoint);
    const before = JSON.stringify(lsdocOriginal);
    const result = classifyLineStartHtml({ input, format, entrypoint, lsdocOriginal, parsers });
    assert.equal(JSON.stringify(lsdocOriginal), before, "classifier mutated its input projection");
    return result;
  };
  for (const [input, format] of [
    ["- <mark style=\"background-color: red\">x</mark> rest", "md"],
    ["- TODO [#A] <b>x</b> rest", "md"],
    ["- title\r\n  <b>a</b> <i>b</i> rest\r\n", "md"],
    ["> <b>x</b> rest", "md"],
    ["* TODO <mark>x</mark> rest", "org"],
  ]) {
    const result = classifyHtml(input, null, format);
    assert.equal(result.status, "intentional", input);
    assert.equal(result.kind, LINE_START_HTML_KIND, input);
    const dispatched = classifyIntentional({
      input, format, entrypoint: "block", lsdocOriginal: parsers.lsdoc(input, format, "block"), parsers,
    });
    assert.equal(dispatched.kind, LINE_START_HTML_KIND, input);
  }
  assert.equal(
    classifyIntentional({
      input: "*$x$*", format: "md", entrypoint: "inline",
      lsdocOriginal: parsers.lsdoc("*$x$*", "md", "inline"), parsers,
    }).kind,
    NESTED_DOLLAR_KIND,
  );

  // A whole-line HTML block read inline is the other side of the rule: never intentional,
  // though the mask proof alone would accept it (top level: spanned; quote: spanless).
  const wholeLine = {
    blocks: [{
      kind: "bullet", level: 1, span: [0, 16],
      inline: [{ k: "inline_html", text: "<mark>x</mark>", span: [2, 16] }],
    }],
    refs: { page: [], block: [] },
  };
  assert.equal(classifyHtml("- <mark>x</mark>", wholeLine).reason, "whole-line");
  const quotedWholeLine = {
    blocks: [{
      kind: "quote", span: [0, 16],
      children: [{ kind: "paragraph", inline: [{ k: "inline_html", text: "<mark>x</mark>", span: [2, 16] }] }],
    }],
    refs: { page: [], block: [] },
  };
  assert.equal(classifyHtml("> <mark>x</mark>", quotedWholeLine).reason, "whole-line");
  // Same text twice in a quote, line 1 before text, line 2 whole-line: the real tree
  // keeps line 2 a block; reading line 2 inline too must not hide behind line 1.
  const quotedMixed = "> <mark>x</mark> rest\n> <mark>x</mark>";
  const quotedMixedTree = parsers.lsdoc(quotedMixed, "md", "block");
  assert.equal(quotedMixedTree.blocks[0].children[1].kind, "raw_html");
  assert.equal(classifyHtml(quotedMixed).status, "intentional");
  const quotedMixedBad = structuredClone(quotedMixedTree);
  quotedMixedBad.blocks[0].children[0].inline.push(
    { k: "break", span: [21, 22] },
    { k: "plain", text: "> ", span: [22, 24] },
    { k: "inline_html", text: "<mark>x</mark>", span: [24, 38] },
  );
  quotedMixedBad.blocks[0].children.pop();
  assert.equal(classifyHtml(quotedMixed, quotedMixedBad).reason, "whole-line");

  const html = "- <b>x</b> rest";
  const htmlProjection = parsers.lsdoc(html, "md", "block");
  const badSpan = structuredClone(htmlProjection);
  badSpan.blocks[0].inline[0].span = [3, 11];
  assert.equal(classifyHtml(html, badSpan).reason, "source");
  const notHtml = structuredClone(htmlProjection);
  notHtml.blocks[0].inline[0].text = "<b>x</b> rest";
  notHtml.blocks[0].inline[0].span = [2, 15];
  notHtml.blocks[0].inline.pop();
  assert.equal(classifyHtml(html, notHtml).reason, "standalone-shape");
  const extraRaw = structuredClone(htmlProjection);
  extraRaw.blocks.push({ kind: "raw_html", text: "<i>y</i>", span: [15, 15] });
  assert.equal(classifyHtml(html, extraRaw).reason, "raw-html-addition");
  const htmlSibling = structuredClone(htmlProjection);
  htmlSibling.blocks[0].inline.push({ k: "plain", text: "unrelated", span: [15, 15] });
  assert.equal(classifyHtml(html, htmlSibling).reason, "mask-proof");
  const htmlRef = structuredClone(htmlProjection);
  htmlRef.refs.page.push("Invented");
  assert.equal(classifyHtml(html, htmlRef).reason, "mask-proof");
  const midLine = structuredClone(parsers.lsdoc("- a <b>x</b> rest", "md", "block"));
  midLine.blocks[0].inline.push({ k: "plain", text: "unrelated", span: [17, 17] });
  assert.equal(classifyHtml("- a <b>x</b> rest", midLine).reason, "scope", "no mldoc split: nothing to prove");
  assert.equal(classifyHtml(html, null, "md", "inline").reason, "entrypoint");
  assert.equal(
    classifyIntentional({ input: html, format: "md", entrypoint: "block", lsdocOriginal: htmlSibling, parsers }).status,
    "unclassified",
  );

  console.log("intentional-divergence classifier: focused fail-closed tests passed");
} finally {
  parsers.close();
}
