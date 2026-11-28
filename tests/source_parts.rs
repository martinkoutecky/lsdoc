//! The side table of source parts (`lsdoc::parse_with_source_parts`): head parts, list-item
//! checkboxes, planning stamps, delimited-literal parts and the containers whose children
//! keep input coordinates. Every assertion runs on the unstripped public parse, in the
//! coordinates of the input given to the parser.

use lsdoc::ast::{Block, HeadParts, Inline, ListItem, LiteralParts, SourceParts, Span};
use lsdoc::{LineBreak, LineBreakKind};

fn sp(a: usize, b: usize) -> Span {
    Span(a, b)
}

fn crlf(s: &str) -> String {
    s.replace('\n', "\r\n")
}

fn slice(input: &str, s: Span) -> &str {
    &input[s.0..s.1]
}

fn parse(input: &str, format: &str) -> (Vec<Block>, SourceParts) {
    let (blocks, parts) = lsdoc::parse_with_source_parts(input, format);
    assert_eq!(blocks, lsdoc::parse(input, format), "{input:?}: the blocks are parse()'s");
    (blocks, parts)
}

// ---- Node sizes: the parts are not in the nodes. ----

#[test]
fn node_sizes_are_masters() {
    // `master` (0b498d3) on x86_64: Block 144, ListItem 88, Inline 176 bytes.
    assert_eq!(std::mem::size_of::<Block>(), 144);
    assert_eq!(std::mem::size_of::<ListItem>(), 88);
    assert_eq!(std::mem::size_of::<Inline>(), 176);
}

// ---- Head parts. ----

/// The first root heading or bullet, with its head parts.
fn head_of(input: &str, format: &str) -> HeadParts {
    let (blocks, parts) = parse(input, format);
    let span = blocks
        .iter()
        .find_map(|b| match b {
            Block::Heading { span, .. } | Block::Bullet { span, .. } => *span,
            _ => None,
        })
        .unwrap_or_else(|| panic!("{input:?}: {blocks:?}"));
    *parts.head(span).unwrap_or_else(|| panic!("{input:?}: no head parts for {span:?}"))
}

fn head(
    prefix: Option<(usize, usize)>,
    marker: Option<(usize, usize)>,
    priority: Option<(usize, usize)>,
    title: (usize, usize),
) -> HeadParts {
    let span = |(a, b)| Span(a, b);
    HeadParts {
        heading_prefix: prefix.map(span),
        marker: marker.map(span),
        priority: priority.map(span),
        title: span(title),
    }
}

#[test]
fn markdown_head_parts() {
    // ATX heading: the hash run, then the title.
    assert_eq!(head_of("## Title", "md"), head(Some((0, 2)), None, None, (3, 8)));
    // A plain dash has no heading prefix; marker and priority are the tokens.
    let input = "  - DONE [#B] x\n";
    let h = head_of(input, "md");
    assert_eq!(h, head(None, Some((4, 8)), Some((9, 13)), (14, 15)));
    assert_eq!(slice(input, h.marker.unwrap()), "DONE");
    assert_eq!(slice(input, h.priority.unwrap()), "[#B]");
    // An ATX run after the dash is the heading prefix.
    assert_eq!(head_of("- ## T", "md"), head(Some((2, 4)), None, None, (5, 6)));
    // `- TODO` at EOF accepts the marker; with a terminator the marker needs a space.
    assert_eq!(head_of("- TODO", "md"), head(None, Some((2, 6)), None, (6, 6)));
    assert_eq!(head_of("- TODO\n", "md"), head(None, None, None, (2, 6)));
    // CRLF: the title stops before the terminator.
    assert_eq!(head_of("- TODO x\r\n", "md"), head(None, Some((2, 6)), None, (7, 8)));
}

#[test]
fn org_head_parts() {
    let h = head_of("** TODO x :tag:\n", "org");
    assert_eq!(h, head(Some((0, 2)), Some((3, 7)), None, (8, 15)));
    // Marker and priority accepted, then a link right after `]`: an empty title at the
    // boundary, and the rest of the line is a paragraph.
    let input = "* TODO [#A][[Page]] high-priority task\n";
    let (blocks, parts) = parse(input, "org");
    assert!(matches!(blocks[0], Block::Bullet { span: Some(Span(0, 11)), .. }), "{blocks:?}");
    assert_eq!(parts.head(sp(0, 11)), Some(&head(Some((0, 1)), Some((2, 6)), Some((7, 11)), (11, 11))));
    assert!(matches!(blocks[1], Block::Paragraph { .. }), "{blocks:?}");
    // A directive on the headline's line: empty title where the directive starts.
    let input = "* #+TITLE: x\n";
    let (blocks, _) = parse(input, "org");
    assert_eq!(head_of(input, "org"), head(Some((0, 1)), None, None, (2, 2)));
    assert!(matches!(blocks[1], Block::Directive { .. }), "{blocks:?}");
}

#[test]
fn an_empty_title_before_a_tail_sits_where_the_tail_starts() {
    // `-   ` then a line: the spaces start the paragraph, not the bullet.
    let (blocks, parts) = parse("-   \n]!\n", "md");
    assert!(matches!(blocks[0], Block::Bullet { span: Some(Span(0, 1)), .. }), "{blocks:?}");
    assert_eq!(parts.head(sp(0, 1)).unwrap().title, sp(1, 1));
}

#[test]
fn an_empty_bullet_before_a_fence_gains_no_title_bytes() {
    let input = "- \n```\nx\n```\n";
    let (blocks, parts) = parse(input, "md");
    let Block::Bullet { span: Some(span), .. } = blocks[0] else { panic!("{blocks:?}") };
    let h = parts.head(span).unwrap();
    assert_eq!(h.title.0, h.title.1, "{blocks:?}");
    assert!(span.0 <= h.title.0 && h.title.1 <= span.1);
}

#[test]
fn head_parts_after_front_matter_are_source_bytes() {
    let input = "---\ntitle: x\n---\n# h\n";
    assert_eq!(head_of(input, "md"), head(Some((17, 18)), None, None, (19, 20)));
}

#[test]
fn head_parts_only_at_the_root() {
    // A body parse turns headings into paragraphs: no head entries inside containers.
    for input in ["#+BEGIN_NOTE\n# h\n#+END_NOTE\n", "> # h\n"] {
        let (_, parts) = parse(input, "md");
        assert_eq!(parts.heads(), [], "{input:?}");
    }
}

// ---- Checkboxes. ----

/// Every list item reachable through lists and containers (not item content), with its
/// published checkbox.
fn checkboxes(input: &str, format: &str) -> Vec<(Option<bool>, Option<Span>)> {
    fn items(list: Span, level: &[ListItem], parts: &SourceParts, k: &mut usize, out: &mut Vec<(Option<bool>, Option<Span>)>) {
        for item in level {
            out.push((item.checkbox, parts.checkbox(list, *k)));
            *k += 1;
            items(list, &item.items, parts, k, out);
        }
    }
    fn walk(blocks: &[Block], parts: &SourceParts, out: &mut Vec<(Option<bool>, Option<Span>)>) {
        for block in blocks {
            match block {
                Block::List { items: it, span } => {
                    items(span.unwrap_or(Span(usize::MAX, usize::MAX)), it, parts, &mut 0, out)
                }
                Block::Quote { children, .. } | Block::Custom { children, .. } => walk(children, parts, out),
                _ => {}
            }
        }
    }
    let (blocks, parts) = parse(input, format);
    let mut out = Vec::new();
    walk(&blocks, &parts, &mut out);
    out
}

#[test]
fn checkbox_spans() {
    // Immediately followed by text.
    assert_eq!(checkboxes("+ [X]text", "md"), [(Some(true), Some(sp(2, 5)))]);
    // Nested and ordered items, each in its own line.
    let input = "* a\n  * [x] b\n  2. [ ] c\n";
    assert_eq!(
        checkboxes(input, "md"),
        [(None, None), (Some(true), Some(sp(8, 11))), (Some(false), Some(sp(19, 22)))]
    );
    let input = "- [ ] a\n+ [X] b\n";
    assert_eq!(
        checkboxes(input, "org"),
        [(Some(false), Some(sp(2, 5))), (Some(true), Some(sp(10, 13)))]
    );
    assert_eq!(checkboxes(&crlf(input), "org")[1], (Some(true), Some(sp(11, 14))));
    // A checkbox that leaves an empty body is no list item; a Markdown dash is a bullet
    // whose title holds the token.
    assert!(checkboxes("* [ ]", "md").is_empty());
    assert!(checkboxes("- [ ] x", "md").is_empty());
    assert_eq!(head_of("- [ ] x", "md").title, sp(2, 7));
}

#[test]
fn checkbox_spans_inside_bodies() {
    // Read byte for byte: exact.
    let input = "#+BEGIN_NOTE\n* [ ] a\n#+END_NOTE\n";
    assert_eq!(checkboxes(input, "md"), [(Some(false), Some(sp(15, 18)))]);
    // Rewritten: absent.
    for input in ["> * [ ] a\n", "#+BEGIN_NOTE\n  * [ ] a\n#+END_NOTE\n"] {
        for input in [input.to_string(), crlf(input)] {
            assert_eq!(checkboxes(&input, "md"), [(Some(false), None)], "{input:?}");
        }
    }
    assert_eq!(checkboxes(&crlf("#+BEGIN_NOTE\n* [ ] a\n#+END_NOTE\n"), "md"), [(Some(false), None)]);
}

// ---- Exact containers. ----

fn exact(input: &str, format: &str) -> bool {
    let (blocks, parts) = parse(input, format);
    match &blocks[..] {
        [Block::Quote { span: Some(span), .. } | Block::Custom { span: Some(span), .. }] => {
            parts.children_exact(*span)
        }
        other => panic!("{input:?}: {other:?}"),
    }
}

#[test]
fn exact_container_entries() {
    assert!(exact("#+BEGIN_NOTE\nx\n#+END_NOTE\n", "md"));
    assert!(exact("#+BEGIN_QUOTE\n# h\n#+END_QUOTE\n", "md"));
    assert!(exact("#+BEGIN_NOTE\n#+END_NOTE\n", "md"));
    assert!(!exact("#+BEGIN_NOTE\n  x\n#+END_NOTE\n", "md"));
    assert!(!exact("#+BEGIN_NOTE\r\n# h\r\n#+END_NOTE\r\n", "md"));
    assert!(!exact("> x\n", "md"));
    assert!(!exact("> #+BEGIN_NOTE\n> x\n> #+END_NOTE\n", "md"));
    // A container inside a rewritten body has no entry, though its own body is clean.
    let (blocks, parts) = parse("> #+BEGIN_NOTE\n> x\n> #+END_NOTE\n", "md");
    assert!(parts.exact_containers().is_empty() && parts.literals().is_empty(), "{blocks:?} {parts:?}");
    let (blocks, parts) = parse("#+BEGIN_A\n#+BEGIN_B\nx\n#+END_B\n#+END_A\n", "md");
    let [Block::Custom { children, span: Some(outer), .. }] = &blocks[..] else { panic!("{blocks:?}") };
    let [Block::Custom { span: Some(inner), .. }] = &children[..] else { panic!("{blocks:?}") };
    assert_eq!(parts.exact_containers(), [*outer, *inner]);
}

/// A body the parser rewrote (CRLF, also inside an LF container)
/// has no exact entry; a list in a clean body keeps its checkbox, and nothing inside the
/// re-bulleted item content (whose spans are local) has an entry.
#[test]
fn exactness_follows_the_text_the_body_parse_reads() {
    for format in ["md", "org"] {
        for name in ["QUOTE", "NOTE"] {
            let lists: &[&str] = if format == "md" { &["1. [x]", "+ [X]", "* [ ]"] } else { &["1. [x]", "+ [X]", "- [ ]"] };
            for list in lists {
                let input = format!("#+BEGIN_{name}\n{list} x\n#+END_{name}\n");
                let (blocks, parts) = parse(&input, format);
                let ctx = format!("{format} {input:?}: {blocks:?} {parts:?}");
                let [Block::Quote { children, span: Some(span) } | Block::Custom { children, span: Some(span), .. }] = &blocks[..] else {
                    panic!("{ctx}")
                };
                let [Block::List { span: Some(list_span), items }] = &children[..] else { panic!("{ctx}") };
                assert!(parts.children_exact(*span), "{ctx}");
                let c = parts.checkbox(*list_span, 0).expect("checkbox");
                assert_eq!(slice(&input, c).to_ascii_lowercase(), list[list.len() - 3..].to_ascii_lowercase(), "{ctx}");
                // The item's paragraph has a body-local span; no entry is keyed inside.
                assert_eq!(parts.plannings().len() + parts.heads().len(), 0, "{ctx}");
                assert_eq!(parts.literals().len(), 1, "{ctx}");
                assert!(matches!(items[0].content[..], [Block::Paragraph { .. }]), "{ctx}");
            }
            // CRLF body, plain or with a heading; a CRLF body nested in an LF body.
            for input in [
                format!("#+BEGIN_{name}\nx\r\n#+END_{name}\n"),
                format!("#+BEGIN_{name}\n# h\r\nx\n#+END_{name}\n"),
                format!("#+BEGIN_NOTE\n#+BEGIN_{name}\r\nx\r\n#+END_{name}\r\n#+END_NOTE\n"),
            ] {
                let (blocks, parts) = parse(&input, format);
                assert!(parts.exact_containers().is_empty(), "{format} {input:?}: {blocks:?} {parts:?}");
            }
        }
    }
}

// ---- The break table (each break classified once). ----

fn breaks(input: &str, format: &str) -> Vec<(usize, LineBreakKind)> {
    lsdoc::parse_outline(input, format)
        .unwrap()
        .breaks
        .into_iter()
        .map(|LineBreak { start, kind }| (start, kind))
        .collect()
}

#[test]
fn break_table_lists_every_physical_break() {
    use LineBreakKind::{Cr, CrLf, Lf};
    assert_eq!(breaks("a\r\nb\rc\nlast", "md"), vec![(1, CrLf), (4, Cr), (6, Lf)]);
    assert_eq!(breaks("a\r\nb\rc\nlast", "org"), vec![(1, CrLf), (4, Cr), (6, Lf)]);
    assert_eq!(breaks("", "md"), vec![]);
    assert_eq!(breaks("x\n", "md"), vec![(1, Lf)]);
    assert_eq!(breaks("\r\r\n\n", "md"), vec![(0, Cr), (1, CrLf), (3, Lf)]);
    // Breaks inside block bodies are root lines too.
    assert_eq!(breaks("> q\n```\nx\r\n```\n", "md"), vec![(3, Lf), (7, Lf), (9, CrLf), (14, Lf)]);
}

#[test]
fn break_table_covers_front_matter() {
    use LineBreakKind::{Cr, CrLf, Lf};
    // The prefix (opener through the closing `---`) and the tail, in one source order.
    let input = "---\na: 1\rb: 2\n---\n- x\n";
    assert_eq!(breaks(input, "md"), vec![(3, Lf), (8, Cr), (13, Lf), (17, Lf), (21, Lf)]);
    assert_eq!(breaks(&crlf("---\na: 1\n---\nx\n"), "md"), vec![(3, CrLf), (9, CrLf), (14, CrLf), (17, CrLf)]);
    // No close: no front matter; the close walk's records are the table.
    assert_eq!(breaks("---\na\n", "md"), vec![(3, Lf), (5, Lf)]);
    // The table matches a plain line count of the input.
    for input in ["---\n---", "---\n\r---\r\n", "---\r\nk: v\r\n---tail\r", "---\na\rb\r\nc", "---\r\n"] {
        for format in ["md", "org"] {
            assert_eq!(breaks(input, format), naive_breaks(input), "{format} {input:?}");
        }
    }
}

fn naive_breaks(input: &str) -> Vec<(usize, LineBreakKind)> {
    let b = input.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\n' => out.push((i, LineBreakKind::Lf)),
            b'\r' if b.get(i + 1) == Some(&b'\n') => {
                out.push((i, LineBreakKind::CrLf));
                i += 1;
            }
            b'\r' => out.push((i, LineBreakKind::Cr)),
            _ => {}
        }
        i += 1;
    }
    out
}

// ---- Planning parts. ----

fn plannings(input: &str, format: &str) -> Vec<(Span, Span)> {
    let (_, parts) = parse(input, format);
    parts.plannings().iter().map(|(_, p)| (p.keyword, p.timestamp)).collect()
}

#[test]
fn planning_parts() {
    let input = "SCHEDULED: <2026-11-19 Thu> DEADLINE: <2026-11-20 Fri> tail";
    assert_eq!(plannings(input, "md"), vec![(sp(0, 10), sp(11, 27)), (sp(28, 37), sp(38, 54))]);
    assert_eq!(plannings(input, "org"), vec![(sp(0, 10), sp(11, 27)), (sp(28, 37), sp(38, 54))]);
    // A stamp across an LF is still one run of input bytes.
    let input = "SCHEDULED: <2026-06-20\n Sat>";
    assert_eq!(plannings(input, "md"), vec![(sp(0, 10), sp(11, 28))]);
    // Keyword spelling and spacing are the input's.
    let input = "x cLOSed:  [2026-01-01 Thu]";
    assert_eq!(plannings(input, "md"), vec![(sp(2, 9), sp(11, 27))]);
    // A range is not a planning stamp; a clock is not one either.
    assert_eq!(plannings("SCHEDULED: <2026-11-19 Thu>--<2026-11-20 Fri>", "md"), vec![]);
    assert_eq!(plannings("CLOCK: [2026-11-19 Thu 10:00]--[2026-11-19 Thu 11:00] =>  1:00", "org"), vec![]);
    // After front matter, in a heading title, a table cell and a clean callout body.
    let input = "---\na: 1\n---\nDEADLINE: <2026-11-20 Fri>";
    assert_eq!(plannings(input, "md"), vec![(sp(13, 22), sp(23, 39))]);
    assert_eq!(plannings("# h SCHEDULED: <2026-11-19 Thu>", "md"), vec![(sp(4, 14), sp(15, 31))]);
    assert_eq!(plannings("| SCHEDULED: <2026-11-19 Thu> |", "md"), vec![(sp(2, 12), sp(13, 29))]);
    let input = "#+BEGIN_NOTE\nSCHEDULED: <2026-11-19 Thu>\n#+END_NOTE\n";
    assert_eq!(plannings(input, "md"), vec![(sp(13, 23), sp(24, 40))]);
    // A paragraph's entries precede those of the block that ended it.
    let input = "p SCHEDULED: <2026-11-19 Thu>\n| DEADLINE: <2026-11-20 Fri> |\n";
    assert_eq!(plannings(input, "md"), vec![(sp(2, 12), sp(13, 29)), (sp(32, 41), sp(42, 58))]);
}

/// Stamps in text the parser rebuilt before parsing (a `>` peel,
/// a list item body, a de-indented or CRLF callout body) have no planning entry.
#[test]
fn no_planning_in_rebuilt_text() {
    let stamp = "SCHEDULED: <2026-01-01 Thu>";
    for format in ["md", "org"] {
        for input in [
            format!("> {stamp}\n"),
            format!("1. [x] {stamp}\n"),
            format!("{} a\n  {stamp}\n", if format == "md" { "*" } else { "-" }),
            format!("#+BEGIN_QUOTE\n  {stamp}\n#+END_QUOTE\n"),
            format!("#+BEGIN_NOTE\r\n{stamp}\r\n# h\r\n#+END_NOTE\r\n"),
            format!("#+BEGIN_NOTE\n{stamp}\r\n# h\n#+END_NOTE\n"),
        ] {
            let (blocks, parts) = parse(&input, format);
            assert_eq!(parts.plannings(), [], "{format} {input:?}: {blocks:?}");
        }
        // The same stamp as root text has its entry.
        assert_eq!(plannings(&format!("{stamp}\n"), format).len(), 1);
    }
}

// ---- Literal parts. ----

fn literal_at(input: &str, format: &str, path: &[usize]) -> Option<LiteralParts> {
    let (blocks, parts) = parse(input, format);
    let mut level = &blocks[..];
    let mut block = None;
    for &k in path {
        let b = &level[k];
        block = Some(b);
        if let Block::Quote { children, .. } | Block::Custom { children, .. } = b {
            level = children;
        }
    }
    let span = block_span(block.unwrap()).unwrap_or_else(|| panic!("{input:?}: {blocks:?}"));
    parts.literal(span).copied()
}

fn lit(opener: (usize, usize), info: Option<(usize, usize)>, body: (usize, usize), closer: (usize, usize)) -> Option<LiteralParts> {
    let span = |(a, b)| Span(a, b);
    Some(LiteralParts {
        opener: span(opener),
        info: info.map(span),
        body: span(body),
        closer: span(closer),
    })
}

#[test]
fn fenced_code_parts() {
    assert_eq!(literal_at("```js\nx\n```\n", "md", &[0]), lit((0, 3), Some((3, 5)), (6, 8), (8, 11)));
    // A fourth backtick is info; a tilde closer with a suffix closes it; blanks fold after.
    assert_eq!(literal_at("  ````js\nx\n~~~ tail\n\n", "md", &[0]), lit((2, 5), Some((5, 8)), (9, 11), (11, 19)));
    assert_eq!(literal_at("```\r\nx\r\n```", "md", &[0]), lit((0, 3), Some((3, 3)), (5, 8), (8, 11)));
    assert_eq!(literal_at("```\n```\n", "org", &[0]), lit((0, 3), Some((3, 3)), (4, 4), (4, 7)));
}

#[test]
fn begin_block_parts() {
    let input = "#+BEGIN_SRC clojure\n(+ 1)\n#+END_SRC\n";
    assert_eq!(literal_at(input, "org", &[0]), lit((0, 11), Some((11, 19)), (20, 26), (26, 35)));
    assert_eq!(literal_at(input, "md", &[0]), lit((0, 11), Some((11, 19)), (20, 26), (26, 35)));
    // The closer matches on the name prefix and keeps its suffix.
    let input = "#+BEGIN_EXAMPLE\nx\n#+END_EXAMPLE_EXTRA\n";
    assert_eq!(literal_at(input, "org", &[0]), lit((0, 15), Some((15, 15)), (16, 18), (18, 37)));
    let input = "#+BEGIN_EXPORT html\n<b/>\n#+END_EXPORT";
    assert_eq!(literal_at(input, "org", &[0]), lit((0, 14), Some((14, 19)), (20, 25), (25, 37)));
    let input = "#+begin_comment\nx\n  #+end_comment\n";
    assert_eq!(literal_at(input, "org", &[0]), lit((0, 15), Some((15, 15)), (16, 18), (18, 33)));
    let input = "#+BEGIN_NOTE\nx\n#+END_NOTE\n";
    assert_eq!(literal_at(input, "md", &[0]), lit((0, 12), Some((12, 12)), (13, 15), (15, 25)));
    let input = "#+BEGIN_QUOTE\n#+END_QUOTE\n";
    assert_eq!(literal_at(input, "md", &[0]), lit((0, 13), Some((13, 13)), (14, 14), (14, 25)));
    // Nested containers: each frame's own opener and closer.
    let input = "#+BEGIN_A\n#+BEGIN_B\nx\n#+END_B\n#+END_A\n";
    assert_eq!(literal_at(input, "md", &[0]), lit((0, 9), Some((9, 9)), (10, 30), (30, 37)));
    assert_eq!(literal_at(input, "md", &[0, 0]), lit((10, 19), Some((19, 19)), (20, 22), (22, 29)));
    // A literal inside a clean callout body is source bytes.
    let input = "#+BEGIN_NOTE\n```\nx\n```\n#+END_NOTE\n";
    assert_eq!(literal_at(input, "md", &[0, 0]), lit((13, 16), Some((16, 16)), (17, 19), (19, 22)));
}

#[test]
fn display_math_parts() {
    assert_eq!(literal_at("$$x$$", "md", &[0]), lit((0, 2), None, (2, 3), (3, 5)));
    assert_eq!(literal_at("$$$$\n", "md", &[0]), lit((0, 2), None, (2, 2), (2, 4)));
    assert_eq!(literal_at("$$a\nb$$ $$c$$\n", "md", &[1]), lit((8, 10), None, (10, 11), (11, 13)));
}

#[test]
fn literal_parts_are_absent_where_unproven() {
    // De-indented body, `>` quote, list content.
    assert_eq!(literal_at("#+BEGIN_NOTE\n  ```\n  x\n  ```\n#+END_NOTE\n", "md", &[0, 0]), None);
    assert_eq!(literal_at("> ```\n> x\n> ```\n", "md", &[0, 0]), None);
    assert_eq!(literal_at("> #+BEGIN_NOTE\n> x\n> #+END_NOTE\n", "md", &[0, 0]), None);
    let (blocks, parts) = parse("* a\n  ```\n  x\n  ```\n", "md");
    assert!(parts.literals().is_empty(), "{blocks:?}");
    // A container keeps its own parts though its body is rewritten.
    assert!(literal_at("#+BEGIN_NOTE\n  x\n#+END_NOTE\n", "md", &[0]).is_some());
}

/// A literal right after a block prefix (`- `, `## `, Org `* `) has
/// its parts, as at the root.
#[test]
fn literals_after_a_block_prefix() {
    let bodies = [
        ("```js\nx\n```\n", "```", "```"),
        ("~~~\nx\n~~~\n", "~~~", "~~~"),
        ("#+BEGIN_SRC js\nx\n#+END_SRC\n", "#+BEGIN_SRC", "#+END_SRC"),
        ("#+BEGIN_EXAMPLE\nx\n#+END_EXAMPLE\n", "#+BEGIN_EXAMPLE", "#+END_EXAMPLE"),
        ("#+BEGIN_EXPORT html\nx\n#+END_EXPORT\n", "#+BEGIN_EXPORT", "#+END_EXPORT"),
        ("#+BEGIN_COMMENT\nx\n#+END_COMMENT\n", "#+BEGIN_COMMENT", "#+END_COMMENT"),
        ("#+BEGIN_NOTE\nx\n#+END_NOTE\n", "#+BEGIN_NOTE", "#+END_NOTE"),
        ("$$x$$\n", "$$", "$$"),
    ];
    for (format, prefixes) in [("md", &["- ", "## "][..]), ("org", &["* "][..])] {
        for prefix in prefixes {
            for (body, opener, closer) in bodies {
                let input = format!("{prefix}{body}");
                let (blocks, parts) = parse(&input, format);
                let ctx = format!("{format} {input:?}: {blocks:?} {parts:?}");
                let span = blocks.iter().skip(1).find_map(block_span).expect(&ctx);
                let l = parts.literal(span).expect(&ctx);
                assert_eq!(l.opener.0, prefix.len(), "{ctx}");
                assert_eq!(slice(&input, l.opener), opener, "{ctx}");
                assert_eq!(slice(&input, l.closer), closer, "{ctx}");
            }
        }
        // Two math nodes then a tail: both have parts.
        let input = format!("{} $$x$$ $$y$$ tail\n", prefixes[0].trim_end());
        let (blocks, parts) = parse(&input, format);
        let math: Vec<Span> = blocks
            .iter()
            .filter_map(|b| match b {
                Block::DisplayedMath { span: Some(s), .. } => Some(*s),
                _ => None,
            })
            .collect();
        assert_eq!(math.len(), 2, "{blocks:?}");
        for s in math {
            let l = parts.literal(s).unwrap_or_else(|| panic!("{input:?} {blocks:?} {parts:?}"));
            assert_eq!((slice(&input, l.opener), slice(&input, l.closer)), ("$$", "$$"));
        }
    }
}

// ---- Generated inputs: parts are published only in input coordinates. ----

const MARKERS: &[&str] = &[
    "TODO", "DOING", "WAITING", "WAIT", "DONE", "CANCELED", "CANCELLED", "STARTED", "IN-PROGRESS",
    "NOW", "LATER",
];

const PLANNING_KEYWORDS: &[&str] = &["SCHEDULED:", "DEADLINE:", "CLOSED:"];

fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | 0x1a | 0x0c)
}

fn is_break(gap: &[u8]) -> bool {
    gap == b"\n" || gap == b"\r\n"
}

fn block_span(block: &Block) -> Option<Span> {
    match block {
        Block::Paragraph { span, .. }
        | Block::Heading { span, .. }
        | Block::Bullet { span, .. }
        | Block::Src { span, .. }
        | Block::Example { span, .. }
        | Block::Export { span, .. }
        | Block::CommentBlock { span, .. }
        | Block::DisplayedMath { span, .. }
        | Block::Quote { span, .. }
        | Block::Custom { span, .. }
        | Block::List { span, .. }
        | Block::Table { span, .. } => *span,
        _ => None,
    }
}

fn has_literal_kind(block: &Block) -> bool {
    matches!(
        block,
        Block::Src { .. }
            | Block::Example { .. }
            | Block::Export { .. }
            | Block::CommentBlock { .. }
            | Block::DisplayedMath { .. }
            | Block::Quote { .. }
            | Block::Custom { .. }
    )
}

/// The nodes of one parse, split by whether the text the parser read for them is a verbatim
/// slice of the input according to the table (`exact`) or rebuilt (`rebuilt`).
#[derive(Default)]
struct Nodes<'a> {
    exact_blocks: Vec<(&'a Block, bool)>, // (block, at the root)
    rebuilt_blocks: Vec<&'a Block>,
    exact_stamps: Vec<&'a Inline>,
    rebuilt_stamps: Vec<&'a Inline>,
    /// (list span, pre-order items) of exact lists.
    lists: Vec<(Span, Vec<&'a ListItem>)>,
}

fn collect_inlines<'a>(inlines: &'a [Inline], out: &mut Vec<&'a Inline>) {
    for inline in inlines {
        if let Inline::Timestamp { .. } = inline {
            out.push(inline);
        }
        match inline {
            Inline::Emphasis { children, .. }
            | Inline::Subscript { children, .. }
            | Inline::Superscript { children, .. }
            | Inline::Tag { children, .. } => collect_inlines(children, out),
            Inline::Link { label, .. } => collect_inlines(label, out),
            Inline::Fnref { definition, .. } => collect_inlines(definition, out),
            _ => {}
        }
    }
}

fn block_inlines<'a>(block: &'a Block, out: &mut Vec<&'a Inline>) {
    match block {
        Block::Paragraph { inline, .. }
        | Block::Heading { inline, .. }
        | Block::Bullet { inline, .. }
        | Block::FootnoteDef { inline, .. } => collect_inlines(inline, out),
        Block::Table { header, rows, .. } => {
            for row in header.iter().chain(rows) {
                for cell in row {
                    collect_inlines(cell, out);
                }
            }
        }
        _ => {}
    }
}

fn walk<'a>(blocks: &'a [Block], exact: bool, root: bool, parts: &SourceParts, n: &mut Nodes<'a>) {
    for block in blocks {
        if exact {
            n.exact_blocks.push((block, root));
            block_inlines(block, &mut n.exact_stamps);
        } else {
            n.rebuilt_blocks.push(block);
            block_inlines(block, &mut n.rebuilt_stamps);
        }
        match block {
            Block::Quote { children, span } | Block::Custom { children, span, .. } => {
                let inner = exact && span.is_some_and(|s| parts.children_exact(s));
                walk(children, inner, false, parts, n);
            }
            Block::List { items, span } => {
                fn pre<'a>(items: &'a [ListItem], out: &mut Vec<&'a ListItem>) {
                    for item in items {
                        out.push(item);
                        pre(&item.items, out);
                    }
                }
                let mut flat = Vec::new();
                pre(items, &mut flat);
                for item in &flat {
                    // Item content and names are a reparse of re-bulleted text.
                    walk(&item.content, false, false, parts, n);
                    collect_inlines(&item.name, &mut n.rebuilt_stamps);
                }
                if exact {
                    if let Some(span) = span {
                        n.lists.push((*span, flat));
                    }
                }
            }
            _ => {}
        }
    }
}

fn check_head(input: &str, block: &Block, h: &HeadParts, ctx: &str) {
    let (Block::Heading { span, marker, priority, .. } | Block::Bullet { span, marker, priority, .. }) = block else {
        unreachable!()
    };
    let span = span.unwrap();
    let parts: Vec<Span> = [h.heading_prefix, h.marker, h.priority, Some(h.title)].into_iter().flatten().collect();
    // In order, disjoint, inside the node; gaps are layout: indentation and the dash
    // before the first part, parser spaces between parts, a line terminator after the title.
    let mut rebuilt = String::new();
    let mut pos = span.0;
    for (k, p) in parts.iter().enumerate() {
        assert!(pos <= p.0 && p.0 <= p.1 && p.1 <= span.1, "{ctx}: {h:?} in {span:?}");
        let gap = &input.as_bytes()[pos..p.0];
        if k == 0 {
            assert!(gap.iter().all(|&b| is_space(b) || b == b'-'), "{ctx}: lead {gap:?}");
        } else {
            assert!(gap.iter().all(|&b| is_space(b)), "{ctx}: gap {gap:?}");
        }
        rebuilt.push_str(&input[pos..p.1]);
        pos = p.1;
    }
    let tail = &input.as_bytes()[pos..span.1];
    let ws = tail.iter().take_while(|&&b| is_space(b)).count();
    assert!(tail[ws..].iter().all(|&b| b == b'\n' || b == b'\r'), "{ctx}: tail {tail:?}");
    assert!(ws == 0 || h.title.0 == h.title.1, "{ctx}: spaces after a title");
    rebuilt.push_str(&input[pos..span.1]);
    assert_eq!(rebuilt, slice(input, span), "{ctx}");
    assert_eq!(h.marker.map(|m| slice(input, m)), marker.as_deref(), "{ctx}");
    assert!(MARKERS.contains(&h.marker.map_or("TODO", |m| slice(input, m))), "{ctx}");
    assert_eq!(h.priority.map(|p| slice(input, p).to_string()), priority.as_ref().map(|p| format!("[#{p}]")), "{ctx}");
    if let Some(prefix) = h.heading_prefix {
        let run = slice(input, prefix);
        assert!(!run.is_empty() && (run.bytes().all(|b| b == b'#') || run.bytes().all(|b| b == b'*')), "{ctx}");
    }
}

/// Delimited literal parts: ordered inside the node, the named gaps only between them, the
/// delimiter slices re-read as the tokens the parser accepted.
fn check_literal(input: &str, block: &Block, l: &LiteralParts, ctx: &str) {
    let span = block_span(block).unwrap();
    let b = input.as_bytes();
    let lead = &b[span.0..l.opener.0];
    assert!(lead.iter().all(|&c| is_space(c)), "{ctx}: lead {lead:?}");
    let opener = slice(input, l.opener);
    let closer = slice(input, l.closer);
    let mut rebuilt = String::from(&input[span.0..l.opener.1]);
    if let Block::DisplayedMath { text, .. } = block {
        assert!(l.info.is_none(), "{ctx}");
        assert_eq!((opener, closer), ("$$", "$$"), "{ctx}");
        assert_eq!((l.opener.1, l.body.1), (l.body.0, l.closer.0), "{ctx}");
        assert_eq!(slice(input, l.body), text, "{ctx}");
    } else {
        let info = l.info.expect("a line-delimited literal has info");
        assert_eq!(info.0, l.opener.1, "{ctx}");
        assert!(is_break(&b[info.1..l.body.0]), "{ctx}: opener terminator");
        let fence = opener == "```" || opener == "~~~";
        let trimmed = closer.trim_start_matches(|c: char| c.is_ascii() && is_space(c as u8));
        if fence {
            assert!(matches!(block, Block::Src { .. }), "{ctx}");
            assert!(trimmed.starts_with("```") || trimmed.starts_with("~~~"), "{ctx}: {closer:?}");
            let Block::Src { code, .. } = block else { unreachable!() };
            assert_eq!(slice(input, l.body).replace("\r\n", "\n"), *code, "{ctx}");
        } else {
            assert!(opener.len() > 8 && opener[..8].eq_ignore_ascii_case("#+BEGIN_"), "{ctx}: {opener:?}");
            assert!(trimmed.len() >= 6 && trimmed[..6].eq_ignore_ascii_case("#+END_"), "{ctx}: {closer:?}");
            assert!(
                trimmed[6..].len() >= opener.len() - 8
                    && trimmed.as_bytes()[6..6 + opener.len() - 8].eq_ignore_ascii_case(opener[8..].as_bytes()),
                "{ctx}: {opener:?} closed by {closer:?}"
            );
        }
        assert!(!slice(input, info).contains(['\n', '\r']), "{ctx}");
        rebuilt.push_str(&input[info.0..l.body.0]);
        assert!(l.body.1 == l.closer.0 && l.body.0 <= l.body.1, "{ctx}");
        assert!(!closer.contains(['\n', '\r']), "{ctx}");
    }
    rebuilt.push_str(&input[l.body.0..l.closer.1]);
    let tail = &b[l.closer.1..span.1];
    assert!(tail.iter().all(|&c| c == b'\n' || c == b'\r'), "{ctx}: tail {tail:?}");
    rebuilt.push_str(&input[l.closer.1..span.1]);
    assert_eq!(rebuilt, slice(input, span), "{ctx}");
}

#[derive(Default, Debug)]
struct Counts {
    inputs: usize,
    heads: usize,
    checkboxes: usize,
    planning: usize,
    literals: usize,
    exact: usize,
}

/// The publication rule on one input: every entry is keyed by exactly one node of its kind whose text the
/// parser read verbatim, none by a node in rebuilt text, and every entry's positions re-read
/// in the input as what the part says. Root heads and closed literals in verbatim text are
/// all published.
fn check_input(input: &str, format: &str, c: &mut Counts) {
    let Some(_) = lsdoc::__try_parse_format_v2(input, format) else { return };
    let (blocks, parts) = lsdoc::parse_with_source_parts(input, format);
    let ctx = format!("{format} {input:?}");
    let mut n = Nodes::default();
    walk(&blocks, true, true, &parts, &mut n);
    let count = |pred: &dyn Fn(&Block) -> bool, key: Span| {
        let exact = n.exact_blocks.iter().filter(|(b, _)| pred(b) && block_span(b) == Some(key)).count();
        let rebuilt = n.rebuilt_blocks.iter().filter(|b| pred(b) && block_span(b) == Some(key)).count();
        (exact, rebuilt)
    };
    let is_head = |b: &Block| matches!(b, Block::Heading { .. } | Block::Bullet { .. });
    for (key, h) in parts.heads() {
        assert_eq!(count(&is_head, *key), (1, 0), "{ctx}: head key {key:?}");
        let (block, root) = n.exact_blocks.iter().find(|(b, _)| is_head(b) && block_span(b) == Some(*key)).unwrap();
        assert!(root, "{ctx}: a head entry below the root");
        check_head(input, block, h, &ctx);
    }
    for (key, l) in parts.literals() {
        assert_eq!(count(&has_literal_kind, *key), (1, 0), "{ctx}: literal key {key:?}");
        let (block, _) = n.exact_blocks.iter().find(|(b, _)| has_literal_kind(b) && block_span(b) == Some(*key)).unwrap();
        check_literal(input, block, l, &ctx);
    }
    let is_container = |b: &Block| matches!(b, Block::Quote { .. } | Block::Custom { .. });
    for key in parts.exact_containers() {
        assert_eq!(count(&is_container, *key), (1, 0), "{ctx}: exact key {key:?}");
        let l = parts.literal(*key).unwrap_or_else(|| panic!("{ctx}: an exact container without its literal"));
        let (Block::Quote { children, .. } | Block::Custom { children, .. }) =
            n.exact_blocks.iter().find(|(b, _)| is_container(b) && block_span(b) == Some(*key)).unwrap().0
        else {
            unreachable!()
        };
        for child in children {
            if let Some(s) = block_span(child) {
                assert!(l.body.0 <= s.0 && s.1 <= l.closer.0, "{ctx}: child {s:?} outside body {:?}", l.body);
            }
        }
    }
    for cb in parts.checkboxes() {
        let lists: Vec<_> = n.lists.iter().filter(|(s, _)| *s == cb.list).collect();
        assert_eq!(lists.len(), 1, "{ctx}: checkbox list key {:?}", cb.list);
        let item = lists[0].1.get(cb.item).unwrap_or_else(|| panic!("{ctx}: item {}", cb.item));
        assert!(cb.list.0 <= cb.checkbox.0 && cb.checkbox.1 <= cb.list.1, "{ctx}");
        let text = slice(input, cb.checkbox);
        let ok = match item.checkbox {
            Some(true) => text == "[x]" || text == "[X]",
            Some(false) => text == "[ ]",
            None => false,
        };
        assert!(ok, "{ctx}: checkbox {text:?} for {:?}", item.checkbox);
    }
    for (key, p) in parts.plannings() {
        let stamp = |i: &&&Inline| matches!(**i, Inline::Timestamp { span: Some(s), .. } if *s == *key);
        assert_eq!(
            (n.exact_stamps.iter().filter(stamp).count(), n.rebuilt_stamps.iter().filter(stamp).count()),
            (1, 0),
            "{ctx}: planning key {key:?}"
        );
        let Inline::Timestamp { ts, .. } = n.exact_stamps.iter().find(stamp).unwrap() else { unreachable!() };
        assert!(key.0 == p.keyword.0 && p.keyword.1 <= p.timestamp.0 && p.timestamp.1 == key.1, "{ctx}: {p:?} in {key:?}");
        let kw = slice(input, p.keyword);
        assert!(PLANNING_KEYWORDS.iter().any(|k| k.eq_ignore_ascii_case(kw)), "{ctx}: {kw:?}");
        assert!(kw[..kw.len() - 1].eq_ignore_ascii_case(ts), "{ctx}: {kw:?} for {ts}");
        let gap = &input.as_bytes()[p.keyword.1..p.timestamp.0];
        assert!(gap.iter().all(|&b| is_space(b)), "{ctx}: gap {gap:?}");
        let s = slice(input, p.timestamp).as_bytes();
        assert!(matches!((s[0], s[s.len() - 1]), (b'<', b'>') | (b'[', b']')), "{ctx}: {:?}", slice(input, p.timestamp));
    }
    // Completeness where parts are published: root heads, closed literals in verbatim text.
    for (block, root) in &n.exact_blocks {
        let Some(span) = block_span(block) else { continue };
        if *root && is_head(block) {
            assert!(parts.head(span).is_some(), "{ctx}: root head {span:?} without parts");
        }
        if matches!(block, Block::Src { .. } | Block::DisplayedMath { .. } | Block::Export { .. } | Block::CommentBlock { .. }) {
            assert!(parts.literal(span).is_some(), "{ctx}: literal {span:?} without parts: {block:?}");
        }
    }
    c.inputs += 1;
    c.heads += parts.heads().len();
    c.checkboxes += parts.checkboxes().len();
    c.planning += parts.plannings().len();
    c.literals += parts.literals().len();
    c.exact += parts.exact_containers().len();
}

fn generated_cases() -> Vec<(String, String)> {
    let mut cases = Vec::new();
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/source-parts-fuzz.json");
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/harness");
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    paths.insert(0, fixture.into());
    for path in paths {
        let Ok(serde_json::Value::Array(entries)) =
            serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&path).unwrap())
        else {
            continue;
        };
        for entry in entries {
            let Some(input) = entry.get("input").and_then(|v| v.as_str()) else {
                continue;
            };
            let format = entry.get("format").and_then(|v| v.as_str()).unwrap_or("md");
            let format = if format == "org" { "org" } else { "md" };
            cases.push((input.to_string(), format.to_string()));
        }
    }
    cases
}

/// Inputs that nest quotes, lists and callouts around every part kind, each also with CRLF
/// and with a de-indent: a deterministic product of wrappers and leaves.
fn nested_cases() -> Vec<String> {
    let leaves = [
        "- TODO [#A] t SCHEDULED: <2026-01-01 Thu>",
        "## DONE h",
        "* [x] item DEADLINE: <2026-01-02 Fri>",
        "1. [ ] one\n   + [X] two",
        "```js\nx\n```",
        "#+BEGIN_SRC c\ny\n#+END_SRC",
        "$$a$$ $$b$$ tail",
        "| CLOSED: [2026-01-03 Sat] | c |",
        "p SCHEDULED: <2026-01-04\n Sun>",
    ];
    let wrap: [fn(&str) -> String; 7] = [
        |s| s.to_string(),
        |s| s.lines().map(|l| format!("> {l}\n")).collect(),
        |s| format!("#+BEGIN_NOTE\n{s}\n#+END_NOTE"),
        |s| format!("#+BEGIN_QUOTE\n{}\n#+END_QUOTE", s.lines().map(|l| format!("  {l}\n")).collect::<String>()),
        |s| format!("- x\n{}", s.lines().map(|l| format!("  {l}\n")).collect::<String>()),
        |s| format!("#+BEGIN_A\n#+BEGIN_B\n{s}\n#+END_B\n#+END_A"),
        |s| format!("---\nk: v\n---\n{s}"),
    ];
    let mut out = Vec::new();
    for leaf in leaves {
        for (i, w) in wrap.iter().enumerate() {
            for w2 in &wrap[..3] {
                let s = w2(&w(leaf));
                out.push(format!("{s}\n"));
                out.push(crlf(&s));
                if i == 2 {
                    // One CRLF line inside an LF body.
                    out.push(format!("{}\n", s.replacen("\n", "\r\n", 2)));
                }
            }
        }
    }
    out
}

#[test]
fn parts_are_input_positions_on_generated_inputs() {
    let mut c = Counts::default();
    for (input, format) in generated_cases() {
        check_input(&input, &format, &mut c);
    }
    assert!(c.inputs > 6000 && c.heads > 1000 && c.literals > 300 && c.planning > 10, "{c:?}");
    let mut nested = Counts::default();
    for input in nested_cases() {
        for format in ["md", "org"] {
            check_input(&input, format, &mut nested);
        }
    }
    assert!(nested.checkboxes > 10 && nested.planning > 10 && nested.exact > 10, "{nested:?}");
    eprintln!("generated: {c:?}\nnested: {nested:?}");
}
