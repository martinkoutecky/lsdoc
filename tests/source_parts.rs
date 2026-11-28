//! Source parts the parser publishes beside a node's span: head parts, the list-item
//! checkbox, and the exact-origin flag of a container's children. Every assertion runs on
//! the unstripped public parse.

use lsdoc::ast::{Block, HeadParts, Inline, ListItem, LiteralParts, PlanningParts, Span};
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

/// The first heading or bullet in source order, at any depth, with its span and parts.
fn first_head(blocks: &[Block]) -> Option<(Option<Span>, Option<HeadParts>)> {
    for block in blocks {
        match block {
            Block::Heading { span, head, .. } | Block::Bullet { span, head, .. } => {
                return Some((*span, *head))
            }
            Block::Quote { children, .. } | Block::Custom { children, .. } => {
                if let Some(found) = first_head(children) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

fn head_of(input: &str, format: &str) -> HeadParts {
    let blocks = lsdoc::parse(input, format);
    first_head(&blocks)
        .and_then(|(_, head)| head)
        .unwrap_or_else(|| panic!("{input:?}: {blocks:?}"))
}

fn head(prefix: Option<(usize, usize)>, marker: Option<(usize, usize)>, priority: Option<(usize, usize)>, title: (usize, usize)) -> HeadParts {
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
    let blocks = lsdoc::parse(input, "org");
    let (span, h) = first_head(&blocks).unwrap();
    assert_eq!(h, Some(head(Some((0, 1)), Some((2, 6)), Some((7, 11)), (11, 11))));
    assert_eq!(span, Some(sp(0, 11)));
    assert!(matches!(blocks[1], Block::Paragraph { .. }), "{blocks:?}");
    // A directive on the headline's line: empty title where the directive starts.
    let input = "* #+TITLE: x\n";
    let blocks = lsdoc::parse(input, "org");
    let (_, h) = first_head(&blocks).unwrap();
    assert_eq!(h, Some(head(Some((0, 1)), None, None, (2, 2))));
    assert!(matches!(blocks[1], Block::Directive { .. }), "{blocks:?}");
}

#[test]
fn an_empty_title_before_a_tail_sits_where_the_tail_starts() {
    // `-   ` then a line: the spaces start the paragraph, not the bullet.
    let blocks = lsdoc::parse("-   \n]!\n", "md");
    let (span, h) = first_head(&blocks).unwrap();
    assert_eq!((span, h.unwrap().title), (Some(sp(0, 1)), sp(1, 1)), "{blocks:?}");
}

#[test]
fn an_empty_bullet_before_a_fence_gains_no_title_bytes() {
    let input = "- \n```\nx\n```\n";
    let blocks = lsdoc::parse(input, "md");
    let (span, h) = first_head(&blocks).unwrap();
    let h = h.unwrap();
    assert_eq!(h.title.0, h.title.1, "{blocks:?}");
    let span = span.unwrap();
    assert!(span.0 <= h.title.0 && h.title.1 <= span.1);
}

#[test]
fn head_parts_after_front_matter_are_source_bytes() {
    let input = "---\ntitle: x\n---\n# h\n";
    assert_eq!(head_of(input, "md"), head(Some((17, 18)), None, None, (19, 20)));
}

fn items_of(blocks: &[Block]) -> Vec<&ListItem> {
    fn walk<'a>(items: &'a [ListItem], out: &mut Vec<&'a ListItem>) {
        for item in items {
            out.push(item);
            walk(&item.items, out);
        }
    }
    let mut out = Vec::new();
    for block in blocks {
        match block {
            Block::List { items, .. } => walk(items, &mut out),
            Block::Quote { children, .. } | Block::Custom { children, .. } => {
                out.extend(items_of(children))
            }
            _ => {}
        }
    }
    out
}

fn checkboxes(input: &str, format: &str) -> Vec<(Option<bool>, Option<Span>)> {
    items_of(&lsdoc::parse(input, format))
        .into_iter()
        .map(|item| (item.checkbox, item.checkbox_span))
        .collect()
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

#[test]
fn children_exact_origin_flags() {
    fn flag(input: &str, format: &str) -> bool {
        match &lsdoc::parse(input, format)[..] {
            [Block::Quote {
                children_exact_origin,
                ..
            }
            | Block::Custom {
                children_exact_origin,
                ..
            }] => *children_exact_origin,
            other => panic!("{input:?}: {other:?}"),
        }
    }
    assert!(flag("#+BEGIN_NOTE\nx\n#+END_NOTE\n", "md"));
    assert!(flag("#+BEGIN_QUOTE\n# h\n#+END_QUOTE\n", "md"));
    assert!(flag("#+BEGIN_NOTE\n#+END_NOTE\n", "md"));
    assert!(!flag("#+BEGIN_NOTE\n  x\n#+END_NOTE\n", "md"));
    assert!(!flag("#+BEGIN_NOTE\r\n# h\r\n#+END_NOTE\r\n", "md"));
    assert!(!flag("> x\n", "md"));
    assert!(!flag("> #+BEGIN_NOTE\n> x\n> #+END_NOTE\n", "md"));
    // A container inside a rewritten body reads false, though its own body is clean.
    let blocks = lsdoc::parse("> #+BEGIN_NOTE\n> x\n> #+END_NOTE\n", "md");
    let [Block::Quote { children, .. }] = &blocks[..] else {
        panic!("{blocks:?}")
    };
    assert!(
        children.iter().all(|c| !matches!(
            c,
            Block::Custom {
                children_exact_origin: true,
                ..
            }
        )),
        "{children:?}"
    );
    let blocks = lsdoc::parse("#+BEGIN_A\n#+BEGIN_B\nx\n#+END_B\n#+END_A\n", "md");
    let [Block::Custom {
        children,
        children_exact_origin: true,
        ..
    }] = &blocks[..]
    else {
        panic!("{blocks:?}")
    };
    assert!(matches!(
        children[..],
        [Block::Custom {
            children_exact_origin: true,
            ..
        }]
    ));
}

// ---- Generated inputs: every published part is well-formed source bytes. ----

const MARKERS: &[&str] = &[
    "TODO", "DOING", "WAITING", "WAIT", "DONE", "CANCELED", "CANCELLED", "STARTED", "IN-PROGRESS",
    "NOW", "LATER",
];

fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | 0x1a | 0x0c)
}

fn check_head(input: &str, block: &Block, ctx: &str) {
    let (Block::Heading {
        span,
        head,
        marker,
        priority,
        ..
    }
    | Block::Bullet {
        span,
        head,
        marker,
        priority,
        ..
    }) = block
    else {
        return;
    };
    let Some(h) = head else { return };
    let span = span.expect("a head with parts has a span");
    let parts: Vec<Span> = [h.heading_prefix, h.marker, h.priority, Some(h.title)]
        .into_iter()
        .flatten()
        .collect();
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
    // Parser spaces the node keeps after an empty title, then the terminator.
    let tail = &input.as_bytes()[pos..span.1];
    let ws = tail.iter().take_while(|&&b| is_space(b)).count();
    assert!(tail[ws..].iter().all(|&b| b == b'\n' || b == b'\r'), "{ctx}: tail {tail:?}");
    assert!(ws == 0 || h.title.0 == h.title.1, "{ctx}: spaces after a title");
    rebuilt.push_str(&input[pos..span.1]);
    assert_eq!(rebuilt, slice(input, span), "{ctx}");
    assert_eq!(h.marker.map(|m| slice(input, m)), marker.as_deref(), "{ctx}");
    assert!(MARKERS.contains(&h.marker.map_or("TODO", |m| slice(input, m))), "{ctx}");
    assert_eq!(
        h.priority.map(|p| slice(input, p).to_string()),
        priority.as_ref().map(|p| format!("[#{p}]")),
        "{ctx}"
    );
    if let Some(prefix) = h.heading_prefix {
        let run = slice(input, prefix);
        assert!(!run.is_empty() && (run.bytes().all(|b| b == b'#') || run.bytes().all(|b| b == b'*')), "{ctx}");
    }
}

fn check_items(input: &str, items: &[ListItem], list: Span, exact: bool, ctx: &str) {
    for item in items {
        match item.checkbox_span {
            Some(c) => {
                assert!(exact, "{ctx}: checkbox span in an inexact body");
                assert!(list.0 <= c.0 && c.1 <= list.1, "{ctx}");
                let want = match item.checkbox {
                    Some(true) => ["[x]", "[X]"].contains(&slice(input, c)),
                    Some(false) => slice(input, c) == "[ ]",
                    None => false,
                };
                assert!(want, "{ctx}: {:?}", slice(input, c));
            }
            None => assert!(!exact || item.checkbox.is_none(), "{ctx}: exact item lost its checkbox"),
        }
        for block in &item.content {
            check_block(input, block, false, ctx);
        }
        check_items(input, &item.items, list, exact, ctx);
    }
}

/// `exact`: every enclosing container reads `children_exact_origin`, and no list-item
/// content encloses the block.
fn check_block(input: &str, block: &Block, exact: bool, ctx: &str) {
    match block {
        Block::Heading { head, .. } | Block::Bullet { head, .. } => {
            assert!(exact || head.is_none(), "{ctx}: head parts in an inexact body");
            check_head(input, block, ctx);
        }
        Block::Quote {
            children,
            children_exact_origin,
            ..
        }
        | Block::Custom {
            children,
            children_exact_origin,
            ..
        } => {
            check_literal(input, block, exact, ctx);
            assert!(exact || !children_exact_origin, "{ctx}: exact container in an inexact body");
            for child in children {
                check_block(input, child, exact && *children_exact_origin, ctx);
            }
        }
        Block::List { items, span } => {
            let list = span.unwrap_or(Span(0, input.len()));
            check_items(input, items, list, exact, ctx);
        }
        _ => check_literal(input, block, exact, ctx),
    }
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

#[test]
fn head_and_checkbox_parts_hold_on_generated_inputs() {
    let mut checked = 0usize;
    let mut with_parts = 0usize;
    for (input, format) in generated_cases() {
        let Some(projection) = lsdoc::__try_parse_format_v2(&input, &format) else {
            continue;
        };
        let ctx = format!("{format} {input:?}");
        for block in &projection.blocks {
            check_block(&input, block, true, &ctx);
            with_parts += usize::from(matches!(
                block,
                Block::Heading { head: Some(_), .. } | Block::Bullet { head: Some(_), .. }
            ));
        }
        checked += 1;
    }
    assert!(checked > 6000 && with_parts > 1000, "{checked} inputs, {with_parts} heads");
}

// ---- Cut 2: the physical break table and planning parts. ----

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
    // No close: no front matter, the lexer owns every line.
    assert_eq!(breaks("---\na\n", "md"), vec![(3, Lf), (5, Lf)]);
    // The table matches a plain line count of the input.
    for input in ["---\n---", "---\n\r---\r\n", "---\r\nk: v\r\n---tail\r"] {
        let want: Vec<_> = naive_breaks(input);
        assert_eq!(breaks(input, "md"), want, "{input:?}");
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

fn collect_inlines<'a>(inlines: &'a [Inline], out: &mut Vec<&'a Inline>) {
    for inline in inlines {
        out.push(inline);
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

fn collect_block_inlines<'a>(blocks: &'a [Block], out: &mut Vec<&'a Inline>) {
    for block in blocks {
        match block {
            Block::Paragraph { inline, .. }
            | Block::Heading { inline, .. }
            | Block::Bullet { inline, .. }
            | Block::FootnoteDef { inline, .. } => collect_inlines(inline, out),
            Block::Quote { children, .. } | Block::Custom { children, .. } => {
                collect_block_inlines(children, out)
            }
            Block::List { items, .. } => collect_item_inlines(items, out),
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
}

fn collect_item_inlines<'a>(items: &'a [ListItem], out: &mut Vec<&'a Inline>) {
    for item in items {
        collect_inlines(&item.name, out);
        collect_block_inlines(&item.content, out);
        collect_item_inlines(&item.items, out);
    }
}

/// `(keyword, timestamp)` slices of every published planning part, in source order.
fn plannings(input: &str, format: &str) -> Vec<(Span, Span)> {
    let blocks = lsdoc::parse(input, format);
    let mut inlines = Vec::new();
    collect_block_inlines(&blocks, &mut inlines);
    inlines
        .into_iter()
        .filter_map(|i| match i {
            Inline::Timestamp {
                planning: Some(PlanningParts { keyword, timestamp }),
                ..
            } => Some((*keyword, *timestamp)),
            _ => None,
        })
        .collect()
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
    let input = "x closed:  [2026-01-01 Thu]";
    for (k, t) in plannings(input, "md") {
        assert_eq!((slice(input, k), slice(input, t)), ("closed:", "[2026-01-01 Thu]"));
    }
    // A range is not a planning stamp; a clock is not one either.
    assert_eq!(plannings("SCHEDULED: <2026-11-19 Thu>--<2026-11-20 Fri>", "md"), vec![]);
    assert_eq!(plannings("CLOCK: [2026-11-19 Thu 10:00]--[2026-11-19 Thu 11:00] =>  1:00", "org"), vec![]);
    // After front matter, inside a quote and inside list content: absolute bytes.
    let input = "---\na: 1\n---\nDEADLINE: <2026-11-20 Fri>";
    assert_eq!(plannings(input, "md"), vec![(sp(13, 22), sp(23, 39))]);
    let input = "> SCHEDULED: <2026-11-19 Thu>";
    assert_eq!(plannings(input, "md"), vec![(sp(2, 12), sp(13, 29))]);
    let input = "* a\n  SCHEDULED: <2026-11-19 Thu>";
    assert_eq!(plannings(input, "md"), vec![(sp(6, 16), sp(17, 33))]);
}

const PLANNING_KEYWORDS: &[&str] = &["SCHEDULED:", "DEADLINE:", "CLOSED:"];

#[test]
fn planning_parts_hold_on_generated_inputs() {
    let mut with_parts = 0usize;
    let mut extra = Vec::new();
    for (k, kw) in PLANNING_KEYWORDS.iter().enumerate() {
        for format in ["md", "org"] {
            extra.push((format!("x {kw} <2026-0{}-1{k} Thu>\r\n> {kw} [2026-01-01]", k + 1), format.to_string()));
            extra.push((format!("- {kw} <2026-01-01 Thu 10:00 +1w>\n  + {kw} <2026-01-01>"), format.to_string()));
        }
    }
    for (input, format) in generated_cases().into_iter().chain(extra) {
        let ctx = format!("{format} {input:?}");
        let blocks = lsdoc::parse(&input, &format);
        let mut inlines = Vec::new();
        collect_block_inlines(&blocks, &mut inlines);
        for inline in inlines {
            let Inline::Timestamp {
                ts,
                span,
                planning: Some(p),
                ..
            } = inline
            else {
                continue;
            };
            with_parts += 1;
            let span = span.expect("a planning stamp has a span");
            assert!(span.0 <= p.keyword.0 && p.keyword.1 <= p.timestamp.0 && p.timestamp.1 <= span.1, "{ctx}: {p:?} in {span:?}");
            let kw = slice(&input, p.keyword);
            assert!(PLANNING_KEYWORDS.iter().any(|k| k.eq_ignore_ascii_case(kw)), "{ctx}: {kw:?}");
            assert!(kw[..kw.len() - 1].eq_ignore_ascii_case(ts), "{ctx}: {kw:?} for {ts}");
            let gap = &input.as_bytes()[p.keyword.1..p.timestamp.0];
            assert!(gap.iter().all(|&b| is_space(b)), "{ctx}: gap {gap:?}");
            let stamp = slice(&input, p.timestamp);
            let pair = (stamp.as_bytes()[0], stamp.as_bytes()[stamp.len() - 1]);
            assert!(matches!(pair, (b'<', b'>') | (b'[', b']')), "{ctx}: {stamp:?}");
        }
    }
    assert!(with_parts > 20, "{with_parts} planning stamps");
}

// ---- Cut 3: literal parts. ----

fn literal_of(block: &Block) -> Option<(Option<Span>, Option<LiteralParts>)> {
    match block {
        Block::Src { span, literal, .. }
        | Block::Example { span, literal, .. }
        | Block::Export { span, literal, .. }
        | Block::CommentBlock { span, literal, .. }
        | Block::DisplayedMath { span, literal, .. }
        | Block::Quote { span, literal, .. }
        | Block::Custom { span, literal, .. } => Some((*span, *literal)),
        _ => None,
    }
}

fn is_break(gap: &[u8]) -> bool {
    gap == b"\n" || gap == b"\r\n"
}

/// Delimited literal parts: ordered inside the node, the named gaps only between them, the
/// delimiter slices re-read as the tokens the parser accepted.
fn check_literal(input: &str, block: &Block, exact: bool, ctx: &str) {
    let Some((span, Some(l))) = literal_of(block) else {
        return;
    };
    assert!(exact, "{ctx}: literal parts in an inexact body: {block:?}");
    let span = span.expect("a literal with parts has a span");
    let b = input.as_bytes();
    let math = matches!(block, Block::DisplayedMath { .. });
    let lead = &b[span.0..l.opener.0];
    assert!(lead.iter().all(|&c| is_space(c)), "{ctx}: lead {lead:?}");
    let opener = slice(input, l.opener);
    let closer = slice(input, l.closer);
    let mut rebuilt = String::from(&input[span.0..l.opener.1]);
    if math {
        assert!(l.info.is_none(), "{ctx}");
        assert_eq!((opener, closer), ("$$", "$$"), "{ctx}");
        assert_eq!((l.opener.1, l.body.1), (l.body.0, l.closer.0), "{ctx}");
        let Block::DisplayedMath { text, .. } = block else { unreachable!() };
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
            assert!(trimmed[6..].len() >= opener.len() - 8 && trimmed.as_bytes()[6..6 + opener.len() - 8].eq_ignore_ascii_case(opener[8..].as_bytes()), "{ctx}: {opener:?} closed by {closer:?}");
        }
        assert!(!slice(input, info).contains(['\n', '\r']), "{ctx}");
        rebuilt.push_str(&input[info.0..l.body.0]);
        assert!(l.body.1 == l.closer.0 && l.body.0 <= l.body.1, "{ctx}");
        assert!(!closer.contains(['\n', '\r']), "{ctx}");
    }
    rebuilt.push_str(&input[l.body.0..l.closer.1]);
    // After the closer: its terminator and the folded blank lines, or nothing.
    let tail = &b[l.closer.1..span.1];
    assert!(tail.iter().all(|&c| c == b'\n' || c == b'\r'), "{ctx}: tail {tail:?}");
    rebuilt.push_str(&input[l.closer.1..span.1]);
    assert_eq!(rebuilt, slice(input, span), "{ctx}");
}

fn literal_at(input: &str, format: &str, path: &[usize]) -> Option<LiteralParts> {
    let blocks = lsdoc::parse(input, format);
    let mut level = &blocks[..];
    let mut block = None;
    for &k in path {
        let b = &level[k];
        block = Some(b);
        if let Block::Quote { children, .. } | Block::Custom { children, .. } = b {
            level = children;
        }
    }
    literal_of(block.unwrap()).unwrap_or_else(|| panic!("{input:?}: {blocks:?}")).1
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
    let blocks = lsdoc::parse("* a\n  ```\n  x\n  ```\n", "md");
    let Block::List { items, .. } = &blocks[0] else { panic!("{blocks:?}") };
    assert!(matches!(items[0].content[..], [_, Block::Src { literal: None, .. }] | [Block::Src { literal: None, .. }]), "{blocks:?}");
    // A container keeps its own parts though its body is rewritten.
    assert!(literal_at("#+BEGIN_NOTE\n  x\n#+END_NOTE\n", "md", &[0]).is_some());
}

#[test]
fn literal_parts_hold_on_generated_inputs() {
    fn count(blocks: &[Block], n: &mut usize) {
        for block in blocks {
            if let Some((_, Some(_))) = literal_of(block) {
                *n += 1;
            }
            if let Block::Quote { children, .. } | Block::Custom { children, .. } = block {
                count(children, n);
            }
        }
    }
    let mut checked = 0usize;
    let mut with_parts = 0usize;
    for (input, format) in generated_cases() {
        let Some(projection) = lsdoc::__try_parse_format_v2(&input, &format) else {
            continue;
        };
        let ctx = format!("{format} {input:?}");
        for block in &projection.blocks {
            check_block(&input, block, true, &ctx);
        }
        count(&projection.blocks, &mut with_parts);
        checked += 1;
    }
    assert!(checked > 6000 && with_parts > 300, "{checked} inputs, {with_parts} literals");
}
