# Known byte-exact divergences from mldoc@1.5.7 — status

Cases where lsdoc's AST differs from mldoc's. D1–D47 (and D49, D50) were pre-existing parity findings
(verified — none introduced by the container-frame rewrite / O(n) audit; the audit merely
*surfaced* them). D48 and D52 are later, explicitly intentional product divergences. Fixing an open
parity finding lowers the unclassified fuzz floor; D48 and D52 are instead held behind semantic proof.

## Status (Jul 2 2026)
| # | divergence | status | commit |
|---|---|---|---|
| D1 | trailing bare `>` at EOF → paragraph | **FIXED** | `46baefa` |
| D2 | def-list-after-para keeps the break (block content) | **FIXED** | `43c8c6d` |
| D3 | count `[:` inside hiccup strings (naive quote escape) | **FIXED** | `413f996` |
| D4 | CR→LF in inline literal-break + code text | **FIXED** | `c26b8ca` |
| D5 | multi-line `$$…$$` → display-math block | **FIXED** | `912b1bd` |
| D6 | multi-line HTML → raw_html block | **FIXED** | `2fa647a` |
| D7 | org `[[url][label]]` label spans a newline | **FIXED** | `65df867` |
| D8 | org `^{…}`/`_{…}` script non-space fallback | **FIXED** | `65df867` |
| D9 | block-ref `((…))` content spans a newline | **FIXED** | `65df867` |
| D10 | inline_html accepts UNKNOWN tags (mldoc → plain) | **FIXED** | `b85f4d7` |
| D11 | `<br/>` no-space → inline_html (mldoc → plain) | **FIXED** | `b85f4d7` |
| D12 | single-line `<b>`/`<i>` phrasing tags → raw_html (mldoc → plain) | **FIXED** | `b85f4d7` |
| D13 | md link-label doesn't reparse entities/latex (`[\alpha](u)`, `[$x$](u)`) | **FIXED** | `2c77af8` |
| D14 | timestamp token order-permissive (`<… +1d 12:00>` accepts both vs mldoc date-only) | **FIXED** | `187ecbf` |
| D15 | md drawer name rejects punctuation (`:LOG@BOOK:` → paragraph vs mldoc drawer) | **FIXED** | `931a2a5` |
| D16 | email requires closing `>` (`<a@b.co` → plain; mldoc → email, `<`/`>` both optional per `syntax/email_address.ml:33-34`; ditto `<a@b co>` → email `a@b` + plain) | **FIXED** | `86d4d33` |
| D17 | md `data:` image parses as Search instead of `Embed_data` | **FIXED** | `2c77af8` |
| D18 | org `[[u][a]b]]` treats single `]` as terminator instead of label text | **FIXED** | `2c77af8` |
| D19 | emphasis close-guard: 1.5.7 artifact never closes right after an ABSORBED marker (`*a **` → It("a ")+`*`, not It("a *")); provenance-tracked back-off to the run start; published source (1.5.5==1.5.8) lacks the guard — oracle wins | **FIXED** | `30d0842` |
| D20 | inline displayed `$$…$$` body allows lone `$` + `\$` escape (mldoc: `take_while(∉{$,CR,LF})` then literal `$$` or fail → plain-`$` fallback: `$$$a$$` → `$`+Displayed("a"), `$$a$b$$` → `$`+Inline("a")+plain; `inline.ml:534-541`) | **FIXED** | `d32a88b` |
| D21 | md property value kept raw after one `":: "` space (mldoc: `Parsers.spaces` skip {sp,tab,SUB,FF} + `String.trim` both ends {sp,tab,LF,CR,FF}; only_key `k::`+spaces+EOL → `""`; `markdown_property.ml`) | **FIXED** | `d32a88b` |
| D22 | org block phase: `#+X: v` classification family — Directive rejects `BEGIN_` ci (ARTIFACT: source is case-sensitive — oracle wins), Drawer.parse2 `#+NoSpaceName: v` → Property_Drawer, many1 fold (blank-line-tolerant, `:END:` spill re-entry, `:end:`-key = closer), heading0.ml title lookahead (Drawer-not-Directive) | **FIXED** | `5c8ea6a` |
| D23 | macro plain args trimmed (mldoc: greedy `take_while1(≠',')` keeps trailing spaces — `{{embed ] }}` → `["] "]`; empty/space-only slots invalidate the macro; `inline.ml:977-1021`) | **FIXED** | `7d835c3` |
| D24 | org hard-break `\`+EOL emitted extra Break (mldoc `string "\\" <* eol` consumes ONE EOL byte — CRLF keeps the `\n` break; `inline.ml:456`) | **FIXED** | `7d835c3` |
| D25 | org heading tags accepted empty segments (mldoc: `:seg(:seg)*:` consume-all — interior `::` kills ALL tags, all-empty `::` = empty tags + title rewrite; `heading0.ml:79-82`) | **FIXED** | `7d835c3` |
| D26 | org non-braced `^`-script at `\`+EOL — floor row 10 was reclassified: it was D24 (hardbreak) + D22 (directive) compounds; the minimal script case matches | **CLOSED (not a divergence)** | — |
| D28 | org `#+NAME: v` (Drawer.parse2) property values ref-scanned — mldoc hardcodes refs `[]` for parse2 entries, per-entry provenance within a folded drawer (`drawer.ml:74`); also made `vdiff_iso` refs-aware (was blocks-only) | **FIXED** | `76df562` |
| D29 | md block-ref `((…))` inner text unescaped (mldoc: verbatim `String.sub` slice — `\`` kept; `inline.ml` block_reference) | **FIXED** | `a53d35f` |
| D30 | md `<quick_link>` kept `\X` in label/url (1.5.7 ARTIFACT unescapes label + url.link, keeps full_text + protocol raw; published quick_link_aux can't produce label≠full — oracle wins; org quick links stay raw) | **FIXED** | `a53d35f` |
| D31 | org `[[url][label]]` with `:`-target → Search (mldoc Scanf `%[^:]:%[^\n]`: EMPTY protocol ok, link truncated at LF, `//` stripped, file-first, Search only when no colon; `inline.ml:647-664`) | **FIXED** | `a53d35f` |
| D32 | org hash-tag captured `[[…]]` across a newline (mldoc tag capture is EOL-bounded via `page_ref`'s `non_eol`; top-level link targets/labels MAY span newlines; script bodies never parse links) | **FIXED** | `a53d35f` |
| D33 | ci-matched raw-html closes case-normalized to the opener's token (match_tag rebuilds with canonical `</tag>` — intermediate closes too, attr-value quirk, `/>` fallback verbatim; block raw/view + inline_html). Was mis-filed as a second "D9" during the Jul 2026 raw-html index audit | **FIXED** | `cf3d2be` |
| D34 | `#+BEGIN_X` frame-body re-parse parity: peek-10 misses the virtual final `\n` (both gates), post-close remainder wrongly indent-stripped, `strip_view` lacks mldoc's `safe_sub` exact-indent no-op (all-ws line == indent survives verbatim), spurious empty para on blank first body line. The 9 viewcap probes + 5 new shapes | **FIXED** | `ea0cb31` |
| D35 | NESTED frames × all-ws line: mldoc clears indents SEQUENTIALLY per frame level, lsdoc folds strips cumulatively — `safe_sub`'s no-op breaks the composition lemma (`strip_view(t,A+B) ≠ strip_view(strip_view(t,A),B)` for all-ws `t`, e.g. 3-ws line under strips 2+1 → mldoc `" "`, lsdoc `"   "`). Only all-ws lines in ≥2 nested indent-bearing frames diverge (non-ws lines compose exactly). Pre-existing (pre-D34 lsdoc emptied such lines — mldoc NEVER empties an all-ws line), fuzz-unreachable. Probes `harness/d35-probe.json` (x01/x02, x03 = single-frame control OK). Fixing exactly needs sequential per-frame semantics for all-ws views — an O(depth)-per-line walk is Θ(n²)-able (frames ≈11 bytes each, ws lines ≈1 byte), so an O(n)-preserving design (NSE-style jump structure / piecewise map / bounded fallback) needs a decision. Design round verdict (`subagent-tasks/notes/d35-design-review.md`): BOTH candidate designs refuted (rollback-sibling + query-chain adversaries; piece-count 2^k family); no O(n) design known, no lower bound either; exact log-factor fallback exists (min segment tree, `O((frames + all-ws bytes)·log depth)`) — Martin approved the exact log fallback (α): StripSeqTree min segment tree, `O((frames + all-ws bytes)·log depth)`, the THIRD sanctioned exception (LINEARITY.md + CLAUDE.md) | **FIXED** | `13a77a7` |
| D37 | frame indent derivation: an ALL-space/tab FIRST body line makes mldoc `get_indent` return 0 (the try/with never raises — `prelude.ml:199`) ⇒ NO stripping for the whole body; lsdoc derives indent = leading_ws = len and strips (`#+BEGIN_QUOTE\n  \n  a\n#+END_QUOTE`: mldoc para `  a`, lsdoc `a`). Pre-existing (confirmed on pre-D35 HEAD). Also predicted at `block_code_texts` (`indent = leading_ws(texts[0])` — same quirk for SRC/EXAMPLE, verify). Probes s02/s03 in `harness/d35-verify-my-probe.json` + `harness/d37-probe.json` (14 rows) | **FIXED** | `5f6c836` |
| D36 | clear-indents whitespace-SET mismatch: mldoc's branch test uses `ltrim` over `{' ','\f','\n','\r','\t'}` then `safe_sub` strips `indent` BYTES blindly (a `\f`-led ws line under an indented frame: mldoc `"\f  "` → `" "` — the `\f` itself is stripped); lsdoc's `strip_view` gates branch 1 on space/tab `leading_ws` and branch 2 on Unicode `trim()`. Depth-1 reachable (ff01 in `harness/d35-wsset-probe.json`); VT/NBSP unaffected (not in mldoc's set). Found by the D35 design round's side probe | **FIXED** | `9f8899a` |

| D38 | md hard-break rule is DISPATCH-scoped, not "2 trailing ws": mldoc fires `Markdown_line_breaks.parse` only from the `' '` peek-arm (`inline.ml:1372`), counting `ws = take_while1 {' ','\t','\x1a','\f'}` ≥ 2 to eol; tab/FF-led runs are consumed whole by the plain/ws fallback (no inner dispatch) while leading `\x1a`s are absorbed into the word. lsdoc used trailing `{' ','\t'}` ≥ 2 — wrong in BOTH directions (`"x\t \n"` → falsely hardbreak; `"x \f\n"` → falsely plain). Found by the close-out ENUMERATION (427,814 frame-body cases: 64,010 diffs = 3 classes = this ONE mechanism at depths 1-3; org 100% clean; report `harness/_enum-report.json`); top-level reachable both directions. Transcription-first per Martin's directive; the effective rule survived adversarial spec-check refutation; CRLF/lone-CR eol + EOF-plain rows oracle-pinned; acceptance = enumeration 427,814 → 0 (verified twice) | **FIXED** | `741dcf4` |
| D39 | UMBRELLA (triage DONE Jul 3 via the block-opener TRANSCRIPTION AUDIT `subagent-tasks/notes/block-opener-transcription.md` + oracle confirmation `harness/d39-transcription-probe.json`, 38 probes / 31 REAL): the extended-fuzz findings (`harness/d39-fuzz-findings.txt`) decompose into D40 (SUB/FF ws-set opener class — covers ALL the org fuzz findings) + D41 (md front matter) + D42 (md footnote-def body rule) + a REMAINING md-inline family NOT explained by block openers: `***\\\`***` emphasis backslash-code (mldoc keeps `` ` ``, lsdoc `` \` ``) and `[-\\\\\`](url)` link-label (mldoc plain, lsdoc code) — needs an inline transcription pass (emphasis body + link-label reparse). Oracle REFUTED 5 audit predictions on their minimal inputs: `#+RESULTS:` both formats (likely post-1.5.7 in the ~1.5.9 checkout), md HTML comments, CR-run eols (`a\r\r# b`), SUB-before-fence-closer, deflist-SUB — do NOT fix these against the checkout | **OPEN (md-inline residue only)** | — |
| D40 | SUB/FF whitespace-SET class at BLOCK OPENERS (one mechanism, ~20 sites, BOTH formats): mldoc `spaces`/`ws` skip `{' ','\t','\x1a','\f'}` (`parsers.ml:8`; `is_tab_or_space` is aliased to `is_space`) at every `between_eols`-wrapped opener + list indent/marker-sep, heading post-marker = `whitespace_chars` (FF yes SUB NO), fence CLOSERS = OCaml `String.trim` set (FF yes SUB no), list continuation = PEEK-not-consume (folded SUB stays in content), plus the propdrawer body-key rule (tab is a legal key byte) — while lsdoc gated on space/tab `leading_ws` or Rust-trim. Spec-check round added 6 sites + re-bucketed 2 probes + corrected 3 stale audit-table rows (RESULTS + md HTML comments = no divergence, both sides directive/raw_html). Acceptance: 29 probes (`harness/d39-transcription-probe.json`) + 11 (`harness/d40x-probe.json`) all flipped, 8 guards stayed OK, my 20 fresh adversarial probes (`harness/d40-verify-my-probe.json`, mixed SUB+FF runs, sites×bytes outside both files) all match. **Org EXTENDED-vocab fuzz floor → 0/0 (seeds 99/31337/271828)**; md extended floor 65 = unchanged D39 inline residue. Fix = shared `mldoc_is_space`/`mldoc_trim_spaces*`/`ocaml_trim*`/`mldoc_heading_boundary` helper family in `block_common.rs`, routed per-site with each site's EXACT set | **FIXED** | `6d91a7f` |
| D41 | md FRONT MATTER: at ABSOLUTE input start only, `---`+eol then `end_string "---"` (unclosed → normal parse; closer's line remainder re-enters the document); body `many1(key: value)` with consume:All — a non-kv line makes the WHOLE body yield ZERO directives while still consumed; key may contain spaces, `:` sep + MSPACE, raw value. lsdoc: root-only prefix parse in `parse()` itself (structurally unreachable from quote/list reparses), spans offset, scan_work-charged. Pins: fm1-fm10 + r6-r9 + m1-m6 in `notes/d41-d42-oracle-pins.md` | **FIXED** | `5f036e4` |
| D42 | md footnote-def rules (shared `footnote.ml` `footnote_definition`): name bans MSPACE; body = many1 of [MSPACE-skip + first byte ∉ {-,*,#,[,eol} + ≥1 more byte] (so ≥2 bytes/line, 1-byte/empty/`#`-led bodies → paragraph), MULTI-LINE fold joined by \n (per-line leading MSPACE dropped), wrapper consumes trailing eol RUN (D42b — the org side already did; md sites lacked it, found by MY verification probe, pre-existing via stash-check); BOTH md dispatch sites (top-level + dash-bullet title-lookahead split) share one folding routine. Pins fd1-fd10 + r1-r5 + e1-e7 + m7-m12 | **FIXED** | `5f036e4` |
| D43 | md inline backslash/backtick residue (= the ENTIRE extended-fuzz md floor ~65; the D39 leftover) — TWO pinned 1.5.7-ARTIFACT mechanisms (checkout ~1.5.9 does NOT produce them; oracle wins, same category as D19/D30): (A) SYNTHETIC triple-marker emphasis (`***…***`/`___…___`) applies ONE backslash-consumption layer to the plain body child (`***\`***` → Bold[plain "`"]; `\\`+bt → `\`+bt; guards: all non-synthetic markers/depths already match via markdown_plain_text); (B) md link-label first-stage scanner: a LONE backtick whose md_code fails is Plain("`") — lsdoc manufactures a Code node there (`[\\`](u)`: mldoc label plain "\`", lsdoc code "\"); the existing failed-reparse one-layer unescape explains the rest. Characterized by 31 isolated-oracle probes (`harness/d43-probe.json`, 9 DIFF / 22 guards; full pins `notes/d43-oracle-pins.md`); transcription audit `notes/inline-residue-transcription.md`. TRACED CAUSE of (B): `try_code_span` was invoked at offset 0 of every label plain chunk without checking the byte is a backtick, while `lexer::code_span` assumes caller-on-backtick — one guard line fixes it; (A) = the synthetic path now runs the same is_ascii_punctuation one-layer unescape as markdown_plain_text, spans via make_plain + span_map. Result: **extended-vocab fuzz floor 0/0 BOTH formats, 4 seeds** | **FIXED** | `818afb4` |
| D44 | UMBRELLA (Martin-requested enumerations 2a+2b, Jul 3): construct-SEAM cross-product (247,584 cases: all line-vocab pairs+triples both formats + CRLF pass) + small-string exhaustion (542,904 cases: len 1-5 over 12-byte structural alphabets) → **1,088 isolated-CONFIRMED classes ≈ ~10 MECHANISMS** (reduction: `notes/d44-mechanism-reduction.md`; findings `harness/enum-{seams,small}-findings.json`; enumerators `harness/enum-{seams,small}.mjs` + `lib/enum-runner.mjs`). Top mechanisms: md `\|-\|` table separator/header semantics (~727 classes); `\begin{x}..\end{x}` TAIL dispatch (~30 classes, EVERY following construct, both formats); stray-`:END:` drawer formation (~111 classes, md drawer + org example twins); md `---`+def-list interaction (~41); org directive-after-empty-headline (~39); md `>`-quote children w/ following construct (~52); md `>>` prefixes (~22); md `<!--`/`-->` Comment shapes (~17 — the D39 "refuted" md-comment prediction was INPUT-SPECIFIC, bodyless `<!--\n-->` IS mldoc Comment); md `# >*` heading-inline (~6, 165 cases); org list-FF residue + properties-after-blank + assorted singletons. Triage COMPLETE (Jul 3 evening): transcription audit `notes/d44-transcription.md` (all 10 mechanisms, mldoc+lsdoc citations) + oracle confirmation `harness/d44-probe.json` (61 probes: **48 REAL / 13 guards**, full pins `notes/d44-oracle-pins.md`). Audit correction: the table mechanism is NARROWER than transcribed (standalone `|-|` + header-then-separator MATCH; only separator-then-nontable + double-separator diverge). Fix plan = 8 grouped rounds (A table core + quote-table children; B latex-env tail both formats; C drawer/property grouping incl. stray-`:END:` + properties-after-blank + empty-PROPERTIES fold; D heading title-lookahead md+org; E md def-lists incl. HR-term + trailing-ws; F md `>>` quote prefixes; G md comments; H org list-FF sibling nesting). ALL 8 ROUNDS FIXED (Jul 3): A tables `4a2a2e0` (+quote-path TBLFM round-2), B latex-tail `22fac3c`, C drawer/property `707fee6`, D heading-lookahead `3f2d979` (+hiccup round-2), E def-lists `2f14838`, F+G quotes+comments `b4a5d91` (+org-twin round-2), H list sibling-across-`two_eols` BOTH formats `a235850` (boundary-aware `nest_items_with_boundaries`; global `nest_items` untouched). Final acceptance: d44-probe 61/61 + ALL per-round extra/adversarial/verify batches green (vdiff_iso), full gate 1363/1363, fuzz seeds 99/31337/271828 both formats 0/0, cargo suites green; full enum re-runs post-fix (see below/notes). Regression material: `harness/d44*-probe.json` + `harness/d44*-verify-my.json`. POST-FIX full enum re-runs (Jul 3 late): seams 247,584 → **4** confirmed classes (was 1,044), small 542,904 → **7** (was 44), clearindents2 427,814 → **0**; residue filed as D45 | **FIXED** | `4a2a2e0`..`a235850` |
| D45 | ENUM RESIDUE (post-D44 re-run, Jul 3): **11 isolated-confirmed classes ≈ ~5 mechanisms**, all md; 17 pinned reps in `harness/d45-residual-probe.json` (ALL vdiff_iso-REAL), findings `harness/enum-{seams,small}-findings.json`. Mechanisms: (1) HR-as-def-list-term OUTSIDE plain top-level — inside `>`-quote reparse (`> q\n---\n: def x`, `***` twin) and after empty heading (`## \n---\n: def x`), + latex-env-vs-def-list in quote (`> q\n\begin{x}\n: def x`); (2) empty-heading + md-comment lookahead (`## \n<!--\n-->`: mldoc heading+para+comment, lsdoc heading+comment — heading title-lookahead eats a line); (3) md inline emphasis-with-backslash family (`*\*\`, `-*\*\`, `*\*#\`, leading-`\n` variants: mldoc Italic emphasis containing `\`, lsdoc plain — D43-adjacent, the try_code_span-era residue at the emphasis layer); (4) `>>` quote + blank + following construct (`>>\n\n*`: content grouping across the blank); (5) NESTED `>>`-quote recursion (`>>>>`, `>> >>`, `\n>>>>`: mldoc quote(quote(para(break))), lsdoc single quote w/ literal `>>` text — Round F fixed only the empty-first-line branch, not recursive quote nesting). FIXED in two rounds: **block `e86d9a1`** (mid-para HR interrupt-and-emit vs fresh-position def-list precedence in quote content; heading ws-para decided by the raw title lookahead, md comments excluded from the ws-drop; empty-`>`-line absorbs ONE following blank incl. CRLF; lines_while virtual trailing `\n` → `>>>>` EOF nests) + **inline `3078a93`** (the 1.5.7 emphasis-backslash early-close artifact: `\<pattern>` at a choice boundary + valid follower + input ending in a lone odd terminal backslash ⇒ early close, both md+org scanners; 1,432 oracle pins incl. a 1235-case enumeration `harness/d45-emph-enum.json`) | **FIXED** | `e86d9a1`+`3078a93` |
| D46 | **REAL-GRAPH divergences (Martin's graph-check run on his actual Logseq graph, Jul 3)** — 4 findings → 3 mechanisms, all md, pins `harness/d46-realgraph-probe.json` (g1-g4) + `harness/d46-pins-probe.json` (40 probes: 20 real / 20 guards; full outputs `subagent-tasks/notes/d46-vdiff-full.txt`): (A) dash-bullet title lookahead is a PARTIAL replica of heading0.ml `title_aux_p` — Drawer/Hr-subset/Table/Latex_env/math/raw-html/Footnote missing on the `- ` path while the `#` path has the full `md_heading_split_opener` (the `- :LOGBOOK:\n  CLOCK:…\n  :END:` shape = bullet + drawer("logbook") in mldoc; also `- :PROPERTIES:` → properties; marker preserved on split, a14); (B) task-marker boundary = space OR END-OF-INPUT (heading0.ml peek_char None ⇒ marker): md `- DONE`⟨EOF⟩ must get marker (lsdoc requires trailing space), org has the OPPOSITE bug (`* DONE\n` gets a marker in lsdoc; mldoc rejects before eol); (C) md table `separated_line` (table.ml:30-36) = spaces `\|` take_while1{-,+,\|,sp,:} eol — NO closing-pipe requirement, all-space run qualifies (`\t  \| ` starts a header:null table; lsdoc demands ends-with-`\|`). Spec `subagent-tasks/d46-realgraph-spec.md` + REV 2 (spec-check FAILED usefully: additive-not-wholesale, split_markers-before-lookahead, ci/trim `:end:` incl. EOF, tab-not-first separator byte, md_table_line gate; 9 new predictions oracle-confirmed in `harness/d46-speccheck-extra.json`). Verification: pins 40/40 + g1-g4 + extra 12/12 + adversarial 12/12 + my fresh 18/18 (`harness/d46-verify-my.json`), full gate, fuzz 3 seeds × both formats 0/0, cargo green | **FIXED** | `272420e` |
| D47 | **Link metadata `{…}` lone-`\r` bound (both formats)** — mldoc `metadata` (inline.ml:563-566 via `between` :154-167) stops content at `}`/`\r`/`\n`; lsdoc scanned LF-only (pre-existing `find_sub_line` bug, carried into the b6c9ad9 ByteBeforeLfScan owners), so a `}` past a lone `\r` was wrongly accepted (`[a](u){x\ry}`, `[[u][l]]{x\ry}`, `![i](data:png){x\ry}`). Found by coordinator fresh probes during the audit-2 F1-F4 verification. Fix: both `read_metadata` owners switched to `ByteBeforeEolScan` (CR/LF stop). Pins: `harness/d47-metadata-cr-probe.json` (2) + `harness/d47-pins-probe.json` (12, incl. `{}` empty + CRLF + tag/emphasis contexts); expected outputs `subagent-tasks/notes/d47-pins-vdiff.txt` | **FIXED** | audit2-r2 |
| D48 | **Dollar-delimited LaTeX directly inside ordinary Markdown emphasis** — lsdoc intentionally preserves each valid `$...$` / `$$...$$` fragment as an opaque `Latex` child instead of applying mldoc 1.5.9's restricted nested grammar. Scope includes ordinary italic/bold/strike/highlight containers, their grammar-bounded recursive combinations, emphasis inside link labels, and emphasis inside script bodies. It excludes Org, synthetic `***...***` / `___...___`, mapped/spanless phase-1 children (including raw-CR bodies), backslash-delimited math, direct link-label math without an immediate emphasis parent, and every top-level-invalid dollar shape. Accepted math suppresses syntax and refs overlapped by its exact source span. A root-owned direct index computes top-level-equivalent dollar hits once in O(n); nested sites perform contained lookups without rescanning. Differential acceptance is not a blanket ID exemption: the `md-nested-dollar-latex` mask-and-reparse classifier proves the complete isolated delta, while deterministic cases also require an exact registry entry. Consumer request: [Tine #460](https://github.com/martinkoutecky/tine/issues/460). | **INTENTIONAL** | `fix/nested-emphasis-latex-460` |
| D49 | **Bare-CR (`\r` not followed by `\n`) ownership family (both formats)** — mldoc has `eol = "\n" \| "\r\n"` (parsers.ml:48) but `is_eol` (and so `eols`, `optional_line`, `between_eols`, `take_till is_eol`) also matches a bare CR; a CR therefore ENDS a `take_till is_eol` value yet is NOT consumed by a following `eol`. Consequences transcribed into v2: (1) `markdown_property.ml` (`take_till is_eol <* (eol \| end_of_input)`): a property line ended by a bare CR fails parse1 — the old `rejected_markdown_property_tail_at` mis-owned it and `parse_format` panicked on `"- s::\r"` / `"- tags:: x\rid:: ::}}"` / `"s::\r"` (Tine og wasm trap, `page_header_json`); a CR-ended `#+BEGIN_::` line still parses as drawer.ml `parse2` (`many1 (parse1 <\|> parse2)`, no BEGIN_ exclusion unlike `Directive.parse`), so `property_or_drawer_at` / `fold_markdown_property_group` now fall through to the directive line instead of refusing. (2) `drawer_parse = p <* optional eol` / `p' = … <* optional eol`: a bare CR after `:END:` is NOT part of the drawer (it stays in the stream as a paragraph break; was absorbed into the drawer span+stream). (3) parse2 `between_eols` swallows the blank run (CR included) only when parse2 is the LAST item or the NEXT one; after a parse1 item the run is left (the old `has_parse2` ANY-item rule also wrongly absorbed plain LF blank lines: `"#+BEGIN_:\nc:: d\n\n"`, pre-existing, non-CR). (4) Regular lists: a bare CR after a content line fails the item (`regular_list_emit_floor`); org-verbatim blank-run absorption no longer excludes CR; quote/callout line content keeps a bare CR as text (`Eol::Lf\|CrLf` only is stripped). (5) **Pre-existing non-CR stack overflow (abort, uncatchable)**: `"#+BEGIN_QUOTE\n#+BEGIN_::\n#+END_QUOTE"` (and `"> #+BEGIN_::"`) — block-content context has no property parser so the `#+BEGIN_::` line is paragraph text, but the suppressed-property span recursed without progress; fixed in `markdown_suppressed_property_span_blocks`. Found by the new `harness/sweep.mjs` (exhaustive/random/line-vocabulary generator over the task alphabet, isolated fresh-process oracle, minimizer). Pins: `harness/bare-cr-probe.json` (205, vdiff_iso, all match) + corpus category `barecr` (`corpus.blocks.json` md, `corpus.org.json` org) + `bare_cr_*` unit tests in `src/v2/block.rs`. | **FIXED** | bare-cr-ownership |
| D50 | **Open, NOT CR-related, none panics (found by the D49 sweep; all pre-exist on v0.5.7 — verified against a clean `origin/master` build)** — (a) md definition-list `TERM\n: def` where TERM is odd: ``` `` ```` ``` ``\n: ef`, `#+BEGIN_\n: k:`/`: sv`/`: -a`, `> _::\n: b\|`, `>:\nC\n: ex` (mldoc builds a list item with `name`, lsdoc a paragraph); (b) org `>`-quote followed by a `#+BEGIN_`-ish/directive line: `>q\n#+BEGIN_:`, `>>\n#+begin_:`, `>:\n}\n#+BEGIN_:`, `>#+BEGIN_:\n#+a:` (quote body split differs); (c) md `"- \n$$"` (also `\r`, `\r\n`): empty bullet with trailing space then unterminated `$$` — lsdoc drops the leading plain `" "`; (d) tab in a table separator, md+org: `"\|-\t\n"`, `">\|-\t"`. `"*$}$*"` is D48 (intentional), not an open item. | **OPEN** | bare-cr-ownership sweep |
| D51 | **Open, found by the property-reference gate (`harness/propgate.mjs`, v0.5.12); each pre-exists in the document and inline parses, so a fix changes existing callers** — (a) md escapes inside a reference (`#a\_b`, `[[a\_b]]`, `#[[a\_b]]`): mldoc applies `Type_op.md_unescaped` only in `Mldoc_parser.parse` (the document AST; not `parseInlineJson`, not `getReferences`, not the drawer's references), so a reference keeps `a\_b`; lsdoc's Markdown resolver unescapes while parsing, in every entry point. (b) org `![x](u)`: mldoc's Org inline dispatch `'!' -> markdown_image config` (`inline.ml`) reads a Link; lsdoc's Org resolver keeps `!` as plain. (c) md `[**[[a]]**](u)`: mldoc `markdown_link` re-reads a label's Plains with emphasis/latex/entity/code/sub/superscript only, so the emphasis keeps `[[a]]` as Plain; lsdoc resolves it as a page ref | **OPEN** | — |
| D52 | **Raw HTML at the start of a line is inline HTML unless the line holds nothing else (both formats)** — mldoc's block reader takes any `Raw_html.parse` match at a block start as a `Raw_html` block and parses the rest of the line as the next block, so `- <mark>x</mark> rest` splits the title into a Raw_html block plus a paragraph `rest`, while `- a <mark>x</mark> rest` keeps an inline HTML title ([logseq/mldoc#100](https://github.com/logseq/mldoc/issues/100)). Where the element opens a line or a title, lsdoc keeps the block only when the rest of the line is HTML; otherwise the line is read by the inline parser exactly as mid-line. HTML after another block on the same line keeps mldoc's split. Rule and interpretations in the D52 section below. Classifier `line-start-inline-html` (mask-and-reparse proof); deterministic corpus rows also need an exact registry entry. | **INTENTIONAL** | `fix/line-start-html-inline` |

**UNCLASSIFIED FLOOR = 0 (original exact floor established Jul 2 2026):** after D19–D32,
`node fuzz.mjs 40000 <seed>` (+` org`) was **0/0 (blocks AND refs)** on every tested seed
(99, 7, 42, 12345, 31337, 271828, 2718, 555555 × both formats). D48 may now produce separately
reported, semantically proved intentional hits in Markdown. Any unclassified mismatch on any seed is
still a REGRESSION or a NEW divergence — file a D-entry, never ratchet the floor.

**EXTENDED-VOCABULARY UNCLASSIFIED FLOOR = 0 (original exact floor established Jul 3 2026):**
after D40–D43, the EXTENDED token vocabulary (frame/ws/`\f` tokens added in `1cd4927`) was also
0/0 on both formats (seeds 99, 31337, 271828, 7). The zero-unclassified invariant still covers the
extended vocabulary; classified D48 hits are reported separately and every other nonzero result is
a regression or new D-entry.

D16 surfaced during Phase B verification (pre-existing — fuzz floors held exactly across the perf-only
change); fix belongs to the `<`-family construct port (inline-restructure-SPEC Phase C4).

D14–D15 were surfaced by the **lsdoc-vs-mldoc structural audit** (`subagent-tasks/notes/lsdoc-vs-mldoc-audit.md`,
Jul 1) — behavioral drifts confirmed vs the isolated oracle (D14 verified; D15 codex-probed). D13 was fixed by
the C2 links port, together with D17/D18 from `subagent-tasks/constructs/links-spec.md` rev 2. That
report also lists structural UNIFICATION opportunities (raw-html one-parser, hiccup quote-parity port,
list/display-math/bracket-scan dedup) — those are refactors awaiting Martin's approval, not divergences.

D10–D12 were fixed by routing block and inline raw-HTML dispatch through one source-faithful
`Raw_html.parse` port. D3/D4 were RE-AUDITED faithful vs source.
Verify any divergence probe with `node harness/vdiff_iso.mjs` (ISOLATED — mldoc leaks batched state).
The prose entries below are the original diagnoses (D1–D9 now fixed; their commits have the exact ports).

Status legend: `OPEN` = diagnosed, not yet fixed. Each has a root cause in real code and a fix
direction; none is blocked on understanding.

---

## D1 — a TRAILING bare `>` is absorbed into the quote instead of split off

**Trigger:** a `>`-blockquote whose LAST line is a bare `>` (or `> ` with only trailing space),
with nothing after it. **Both formats.**

```
input:  "> a\n>"            (also "> a\n> ")
mldoc:  Quote[ Para["a", break] ] , Para[">"]        ← the trailing `>` is a SEPARATE paragraph
lsdoc:  Quote[ Para["a", break, break] ]             ← the trailing `>` absorbed as an extra break
```

**Precise scope (verified):** ONLY the *trailing* position diverges. A *middle* `>`-blank
(`"> a\n>\n> b"`) is **byte-exact** (both keep it inside the quote). So it is specifically "a bare
`>` that is the last line of the run."

**Root cause:** `quote_line_content_slice(">")` (org) / `md_quote_cont_slice(">")` returns
`Some("")` — a bare-`>` line is treated as an empty-content *continuation* of the quote (lazy),
contributing an extra `break`. mldoc instead ends the quote at a trailing bare `>` and re-emits
that `>` as its own paragraph. The lazy-continuation predicate doesn't distinguish a *trailing*
bare `>` (nothing meaningful follows) from a *mid-run* one.

**Reachability:** a quote a user ends with a stray `>` line. Unusual but not adversarial-only.

**Fix direction:** in the quote close / prefix-consume, a bare-`>` line that turns out to be the
LAST line of the run must terminate the run and emit the `>` as a paragraph, rather than absorb it
(needs the "is anything meaningful after this?" distinction). MEDIUM (touches the close boundary).

Status: **OPEN.**

---

## D2 — a def-list preceded by a paragraph line drops the paragraph's trailing break (MD, block content)

**Trigger:** a def-list (`term` / `: definition`) **preceded by a paragraph line**, **inside block
content** (a `>`-quote or a `#+BEGIN_X` callout), in **Markdown**.

```
input:  "> intro\n> term\n> : def\n"    (also the callout form "#+BEGIN_QUOTE\nintro\nterm\n: def\n#+END_QUOTE")
mldoc:  Quote[ Para["intro", break] , List[<def-item>] ]     ← keeps the "intro" para's trailing break
lsdoc:  Quote[ Para["intro"]        , List[<def-item>] ]     ← drops it
```

**Precise scope (verified):** **MD-only** — the identical ORG input (`"> intro\n> term\n> : def"`
org) is **byte-exact**. And it needs the preceding paragraph + block content: the top-level form
(`"term\n: def"`) and the bare-in-quote form (`"> term\n> : def"`, no preceding para) are both
byte-exact. So the trigger is narrow: MD + block content + def-list-after-a-paragraph.

**Root cause:** MD's def-list step (step 11d) does `flush_para(trim = in_block_content)` before
`build_def_list`; in block content that trims the preceding paragraph's trailing `break`. mldoc
keeps it (the def-list *term* is pulled from the running paragraph, so the break is internal to
it). Org's def-list path does not trim here, which is why org matches. So this is an MD-vs-org
inconsistency in the `flush_para` trim policy at the def-list seam.

**Reachability:** a def-list written right under a paragraph inside a quote/callout, in a `.md`
graph. Plausible in real notes.

**Fix direction:** MD's step-11d should not trim the preceding paragraph's break when the def-list
term comes from a running paragraph in block content (match org's non-trimming behavior at this
seam). SMALL–MEDIUM, localized to the md def-list path; verify it doesn't disturb the other
`between_eols` cases. Status: **OPEN.**

---

## D3 — a `[:` opener INSIDE a hiccup string is ignored (→ hiccup) instead of counted (→ paragraph)

**Trigger:** a block or inline hiccup with a `[:` **inside a `"…"` string**. **Both formats.**

```
input:  "[:a \"[:x\" ]"
mldoc:  Para["[:a \"[:x\" ]"]        ← counts the inner `[:` → unbalanced → NOT a hiccup → paragraph
lsdoc:  Hiccup(v="[:a \"[:x\" ]")    ← treats the string as fully opaque → balanced → hiccup
```

**Precise scope (verified):** specifically a `[:` *opener* inside a string. A `]` inside a string
(`"[:a \"]\" x]"`) is **byte-exact** (both correctly treat the string as opaque *for `]`*). So the
one difference is whether a `[:` inside a string increments hiccup depth.

**Root cause:** lsdoc's hiccup bracket-matcher (`inline.rs::build_hiccup_close`, and formerly the
now-removed `parse_hiccup`) skips a `"…"` string **entirely** — opaque for both `[:` and `]`.
mldoc's matcher treats a string as opaque **only for `]`**, still counting a `[:` inside it. So a
`[:` in a string: lsdoc ignores it (stays balanced), mldoc counts it (goes unbalanced → paragraph.)
The scanner is **shared**, so this affects both the block-hiccup path (via Phase B's precompute)
and the inline-hiccup path identically.

**Reachability:** a hiccup literally containing `[:` inside a quoted string. Very unusual.

**Fix direction:** in `build_hiccup_close`'s string-skip, keep skipping for `]` but still scan for
`[:` (count openers inside strings). SMALL, localized to `inline.rs`; re-run the block + inline
hiccup gates and confirm the fuzz floors improve. Status: **OPEN.**

---

## D4 — a `\r\n` inside a DOUBLE-backtick code span is kept raw instead of normalized

**Trigger:** a double-backtick code span (``` ``…`` ```) that spans a `\r\n` line ending. **MD.**

```
input:  "``a\r\nb``"
mldoc:  Code(text="a\n\nb")   ← normalizes the CRLF inside the code content
lsdoc:  Code(text="a\r\nb")   ← keeps the raw CRLF
```

**Root cause:** `inline.rs::code_span` extracts the code content as a raw byte-slice; mldoc
normalizes `\r\n`→`\n\n` (line-ending normalization) inside double-code content. Purely a
content-extraction quirk in `code_span` — **pre-existing** (verified byte-identical on `bb35b6e`,
before the Phase-D lazy-code-span refactor, which reuses `code_span` verbatim).

**Reachability:** a CRLF file with a multi-line double-backtick code span. Uncommon (most graphs
are LF; single-backtick code stops at the newline so it's double-code-only).

**Status: FIXED — commit `c26b8ca`.** The real scope was BROADER than "double-code": mldoc
normalizes `\r`→`\n` (1:1) during INLINE parsing, so it also hits emphasis / link-label /
sub-superscript content (breaks-off reparse contexts), not just code. Fix = normalize `\r`→`\n`
at `parse_ctx` entry when `!ctx.breaks` (resolver.rs + org_resolver.rs) + on code-span text in
`try_code_span`. NOT global (block-level raw slices keep `\r` — that's what D5/D6 expose). Span-safe.

---

## D5 — a multi-line `$$…$$` is inline latex, not a `displayed_math` block

**Trigger:** `$$…$$` whose content spans a newline. **MD.** (Single-line `$$ab$$` is byte-exact.)

```
input:  "$$a\nb$$"            (or the block form "$$\na\nb\n$$")
mldoc:  displayed_math{text:"a\nb"}                          ← a BLOCK, content raw
lsdoc:  paragraph[ plain "$$a", break, plain "b$$" ]         ← unrecognized → paragraph text
```

**Root cause:** lsdoc has no block-level multi-line `$$…$$` recognizer; inline `$…$`/`$$…$$` is
single-line, so a newline inside breaks it and it falls to paragraph. mldoc recognizes a
display-math BLOCK spanning lines. **Reachable** (a Logseq block body is multi-line; display math
across lines is normal). **Fix direction:** add a multi-line `$$…$$` display-math block recognizer
in the block phase — MUST stay single-pass O(n) (scan to the closing `$$` with a monotone cursor,
no per-line rescan) and add NO cap. Status: **OPEN.**

## D6 — multi-line inline HTML is `inline_html` in a paragraph, not a `raw_html` block

**Trigger:** an HTML tag whose content spans a newline (`<kbd>a\nb</kbd>`, `<div>a\nb</div>`).
**MD.** (Single-line `<kbd>ab</kbd>` is byte-exact — also inline there, but that matches.)

```
input:  "<div>a\nb</div>"
mldoc:  raw_html{text:"<div>a\nb</div>"}                     ← a BLOCK
lsdoc:  paragraph[ inline_html "<div>a\nb</div>" ]           ← inline in a paragraph
```

**Root cause:** lsdoc recognizes inline HTML but not a multi-line `raw_html` BLOCK. mldoc promotes
multi-line HTML to a block. **Reachable** (multi-line HTML in a block body). **Fix direction:**
block-level multi-line HTML recognizer — single-pass O(n), no cap. Status: **OPEN.**

## D7 — an org `[[url][label]]` link with a newline in the label isn't recognized

**Trigger:** org bracket link whose label spans a newline. **ORG.**

```
input:  "[[http://x][a\nb]]"
mldoc:  link{ url:http://x, label:[plain "a\nb"] }           ← recognized; label CR→LF normalized
lsdoc:  plain "[[", bare-url(http://x), plain "][a", break, plain "b]]"   ← not recognized
```

**Root cause:** lsdoc's org `[[url][label]]` recognizer requires the whole link on one line; a
newline in the label breaks it. mldoc allows a multi-line label. **Reachability:** uncommon (org,
multi-line link label). **Fix direction:** allow a newline inside the org link label scan — stay
O(n) (no per-link rescan), no cap; once recognized the label reparse already normalizes CR (D4).
Status: **OPEN.**

## D8 — an org `^{…}` / `_{…}` script with a newline in the body isn't recognized

**Trigger:** org sub/superscript `^{…}`/`_{…}` whose body spans a newline. **ORG.**

```
input:  "a^{b\nc}"
mldoc:  plain "a", superscript[plain "{b\nc}"]               ← recognized; body CR→LF normalized
lsdoc:  plain "a^{b", break, plain "c}"                      ← not recognized
```

**Root cause:** lsdoc's org `^{…}`/`_{…}` recognizer is single-line. mldoc allows a newline in the
braced body. **Reachability:** rare (org, multi-line script body). **Fix direction:** allow a
newline inside the braced-script scan — O(n), no cap. Status: **OPEN.**

## D33 (originally mis-filed as a second "D9") — a case-mismatched raw-HTML close keeps its source case instead of the opener's

**Trigger:** raw HTML where the matching `</tag>` differs in ASCII case from the opener. **MD + ORG.**

```
input:  "<DIV>a</div><div>b</DIV>"
mldoc:  raw_html "<DIV>a</DIV>", raw_html "<div>b</div>"    ← close REWRITTEN to the opener's case
lsdoc:  raw_html "<DIV>a</div>", raw_html "<div>b</DIV>"    ← close kept verbatim from source
```

**Root cause:** mldoc's `Raw_html.parse` matches the close case-insensitively but RECONSTRUCTS the
consumed text with the opener's tag token, so the emitted close is case-normalized to the opener.
lsdoc matches case-insensitively too (extent identical — block boundaries match) but copies the
source bytes verbatim. Found by an adversarial probe during the Jul 2026 raw-html index
verification (`harness/rawhtml-fix-my-probe.json` p03/p04/p13); pre-existing, NOT introduced by
the index rewrite (unmodified-HEAD output identical). **Reachability:** rare (mixed-case HTML tag
pairs). **Status: FIXED — commit `cf3d2be`.** The real scope was BROADER than first filed: the
normalization also applies to INTERMEDIATE closes at nesting level > 0 (`<b>a<b>c</B>d</B>` →
`<b>a<b>c</b>d</b>`) and to `inline_html` (same `Raw_html.parse`), and a `</tag>` inside the
opener's own attribute region counts as the first consumed close (mldoc's `end_string_2` scans
from right after the tag token). The `/>` self-close fallback and the special forms stay
byte-exact. Fix = one charged ci scan per captured extent at text-build time (spans untouched);
spec + full diagnosis in `subagent-tasks/d33-case-normalized-close-spec.md` and
`subagent-tasks/notes/d33-d34-diagnosis.md`.

---

## D52 — raw HTML at a line start is inline HTML unless the line holds nothing else (INTENTIONAL)

**Trigger:** a known HTML element (any `Raw_html.parse` match: a tag pair, a self-closed tag,
`<!-- -->`, `<?…?>`, `<![CDATA[…]]>`, `<!…>`) that opens a line or a title where mldoc's block
reader is about to take a raw HTML block, followed on the same line by anything that is not HTML.
Both formats.

```
input:  "- <mark>x</mark> rest"
mldoc:  heading{title:[]}, raw_html "<mark>x</mark>", paragraph " rest"
lsdoc:  heading{title:[inline_html "<mark>x</mark>", plain " rest"]}   ← the mid-line reading
```

**Reason:** mldoc `block0.ml` dispatches `'<' -> Raw_html.parse` at every block start (the heading
title lookahead in `heading0.ml` lets the block reader see the title first), so a tag that happens
to open a line splits the line, while the same tag after one character stays inline. Upstream:
[logseq/mldoc#100](https://github.com/logseq/mldoc/issues/100). No upstream patch is carried.

**Rule.** Where an HTML element opens a line or a title, lsdoc first matches it exactly as mldoc
does (including the `peek_string 10` gate) and then checks the rest of its line. "Opens a line"
means the first element of a physical line after leading mldoc spaces: the first line or a later
one, inside `>`-quotes and `#+BEGIN` bodies too. "Opens a title" means the first element of the
title of a heading or bullet that itself opens a line, after the marker, a TODO marker and a
priority. The check:

- the rest may hold only mldoc spaces (space, tab, `\x0c`, `\x1a`) and further `Raw_html.parse`
  matches (a second tag, a comment, `<?…?>`, CDATA, `<!…>` all count as HTML); trailing spaces are
  allowed;
- the further elements are matched without the `peek_string 10` gate, so `- <b>a</b> <i>b</i>`
  at end of input stays a line of only HTML, as before;
- an element that runs past the end of its line ends the check and keeps the block, so multi-line
  HTML stays a raw-HTML block (D6 territory is unchanged);
- if the rest holds anything else, the element is not a block: the line goes to the paragraph
  (or title) inline parser, which yields exactly mldoc's mid-line tree, spans included.

Within a line's run of elements (`<b>a</b><i>b</i> rest`), the first element's verdict decides the
whole line. An element reached after another block on the same line keeps mldoc's reading: after
displayed math, a LaTeX environment, a property-drawer closer, Hiccup, multi-line HTML that closes
mid-line, or inside a heading found in such a same-line suffix. So `$$x$$ <b>a</b> rest` is
displayed math, a raw-HTML block and a paragraph, as in mldoc, and `$$x$$ <mark>x</mark># h` keeps
its heading.

The line `<b>a</b>` alone, `<b>a</b>  `, `<b>a</b><i>b</i>`, `<!-- c --> <b>a</b>` and
`<div>\nx</div>tail` keep their mldoc block trees, and so does every same-line tail above. Tags in the middle of a word and every other
inline position are unchanged. Hiccup (`[:div]`) placement is out of scope and unchanged.

**Cost:** one extra pass over the rest of the line per accepted opener, memoized per line, on a
separate cursor lane of the per-tag index, so the reader's own advance-only cursors and closer-miss
memos are untouched; the complexity gate carries `line_start_html_*` families (md + org). A tail
after another block costs what it cost before D52.

**Harness:** `harness/lib/intentional-divergence.mjs` classifier `line-start-inline-html`. It
accepts a mismatch only if every lsdoc raw-HTML block pairs with an mldoc one, every remaining mldoc
raw-HTML block maps to a lsdoc inline-HTML candidate with text after it on its line, each candidate
parses standalone to inline HTML, and masking the candidates makes mldoc and lsdoc agree. Pins:
`tests/line_start_html.rs`, corpus categories `line-start-html` / `line-start-html-guard`,
`harness/line-start-html-probe.json`.

---

## Not on this list (for contrast)
These are **sanctioned**, not divergences to fix — see the O(n) audit spec's E1/E2:
- **`refs.rs` sort/dedup** — O(R log R), the one deliberate super-linear place (canonical ref order).
- **`GT_FALLBACK_NEST_CAP`** — the bounded §3 `>`-quote-fallback guard; a `[64,~1000]` parity gap on
  adversarial construct-in-`>`-quote nesting that needs ~quadratic input for linear depth (never in
  real content; mldoc stack-overflows there too).
