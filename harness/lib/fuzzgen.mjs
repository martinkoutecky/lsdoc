// The fuzz input generator shared by `fuzz.mjs` and the fixture generators that replay it
// (`source-parts-fuzz.gen.mjs`): a biased-random token concatenation, one LCG per stream.

// token alphabet biased toward the adversarial inline band, per format.
export const TOKENS_MD = [
  "*", "**", "***", "_", "__", "~~", "==", "^^", "`", "``",
  "[[", "]]", "((", "))", "{{", "}}", "[", "]", "(", ")", "{", "}",
  "#", "#tag", "[[Foo]]", "((11111111-1111-1111-1111-111111111111))",
  "[label]", "](url)", "{{embed ", "{{query ", "https://x.com/a", "http://y.org",
  "\\", "\\[", "\\#", "\\`", "$", "$x$", "$$", "!", "![a]", "<", ">", "<https://z.io>",
  "a", "b", " ", "  ", "\n", "café", "中文", "😀", ".", ",", "!", ":", "-", "/",
  "TODO ", "[#A] ", "[ ] ", "\t", "word", "x", "#[[", "tag", "::",
  // frame-body vocabulary (D33-D37 area: indented/nested #+BEGIN frames, all-ws lines, \f)
  "#+BEGIN_QUOTE\n", "#+END_QUOTE\n", "#+BEGIN_NOTE\n", "#+END_NOTE\n",
  "  #+BEGIN_A\n", "  #+END_A\n", "- #+BEGIN_NOTE\n", "  #+END_NOTE\n",
  "#+BEGIN_SRC t\n", "#+END_SRC\n", "  \n", "   \n", " \t\n", "\f", "\f  \n", "  a\n", "   a\n",
];
export const TOKENS_ORG = [
  "* ", "** ", "*** ", "*", "/", "_", "+", "~", "=", "^", "^^",
  "[[", "]]", "][", "[[target]]", "[[t][l]]", "[fn:1]", "<2026-06-26 Fri>", "[2026-06-20 Sat]",
  "#+TITLE: ", "#+BEGIN_SRC ", "#+END_SRC", "#+BEGIN_QUOTE", "#+END_QUOTE", "#+NAME: ",
  ":PROPERTIES:", ":key: value", ":END:", "SCHEDULED: ", "DEADLINE: ",
  "TODO ", "DONE ", "[#A] ", ":tag1:tag2:", "- ", "+ ", "1. ", "| a | b |",
  "\\", "a", "b", " ", "  ", "\n", "café", "中文", "😀", ".", "/", "_x", "^y", "word",
  // frame-body vocabulary (D33-D37 area: indented/nested #+BEGIN frames, all-ws lines, \f)
  "#+BEGIN_QUOTE\n", "#+END_QUOTE\n", "#+BEGIN_NOTE\n", "#+END_NOTE\n",
  "  #+BEGIN_A\n", "  #+END_A\n", "#+BEGIN_EXAMPLE\n", "#+END_EXAMPLE\n",
  "  \n", "   \n", " \t\n", "\f", "\f  \n", "  a\n", "   a\n", "  <b>ab</b>\n", "$$\n",
];
/** A generator of fuzz inputs for `format` ("md" | "org"), seeded like `fuzz.mjs [count] [seed]`. */
export function makeGenInput(format, seed) {
  const tokens = format === "org" ? TOKENS_ORG : TOKENS_MD;
  const rng = () => {
    seed = (seed * 1103515245 + 12345) & 0x7fffffff;
    return seed / 0x7fffffff;
  };
  const pick = (a) => a[Math.floor(rng() * a.length)];
  return function genInput() {
    const len = 1 + Math.floor(rng() * 14);
    let s = "";
    for (let i = 0; i < len; i++) s += pick(tokens);
    return s;
  };
}
