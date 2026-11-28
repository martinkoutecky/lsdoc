// Generates drawer-spans-probe.json: property-drawer delimiter families × format × EOL.
// Usage: node drawer-spans-probe.gen.mjs drawer-spans-probe.json. corpus.blocks.gen.mjs and
// corpus.org.gen.mjs append the generated rows of their format to the corpus.
import { writeFileSync } from "node:fs";
const out = process.argv[2];
const P = "Title\n:PROPERTIES:\n:a: A\n";
const base = {
  // shared closer/opener line `:END::PROPERTIES:`
  "shared": P + ":END::PROPERTIES:\n:b: B\n:END:\nafter",
  "shared-sp": P + ":END:  :PROPERTIES:\n:b: B\n:END:\nafter",
  "shared-tail": P + ":END::PROPERTIES:\n:b: B\n:END: rest\nafter",
  "shared-stray": P + ":END::PROPERTIES:\n:b: B\nstray\n:END:\nafter",
  "shared-three": P + ":END::PROPERTIES:\n:b: B\n:END::PROPERTIES:\n:c: C\n:END:\nafter",
  "shared-dir": P + ":END::PROPERTIES:\n:b: B\n:END:#+x: y\nafter",
  // a closer tail before a later construct
  "rest-dir": P + ":END: rest\n#+x: y\nafter",
  "rest-drawer": P + ":END: rest\n:PROPERTIES:\n:b: B\n:END:\nafter",
  "rest-mdrow": P + ":END: rest\nb:: B\nafter",
  "rest-blank-dir": P + ":END: rest\n\n#+x: y\nafter",
  "ws-dir": P + ":END: \n#+x: y\nafter",
  "ws-drawer": P + ":END:\t\n:PROPERTIES:\n:b: B\n:END:\nafter",
  "ws-mdrow": P + ":END: \nb:: B\nafter",
  "sp-dir-same": P + ":END: #+x: y\nafter",
  "sp-mdrow-same": P + ":END: k:: v\nafter",
  "sp-drawer-same": P + ":END: :PROPERTIES:\n:b: B\n:END:\nafter",
  // a rejected or tailed later drawer
  "later-stray": P + ":END:\n:PROPERTIES:\n:b: B\nstray\n:END:\nafter",
  "later-rest": P + ":END:\n:PROPERTIES:\n:b: B\n:END: rest\nafter",
  "later-cr-dir": P + ":END:\n:PROPERTIES:\n:b: B\n:END:\r#+x: y\nafter",
  "later-cr": P + ":END:\n:PROPERTIES:\n:b: B\n:END:\rafter",
  "later-dir-same": P + ":END:\n:PROPERTIES:\n:b: B\n:END:#+x: y\nafter",
  "later-mdrow-same": P + ":END:\n:PROPERTIES:\n:b: B\n:END:k:: v\nafter",
  "later-later-stray": P + ":END:\n:PROPERTIES:\n:b: B\n:END:\n:PROPERTIES:\n:c: C\nstray\n:END:\nafter",
  "later-rest-dir": P + ":END:\n:PROPERTIES:\n:b: B\n:END: rest\n#+x: y\nafter",
  "dir-then-stray": "Title\n#+x: y\n:PROPERTIES:\n:b: B\nstray\n:END:\nafter",
  "dir-then-rest": "Title\n#+x: y\n:PROPERTIES:\n:b: B\n:END: rest\nafter",
  "dir-then-cr-dir": "Title\n#+x: y\n:PROPERTIES:\n:b: B\n:END:\r#+z: w\nafter",
  "mdrow-then-stray": "Title\nx:: Y\n:PROPERTIES:\n:a: A\nstray\n:END:\nafter",
  "mdrow-then-rest": "Title\nx:: Y\n:PROPERTIES:\n:a: A\n:END: rest\nafter",
  "mdrow-then-cr-dir": "Title\nx:: Y\n:PROPERTIES:\n:a: A\n:END:\r#+z: w\nafter",
  "mdrow-then-ws": "Title\nx:: Y\n:PROPERTIES:\n:a: A\n:END: \nafter",
  "mdrow-then-cr": "Title\nx:: Y\n:PROPERTIES:\n:a: A\n:END:\rafter",
  // controls and exact-offset inputs
  "canon": P + ":END:\nafter",
  "indent-close": P + "  :END:\nafter",
  "cr-close": P + ":END:\rafter",
  "cr-close-dir": P + ":END:\r#+x: y\nafter",
  "dir-tail": P + ":END:#+x: tail\nafter",
  "mdrow-tail": P + ":END:key:: value\nafter",
  "logbook-ws": "Title\n:LOGBOOK:\nCLOCK: [2026-11-27 Fri 10:00]\n:END: \nafter",
  "logbook-ws-cr": "Title\n:LOGBOOK:\nCLOCK: [2026-11-27 Fri 10:00]\n:END: \rafter",
  "logbook-two": "Title\n:LOGBOOK:\nCLOCK: x\n:END:\n:LOGBOOK:\nCLOCK: y\n:END:\nafter",
  "directive-blank": "#+x: y\n\nafter",
  "directive-nbsp": "#+x:  y ",
  "roam": ":PROPERTIES:\n:ID: U\n:END:\n#+title: Foo\n",
  "end-false": "Title\n:PROPERTIES:\n:a: A\n:end: false\n:END:\nafter",
  "folded-end-dir": P + ":END:\n#+END: own\nafter",
  "md-end-row": "Title\nend:: 1\n:PROPERTIES:\n:a: A\n:END:\nafter",
  "empty-second": P + ":END:\n:PROPERTIES:\n:END:\nafter",
  "opener-cr": "Title\n:PROPERTIES:\r:a: A\n:END:\nafter",
  "see-ref": P + ":END: see [[P]]\nafter",
  "dir-space-name": P + ":END:#+a b: c\nafter",
  "dir-begin-same": P + ":END:#+BEGIN_x: y\nafter",
  "dir-comment-same": P + ":END:# c\nafter",
  "heading-shared": "* h :PROPERTIES::END::PROPERTIES:",
  "heading-then-shared": "* h\n:PROPERTIES:\n:a: A\n:END::PROPERTIES:\n:b: B\n:END:\nbody",
  "heading-then-rest-dir": "* h\n:PROPERTIES:\n:a: A\n:END: rest\n#+x: y\nbody",
  "list-rest-drawer": "- item\n  :PROPERTIES:\n  :a: A\n  :END: rest\n  :PROPERTIES:\n  :b: B\n  :END:\n",
  "list-shared": "- item\n  :PROPERTIES:\n  :a: A\n  :END::PROPERTIES:\n  :b: B\n  :END:\n- next",
  "quote-drawer": "> :PROPERTIES:\n> :a: A\n> :END::PROPERTIES:\n> :b: B\n> :END:\n",
  "begin-quote-shared": "#+BEGIN_QUOTE\n  :PROPERTIES:\n  :a: A\n  :END::PROPERTIES:\n  :b: B\n  :END: rest\n#+END_QUOTE",
  // suppressed contexts: list content and #+BEGIN_ bodies (Org has no drawer parser there)
  "list-one-rest": "- item\n  :PROPERTIES:\n  :a: A\n  :END: rest\n  after\n",
  "list-rest-dir": "- item\n  :PROPERTIES:\n  :a: A\n  :END: rest\n  #+x: y\n",
  "list-shared-rest": "- item\n  :PROPERTIES:\n  :a: A\n  :END::PROPERTIES:\n  :b: B\n  :END: rest\n",
  "list-stray": "- item\n  :PROPERTIES:\n  :a: A\n  :END:\n  :PROPERTIES:\n  :b: B\n  stray\n  :END:\n",
  "bq-one-rest": "#+BEGIN_QUOTE\n:PROPERTIES:\n:a: A\n:END: rest\n#+END_QUOTE",
  "bq-rest-drawer": "#+BEGIN_QUOTE\n:PROPERTIES:\n:a: A\n:END: rest\n:PROPERTIES:\n:b: B\n:END:\n#+END_QUOTE",
  "bq-shared": "#+BEGIN_QUOTE\n:PROPERTIES:\n:a: A\n:END::PROPERTIES:\n:b: B\n:END:\n#+END_QUOTE",
  "bq-rest-dir": "#+BEGIN_QUOTE\n:PROPERTIES:\n:a: A\n:END: rest\n#+x: y\n#+END_QUOTE",
  // same-line suffix that is itself a heading, before a later row / directive (outline events)
  "suffix-heading-md": ":PROPERTIES:\n:key: value\n:END: # Kept\nnext:: property\n",
  "suffix-heading-org": ":PROPERTIES:\n:key: value\n:END:* Kept\n#+NEXT: property\n",
  "row-then-suffix-heading-md": "first:: value\n:PROPERTIES:\n:key: value\n:END: # Retried\n",
  "dir-then-suffix-heading-org": "#+FIRST: value\n:PROPERTIES:\n:key: value\n:END:* Retried\n",
  "chain": "Title\n:PROPERTIES:\n:a: 1\n:END::PROPERTIES:\n:b: 2\n:END:#+x: y\n:PROPERTIES:\n:c: 3\n:END:\r#+z: w\nk:: v\n:PROPERTIES:\n:d: 4\n:END:\nafter\n",
  "rejects": ":PROPERTIES:\n:a: 1\n:END: rest\n:PROPERTIES:\n:b: 2\n:END:\n:PROPERTIES:\n:a: 1\n:END:\n:PROPERTIES:\n:b: 2\nstray\n:END:\n:PROPERTIES:\n:a: 1\n:END::PROPERTIES:\n:b: 2\nstray\n:END:\n:PROPERTIES:\n:a: 1\n:END: \n#+x: y\nplain\n",
  "dir-blank-drawer": "Title\n#+x: y\n\n:PROPERTIES:\n:a: A\n:END: rest\n#+z: w\nafter",
  "md-blank-dir": "Title\nx:: Y\n\n#+z: w\n:PROPERTIES:\n:a: A\n:END:\nafter",
};
const suffixes = { sp: " ", tab: "\t", ff: "\f", nbsp: " ", sub: "\u001a", rest: " rest" };
for (const [k, s] of Object.entries(suffixes)) base["suffix-" + k] = P + ":END:" + s + "\nafter";
// A property drawer, a blank separator and a follower inside a quote-like container: Org
// parses these bodies without a drawer parser, so each colon run is its own example and a
// blank line never joins two runs.
const containers = {
  bq: (b) => "#+BEGIN_QUOTE\n" + b + "#+END_QUOTE\n",
  bqi: (b) => "  #+BEGIN_QUOTE\n" + b.replace(/^(?=.)/gm, "  ") + "  #+END_QUOTE\n",
  note: (b) => "#+BEGIN_NOTE\n" + b + "#+END_NOTE\n",
  gt: (b) => b.replace(/^(.*)\n/gm, (_, l) => (l ? "> " + l : ">") + "\n"),
  gtsp: (b) => b.replace(/^(.*)\n/gm, (_, l) => "> " + l + "\n"),
};
const followers = {
  hello: ": hello\n",
  drawer: ":PROPERTIES:\n:b: B\n:END:\n",
  open: ":PROPERTIES:\n:b: B\n",
  logbook: ":LOGBOOK:\nx\n:END:\n",
  text: "text\n",
};
for (const [ck, wrap] of Object.entries(containers)) {
  for (const [sk, sep] of Object.entries({ blank: "\n", blank2: "\n\n" })) {
    for (const [fk, f] of Object.entries(followers)) {
      base[`sep-${ck}-${sk}-${fk}`] = wrap(":PROPERTIES:\n:a: A\n:END:\n" + sep + f);
    }
  }
  base[`sep-${ck}-empty`] = wrap(":PROPERTIES:\n:END:\n\ntext\n");
  base[`sep-${ck}-chain`] = wrap(":PROPERTIES:\n:a: A\n:END:\n#+x: y\n".repeat(3));
  // a directive inside a list item inside the container (nested coordinates)
  base[`nested-${ck}-item-dir`] = wrap("- item\n  #+x: y\n");
  // two plain colon runs; a drawer after a `#+key:` item or a same-line raw-HTML tail
  base[`sep-${ck}-plain`] = wrap(": a\n\n: b\n");
  base[`sep-${ck}-dir-drawer`] = wrap("#+BEGIN_::\n:PROPERTIES:\n:a: A\n:END:\n\n: hello\n");
  base[`sep-${ck}-html-tail`] = wrap("<div>x</div>:PROPERTIES:\n:a: A\n:END: rest\ntext\n");
}
base["sep-list-plain"] = "- item\n  : a\n\n  : b\n";
base["sep-list-dir-drawer"] = "- item\n  #+BEGIN_::\n  :PROPERTIES:\n  :a: A\n  :END:\n\n  : b\n";
base["sep-list-html-tail"] = "- item\n  <div>x</div>:PROPERTIES:\n  :a: A\n  :END: rest\n  text\n";
// a rejected (non-property body line) or unclosed property drawer in a quote body
for (const [ck, wrap] of Object.entries(containers)) {
  base[`sep-${ck}-stray`] = wrap(":PROPERTIES:\nstray\n:END:\nafter\n");
  base[`sep-${ck}-unclosed`] = wrap(":PROPERTIES:\n:a: A\ntext\n");
}
const cases = [];
for (const [id, input] of Object.entries(base)) {
  for (const format of ["org", "md"]) {
    cases.push({ id: `${id}-${format}-lf`, format, input });
    if (input.includes("\n")) {
      // CRLF variant: every LF that is not part of an existing CR-LF pair.
      cases.push({ id: `${id}-${format}-crlf`, format, input: input.replace(/\r?\n/g, "\r\n") });
      cases.push({ id: `${id}-${format}-cr`, format, input: input.replace(/\r?\n/g, "\r") });
    }
  }
}
writeFileSync(out, JSON.stringify(cases, null, 1) + "\n");
console.log(`wrote ${cases.length} cases`);
