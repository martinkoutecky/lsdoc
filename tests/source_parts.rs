//! Source parts (`lsdoc::parse_with_source_parts`): head parts, list-item checkboxes,
//! planning stamps and delimited-literal parts, each a field of the node it describes.
//! Parts exist only at the top level of the input: nothing inside a container, a list
//! item's content or text the parser rebuilt carries one. Every assertion runs on the
//! public parse, in the coordinates of the input given to the parser.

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

/// Every part of one tree in document order (a pre-order walk), each with its node's span.
#[derive(Debug, Default)]
struct Parts {
    heads: Vec<(Span, HeadParts)>,
    checkboxes: Vec<Span>,
    planning: Vec<(Span, PlanningParts)>,
    literals: Vec<(Span, LiteralParts)>,
}

fn literal_of(block: &Block) -> Option<LiteralParts> {
    match block {
        Block::Src { literal, .. }
        | Block::Example { literal, .. }
        | Block::Export { literal, .. }
        | Block::CommentBlock { literal, .. }
        | Block::DisplayedMath { literal, .. }
        | Block::Quote { literal, .. }
        | Block::Custom { literal, .. } => literal.as_deref().copied(),
        _ => None,
    }
}

impl Parts {
    fn of(blocks: &[Block]) -> Parts {
        let mut p = Parts::default();
        p.blocks(blocks);
        p
    }

    fn blocks(&mut self, blocks: &[Block]) {
        for block in blocks {
            self.block(block);
        }
    }

    fn block(&mut self, block: &Block) {
        let span = block_span(block).unwrap_or(Span(usize::MAX, usize::MAX));
        if let Block::Heading { head: Some(h), .. } | Block::Bullet { head: Some(h), .. } = block {
            self.heads.push((span, **h));
        }
        if let Some(l) = literal_of(block) {
            self.literals.push((span, l));
        }
        let mut stamps = Vec::new();
        block_inlines(block, &mut stamps);
        self.stamps(&stamps);
        match block {
            Block::Quote { children, .. } | Block::Custom { children, .. } => self.blocks(children),
            Block::List { items, .. } => self.items(items),
            _ => {}
        }
    }

    fn items(&mut self, items: &[ListItem]) {
        for item in items {
            if let Some(c) = &item.checkbox_span {
                self.checkboxes.push(**c);
            }
            let mut stamps = Vec::new();
            collect_inlines(&item.name, &mut stamps);
            self.stamps(&stamps);
            self.blocks(&item.content);
            self.items(&item.items);
        }
    }

    fn stamps(&mut self, stamps: &[&Inline]) {
        for stamp in stamps {
            if let Inline::Timestamp {
                span,
                planning: Some(p),
                ..
            } = stamp
            {
                self.planning
                    .push((span.unwrap_or(Span(usize::MAX, usize::MAX)), **p));
            }
        }
    }

    fn len(&self) -> usize {
        self.heads.len() + self.checkboxes.len() + self.planning.len() + self.literals.len()
    }

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn head(&self, span: Span) -> Option<&HeadParts> {
        self.heads.iter().find(|(s, _)| *s == span).map(|(_, h)| h)
    }
}

/// The parse with parts; its blocks are `parse()`'s apart from the part fields, and
/// `parse()` itself carries no part.
fn parse(input: &str, format: &str) -> (Vec<Block>, Parts) {
    let blocks = lsdoc::parse_with_source_parts(input, format);
    let plain = lsdoc::parse(input, format);
    assert_eq!(
        lsdoc::blocks_to_json(&blocks).unwrap(),
        lsdoc::blocks_to_json(&plain).unwrap(),
        "{input:?}: the blocks are parse()'s"
    );
    let none = Parts::of(&plain);
    assert!(none.is_empty(), "{input:?}: parse() carries parts {none:?}");
    let parts = Parts::of(&blocks);
    (blocks, parts)
}

// ---- Node sizes: a node without parts pays at most one pointer. ----

#[test]
fn node_sizes() {
    // Before parts (0b498d3) on x86_64: Block 144, ListItem 88, Inline 176 bytes. A heading's
    // pointer makes `Heading` as large as `Directive`, so the tag no longer hides in a
    // niche (+8); a timestamp's pointer fits in the space `Inline` already takes.
    assert_eq!(std::mem::size_of::<Block>(), 152);
    assert_eq!(std::mem::size_of::<ListItem>(), 96);
    assert_eq!(std::mem::size_of::<Inline>(), 176);
}

// ---- The JSON contract: populated parts are not serialized. ----

#[test]
fn serde_json_of_a_tree_with_parts_is_the_plain_trees() {
    let tail = "+ [x] item\n```js\nx\n```\n$$m$$\n#+BEGIN_NOTE\nn\n#+END_NOTE\np DEADLINE: <2026-01-02 Fri>\n";
    for (format, head) in [
        (
            "md",
            "---\nk: v\n---\n# TODO [#A] h SCHEDULED: <2026-01-01 Thu>\n",
        ),
        ("org", "* TODO [#A] h\n"),
    ] {
        let input = &format!("{head}{tail}");
        let (blocks, parts) = parse(input, format);
        let all = [
            parts.heads.len(),
            parts.checkboxes.len(),
            parts.planning.len(),
            parts.literals.len(),
        ];
        assert!(all.iter().all(|&n| n > 0), "{format}: {parts:?}");
        let plain = lsdoc::parse(input, format);
        assert_eq!(
            serde_json::to_value(&blocks).unwrap(),
            serde_json::to_value(&plain).unwrap(),
            "{format}"
        );
    }
}

// ---- Head parts (a root head: marker, priority, title). ----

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
    *parts
        .head(span)
        .unwrap_or_else(|| panic!("{input:?}: no head parts for {span:?}"))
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
    assert_eq!(
        head_of("## Title", "md"),
        head(Some((0, 2)), None, None, (3, 8))
    );
    // A plain dash has no heading prefix; marker and priority are the tokens.
    let input = "  - DONE [#B] x\n";
    let h = head_of(input, "md");
    assert_eq!(h, head(None, Some((4, 8)), Some((9, 13)), (14, 15)));
    assert_eq!(slice(input, h.marker.unwrap()), "DONE");
    assert_eq!(slice(input, h.priority.unwrap()), "[#B]");
    // An ATX run after the dash is the heading prefix.
    assert_eq!(
        head_of("- ## T", "md"),
        head(Some((2, 4)), None, None, (5, 6))
    );
    // `- TODO` at EOF accepts the marker; with a terminator the marker needs a space.
    assert_eq!(
        head_of("- TODO", "md"),
        head(None, Some((2, 6)), None, (6, 6))
    );
    assert_eq!(head_of("- TODO\n", "md"), head(None, None, None, (2, 6)));
    // CRLF: the title stops before the terminator.
    assert_eq!(
        head_of("- TODO x\r\n", "md"),
        head(None, Some((2, 6)), None, (7, 8))
    );
}

#[test]
fn org_head_parts() {
    let h = head_of("** TODO x :tag:\n", "org");
    assert_eq!(h, head(Some((0, 2)), Some((3, 7)), None, (8, 15)));
    // Marker and priority accepted, then a link right after `]`: an empty title at the
    // boundary, and the rest of the line is a paragraph.
    let input = "* TODO [#A][[Page]] high-priority task\n";
    let (blocks, parts) = parse(input, "org");
    assert!(
        matches!(
            blocks[0],
            Block::Bullet {
                span: Some(Span(0, 11)),
                ..
            }
        ),
        "{blocks:?}"
    );
    assert_eq!(
        parts.head(sp(0, 11)),
        Some(&head(Some((0, 1)), Some((2, 6)), Some((7, 11)), (11, 11)))
    );
    assert!(matches!(blocks[1], Block::Paragraph { .. }), "{blocks:?}");
    // A directive on the headline's line: empty title where the directive starts.
    let input = "* #+TITLE: x\n";
    let (blocks, _) = parse(input, "org");
    assert_eq!(
        head_of(input, "org"),
        head(Some((0, 1)), None, None, (2, 2))
    );
    assert!(matches!(blocks[1], Block::Directive { .. }), "{blocks:?}");
}

#[test]
fn an_empty_title_before_a_tail_sits_where_the_tail_starts() {
    // `-   ` then a line: the spaces start the paragraph, not the bullet.
    let (blocks, parts) = parse("-   \n]!\n", "md");
    assert!(
        matches!(
            blocks[0],
            Block::Bullet {
                span: Some(Span(0, 1)),
                ..
            }
        ),
        "{blocks:?}"
    );
    assert_eq!(parts.head(sp(0, 1)).unwrap().title, sp(1, 1));
}

#[test]
fn an_empty_bullet_before_a_fence_gains_no_title_bytes() {
    let input = "- \n```\nx\n```\n";
    let (blocks, parts) = parse(input, "md");
    let Block::Bullet {
        span: Some(span), ..
    } = blocks[0]
    else {
        panic!("{blocks:?}")
    };
    let h = parts.head(span).unwrap();
    assert_eq!(h.title.0, h.title.1, "{blocks:?}");
    assert!(span.0 <= h.title.0 && h.title.1 <= span.1);
}

#[test]
fn head_parts_after_front_matter_are_source_bytes() {
    let input = "---\ntitle: x\n---\n# h\n";
    assert_eq!(
        head_of(input, "md"),
        head(Some((17, 18)), None, None, (19, 20))
    );
}

// ---- Checkboxes (a top-level item of a root list). ----

/// The top-level items of the root lists, with their checkbox spans.
fn root_checkboxes(input: &str, format: &str) -> Vec<(Option<bool>, Option<Span>)> {
    let (blocks, _) = parse(input, format);
    let mut out = Vec::new();
    for block in &blocks {
        if let Block::List { items, .. } = block {
            out.extend(
                items
                    .iter()
                    .map(|i| (i.checkbox, i.checkbox_span.as_deref().copied())),
            );
        }
    }
    out
}

#[test]
fn checkbox_spans() {
    // Immediately followed by text.
    assert_eq!(
        root_checkboxes("+ [X]text", "md"),
        [(Some(true), Some(sp(2, 5)))]
    );
    assert_eq!(
        root_checkboxes("+ [X]text", "org"),
        [(Some(true), Some(sp(2, 5)))]
    );
    // Ordered and unordered items, each in its own line.
    let input = "* [ ] a\n2. [x] b\n";
    assert_eq!(
        root_checkboxes(input, "md"),
        [
            (Some(false), Some(sp(2, 5))),
            (Some(true), Some(sp(11, 14)))
        ]
    );
    let input = "- [ ] a\n+ [X] b\n";
    assert_eq!(
        root_checkboxes(input, "org"),
        [
            (Some(false), Some(sp(2, 5))),
            (Some(true), Some(sp(10, 13)))
        ]
    );
    assert_eq!(
        root_checkboxes(&crlf(input), "org")[1],
        (Some(true), Some(sp(11, 14)))
    );
    assert_eq!(
        root_checkboxes(&crlf("+ [x] a\n+ [ ] b\n"), "md")[1],
        (Some(false), Some(sp(11, 14)))
    );
    // A checkbox that leaves an empty body is no list item; a Markdown dash is a bullet
    // whose title holds the token.
    assert!(root_checkboxes("* [ ]", "md").is_empty());
    assert!(root_checkboxes("- [ ] x", "md").is_empty());
    assert_eq!(head_of("- [ ] x", "md").title, sp(2, 7));
}

// ---- Nothing below the top level carries a part. ----

/// Containers around every part kind, and the shapes on which a body's exactness used to be
/// answered wrongly: a clean container beside a de-indented sibling (with and without a
/// later fence), a list as a container's whole body, stamps in property and drawer lines.
#[test]
fn nothing_inside_a_container_carries_parts() {
    let stamp = "SCHEDULED: <2026-11-19 Thu>";
    for format in ["md", "org"] {
        let lists: &[&str] = if format == "md" {
            &["1. [x]", "+ [X]", "* [ ]"]
        } else {
            &["1. [x]", "+ [X]", "- [ ]"]
        };
        let mut bodies: Vec<String> = lists.iter().map(|l| format!("{l} x\n")).collect();
        bodies.extend([
            format!("# TODO [#A] h {stamp}\n"),
            format!("{stamp}\n"),
            "```\nx\n```\n".into(),
            "#+BEGIN_SRC c\nx\n#+END_SRC\n".into(),
            "$$m$$\n".into(),
            "#+BEGIN_C\nq\n#+END_C\n".into(),
            format!("prop:: {stamp}\n"),
            format!(":NAME:\n{stamp}\n:END:\n"),
            format!(":PROPERTIES:\n:foo: {stamp}\n:END:\n"),
            format!(":PROPERTIES:\n:foo: DEADLINE: <2026-11-19 Thu>\n:END:\n"),
        ]);
        for body in &bodies {
            for (outer, inner) in [("NOTE", "QUOTE"), ("QUOTE", "NOTE")] {
                for input in [
                    format!("#+BEGIN_{outer}\n{body}#+END_{outer}\n"),
                    format!("#+BEGIN_{outer}\n#+BEGIN_{inner}\n{body}#+END_{inner}\n#+BEGIN_B\n  x\n#+END_B\n#+END_{outer}\n"),
                    format!("#+BEGIN_{outer}\n#+BEGIN_{inner}\n{body}#+END_{inner}\n#+BEGIN_B\n\tx\n#+END_B\n#+END_{outer}\n"),
                    format!("#+BEGIN_{outer}\n#+BEGIN_{inner}\n{body}#+END_{inner}\n#+BEGIN_B\n  x\n#+END_B\n```\nf\n```\n#+END_{outer}\n"),
                    format!("> {}", body.replace('\n', "\n> ")),
                ] {
                    let (blocks, parts) = parse(&input, format);
                    let mut inside = Parts::default();
                    for block in &blocks {
                        if let Block::Quote { children, .. } | Block::Custom { children, .. } = block {
                            inside.blocks(children);
                        }
                    }
                    assert!(inside.is_empty(), "{format} {input:?}: {inside:?} in {blocks:?}");
                    // The root container keeps its own opener and closer, the only part.
                    if input.starts_with("#+") {
                        assert!(matches!(&blocks[..], [b] if literal_of(b).is_some()), "{format} {input:?}: {blocks:?}");
                        assert_eq!(parts.len(), 1, "{format} {input:?}: {parts:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn nothing_in_a_list_items_content_carries_parts() {
    for (format, input) in [
        ("md", "$$x$$tail\n+ $$z$$\n"),
        ("md", "$$x$$\n* $$x$$\n"),
        ("md", "```\nx\n```\n* i\n  ```\n  x\n  ```\n"),
        ("md", "* a\n  SCHEDULED: <2026-01-01 Thu>\n"),
        (
            "org",
            "#+BEGIN_SRC c\nx\n#+END_SRC\n- i\n  #+BEGIN_SRC c\n  x\n  #+END_SRC\n",
        ),
        ("org", "$$x$$\n+ $$x$$\n"),
        ("org", "- a\n  SCHEDULED: <2026-01-01 Thu>\n"),
    ] {
        let (blocks, _) = parse(input, format);
        let ctx = format!("{format} {input:?}: {blocks:?}");
        let Some(Block::List { items, .. }) =
            blocks.iter().find(|b| matches!(b, Block::List { .. }))
        else {
            panic!("{ctx}")
        };
        let mut all = Parts::default();
        for item in items {
            all.blocks(&item.content);
        }
        assert!(all.is_empty(), "{ctx}");
    }
}

// ---- The break table. ----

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
    assert_eq!(
        breaks("a\r\nb\rc\nlast", "md"),
        vec![(1, CrLf), (4, Cr), (6, Lf)]
    );
    assert_eq!(
        breaks("a\r\nb\rc\nlast", "org"),
        vec![(1, CrLf), (4, Cr), (6, Lf)]
    );
    assert_eq!(breaks("", "md"), vec![]);
    assert_eq!(breaks("x\n", "md"), vec![(1, Lf)]);
    assert_eq!(breaks("\r\r\n\n", "md"), vec![(0, Cr), (1, CrLf), (3, Lf)]);
    // Breaks inside block bodies are root lines too.
    assert_eq!(
        breaks("> q\n```\nx\r\n```\n", "md"),
        vec![(3, Lf), (7, Lf), (9, CrLf), (14, Lf)]
    );
}

#[test]
fn break_table_covers_front_matter() {
    use LineBreakKind::{Cr, CrLf, Lf};
    // The prefix (opener through the closing `---`) and the tail, in one source order.
    let input = "---\na: 1\rb: 2\n---\n- x\n";
    assert_eq!(
        breaks(input, "md"),
        vec![(3, Lf), (8, Cr), (13, Lf), (17, Lf), (21, Lf)]
    );
    assert_eq!(
        breaks(&crlf("---\na: 1\n---\nx\n"), "md"),
        vec![(3, CrLf), (9, CrLf), (14, CrLf), (17, CrLf)]
    );
    // No close: no front matter; the close walk's records are the table.
    assert_eq!(breaks("---\na\n", "md"), vec![(3, Lf), (5, Lf)]);
    // The table matches a plain line count of the input.
    for input in [
        "---\n---",
        "---\n\r---\r\n",
        "---\r\nk: v\r\n---tail\r",
        "---\na\rb\r\nc",
        "---\r\n",
    ] {
        for format in ["md", "org"] {
            assert_eq!(
                breaks(input, format),
                naive_breaks(input),
                "{format} {input:?}"
            );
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

// ---- Planning parts (a planning line under a root head and in a root paragraph; a
// planning stamp in a root heading title). ----

fn plannings(input: &str, format: &str) -> Vec<(Span, Span)> {
    let (_, parts) = parse(input, format);
    parts
        .planning
        .iter()
        .map(|(_, p)| (p.keyword, p.timestamp))
        .collect()
}

/// The stamp at the first `keyword` of `input`, as (keyword, timestamp) spans.
fn stamp_at(input: &str, keyword: &str, stamp_len: usize) -> (Span, Span) {
    let at = input.find(keyword).unwrap();
    let ts = at + keyword.len() + 1;
    (sp(at, at + keyword.len()), sp(ts, ts + stamp_len))
}

#[test]
fn planning_in_a_root_paragraph() {
    for format in ["md", "org"] {
        let input = "SCHEDULED: <2026-11-19 Thu> DEADLINE: <2026-11-20 Fri> tail";
        assert_eq!(
            plannings(input, format),
            vec![(sp(0, 10), sp(11, 27)), (sp(28, 37), sp(38, 54))],
            "{format}"
        );
        // A planning line inside a paragraph, and a stamp across an LF.
        let input = "p\nSCHEDULED: <2026-11-19 Thu>\n";
        assert_eq!(
            plannings(input, format),
            vec![stamp_at(input, "SCHEDULED:", 16)],
            "{format}"
        );
        let input = "SCHEDULED: <2026-06-20\n Sat>";
        assert_eq!(
            plannings(input, format),
            vec![(sp(0, 10), sp(11, 28))],
            "{format}"
        );
        // Keyword spelling and spacing are the input's.
        let input = "x cLOSed:  [2026-01-01 Thu]";
        assert_eq!(
            plannings(input, format),
            vec![(sp(2, 9), sp(11, 27))],
            "{format}"
        );
        // After front matter (Markdown only has it).
        if format == "md" {
            let input = "---\na: 1\n---\nDEADLINE: <2026-11-20 Fri>";
            assert_eq!(plannings(input, format), vec![(sp(13, 22), sp(23, 39))]);
        }
        // A range is not a planning stamp; a clock is not one either.
        assert_eq!(
            plannings("SCHEDULED: <2026-11-19 Thu>--<2026-11-20 Fri>", format),
            vec![]
        );
    }
    assert_eq!(
        plannings(
            "CLOCK: [2026-11-19 Thu 10:00]--[2026-11-19 Thu 11:00] =>  1:00",
            "org"
        ),
        vec![]
    );
}

#[test]
fn planning_line_under_a_root_head() {
    for (format, heads) in [
        ("md", &["# h", "## TODO h", "- h", "- DONE [#A] h"][..]),
        ("org", &["* h", "** TODO h"][..]),
    ] {
        for head in heads {
            for keyword in ["SCHEDULED:", "DEADLINE:", "CLOSED:"] {
                let input = format!("{head}\n{keyword} <2026-11-19 Thu>\n");
                let (blocks, _) = parse(&input, format);
                assert_eq!(
                    plannings(&input, format),
                    vec![stamp_at(&input, keyword, 16)],
                    "{format} {input:?}: {blocks:?}"
                );
            }
        }
    }
}

#[test]
fn planning_in_a_root_heading_title() {
    for (format, heads) in [
        ("md", &["# h ", "## TODO h ", "- h ", "- DONE [#A] "][..]),
        ("org", &["* h ", "** TODO [#B] h "][..]),
    ] {
        for head in heads {
            let input = format!("{head}SCHEDULED: <2026-11-19 Thu>\n");
            let (blocks, parts) = parse(&input, format);
            let ctx = format!("{format} {input:?}: {blocks:?}");
            assert!(
                matches!(blocks[0], Block::Heading { .. } | Block::Bullet { .. }),
                "{ctx}"
            );
            assert_eq!(
                plannings(&input, format),
                vec![stamp_at(&input, "SCHEDULED:", 16)],
                "{ctx}"
            );
            // The stamp lies in the head's title.
            let title = parts.heads[0].1.title;
            assert!(
                title.0 <= parts.planning[0].1.keyword.0
                    && parts.planning[0].1.timestamp.1 <= title.1,
                "{ctx}"
            );
        }
    }
}

/// Stamps in text the parser rebuilt or reads as a body have no planning part.
#[test]
fn no_planning_below_the_top_level() {
    let stamp = "SCHEDULED: <2026-01-01 Thu>";
    for format in ["md", "org"] {
        for input in [
            format!("> {stamp}\n"),
            format!("1. [x] {stamp}\n"),
            format!("{} a\n  {stamp}\n", if format == "md" { "*" } else { "-" }),
            format!("#+BEGIN_NOTE\n{stamp}\n#+END_NOTE\n"),
            format!("#+BEGIN_QUOTE\n  {stamp}\n#+END_QUOTE\n"),
            format!("#+BEGIN_NOTE\r\n{stamp}\r\n# h\r\n#+END_NOTE\r\n"),
            format!("#+BEGIN_NOTE\n# h {stamp}\n#+END_NOTE\n"),
        ] {
            let (blocks, parts) = parse(&input, format);
            assert!(parts.planning.is_empty(), "{format} {input:?}: {blocks:?}");
        }
    }
}

// ---- Literal parts (a fence, a `#+BEGIN_SRC`-family block and display math as a root
// block and after a root prefix; a root container's opener and closer). ----

fn root_literal(input: &str, format: &str, k: usize) -> Option<LiteralParts> {
    let (blocks, _) = parse(input, format);
    literal_of(
        blocks
            .get(k)
            .unwrap_or_else(|| panic!("{input:?}: {blocks:?}")),
    )
}

fn lit(
    opener: (usize, usize),
    info: Option<(usize, usize)>,
    body: (usize, usize),
    closer: (usize, usize),
) -> Option<LiteralParts> {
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
    for format in ["md", "org"] {
        assert_eq!(
            root_literal("```js\nx\n```\n", format, 0),
            lit((0, 3), Some((3, 5)), (6, 8), (8, 11)),
            "{format}"
        );
        assert_eq!(
            root_literal("```\r\nx\r\n```", format, 0),
            lit((0, 3), Some((3, 3)), (5, 8), (8, 11)),
            "{format}"
        );
        assert_eq!(
            root_literal("```\n```\n", format, 0),
            lit((0, 3), Some((3, 3)), (4, 4), (4, 7)),
            "{format}"
        );
    }
    // A fourth backtick is info; a tilde closer with a suffix closes it; blanks fold after.
    assert_eq!(
        root_literal("  ````js\nx\n~~~ tail\n\n", "md", 0),
        lit((2, 5), Some((5, 8)), (9, 11), (11, 19))
    );
}

#[test]
fn begin_block_parts() {
    for format in ["md", "org"] {
        let input = "#+BEGIN_SRC clojure\n(+ 1)\n#+END_SRC\n";
        assert_eq!(
            root_literal(input, format, 0),
            lit((0, 11), Some((11, 19)), (20, 26), (26, 35)),
            "{format}"
        );
        let input = "#+begin_comment\nx\n  #+end_comment\n";
        assert_eq!(
            root_literal(input, format, 0),
            lit((0, 15), Some((15, 15)), (16, 18), (18, 33)),
            "{format}"
        );
    }
    // The closer matches on the name prefix and keeps its suffix.
    let input = "#+BEGIN_EXAMPLE\nx\n#+END_EXAMPLE_EXTRA\n";
    assert_eq!(
        root_literal(input, "org", 0),
        lit((0, 15), Some((15, 15)), (16, 18), (18, 37))
    );
    let input = "#+BEGIN_EXPORT html\n<b/>\n#+END_EXPORT";
    assert_eq!(
        root_literal(input, "org", 0),
        lit((0, 14), Some((14, 19)), (20, 25), (25, 37))
    );
}

#[test]
fn display_math_parts() {
    for format in ["md", "org"] {
        assert_eq!(
            root_literal("$$x$$", format, 0),
            lit((0, 2), None, (2, 3), (3, 5)),
            "{format}"
        );
        assert_eq!(
            root_literal("$$a\nb$$ $$c$$\n", format, 1),
            lit((8, 10), None, (10, 11), (11, 13)),
            "{format}"
        );
    }
    assert_eq!(
        root_literal("$$$$\n", "md", 0),
        lit((0, 2), None, (2, 2), (2, 4))
    );
}

#[test]
fn root_container_parts() {
    for format in ["md", "org"] {
        let input = "#+BEGIN_NOTE\nx\n#+END_NOTE\n";
        assert_eq!(
            root_literal(input, format, 0),
            lit((0, 12), Some((12, 12)), (13, 15), (15, 25)),
            "{format}"
        );
        let input = "#+BEGIN_QUOTE\n#+END_QUOTE\n";
        assert_eq!(
            root_literal(input, format, 0),
            lit((0, 13), Some((13, 13)), (14, 14), (14, 25)),
            "{format}"
        );
        // A de-indented or CRLF body: the opener and closer lines are still top level.
        let input = "#+BEGIN_NOTE\n  x\n#+END_NOTE\n";
        assert_eq!(
            root_literal(input, format, 0),
            lit((0, 12), Some((12, 12)), (13, 17), (17, 27)),
            "{format}"
        );
        let input = crlf("#+BEGIN_QUOTE\nx\n#+END_QUOTE\n");
        assert_eq!(
            root_literal(&input, format, 0),
            lit((0, 13), Some((13, 13)), (15, 18), (18, 29)),
            "{format}"
        );
        // Nested: the root container's own parts only.
        let input = "#+BEGIN_A\n#+BEGIN_B\nx\n#+END_B\n#+END_A\n";
        assert_eq!(
            root_literal(input, format, 0),
            lit((0, 9), Some((9, 9)), (10, 30), (30, 37)),
            "{format}"
        );
        let (blocks, parts) = parse(input, format);
        assert_eq!(parts.len(), 1, "{format}: {blocks:?}");
        // A `>` quote is no delimited literal.
        assert_eq!(root_literal("> x\n", "md", 0), None);
    }
}

/// A literal right after a block prefix (`- `, `## `, Org `* `) has its parts, as at the
/// root.
#[test]
fn literals_after_a_block_prefix() {
    let bodies = [
        ("```js\nx\n```\n", "```", "```"),
        ("~~~\nx\n~~~\n", "~~~", "~~~"),
        ("#+BEGIN_SRC js\nx\n#+END_SRC\n", "#+BEGIN_SRC", "#+END_SRC"),
        (
            "#+BEGIN_EXAMPLE\nx\n#+END_EXAMPLE\n",
            "#+BEGIN_EXAMPLE",
            "#+END_EXAMPLE",
        ),
        (
            "#+BEGIN_EXPORT html\nx\n#+END_EXPORT\n",
            "#+BEGIN_EXPORT",
            "#+END_EXPORT",
        ),
        (
            "#+BEGIN_COMMENT\nx\n#+END_COMMENT\n",
            "#+BEGIN_COMMENT",
            "#+END_COMMENT",
        ),
        ("$$x$$\n", "$$", "$$"),
    ];
    for (format, prefixes) in [("md", &["- ", "## "][..]), ("org", &["* "][..])] {
        for prefix in prefixes {
            for (body, opener, closer) in bodies {
                let input = format!("{prefix}{body}");
                let (blocks, parts) = parse(&input, format);
                let ctx = format!("{format} {input:?}: {blocks:?} {parts:?}");
                let block = blocks
                    .iter()
                    .skip(1)
                    .find(|b| block_span(b).is_some())
                    .expect(&ctx);
                let l = literal_of(block).expect(&ctx);
                assert_eq!(l.opener.0, prefix.len(), "{ctx}");
                assert_eq!(slice(&input, l.opener), opener, "{ctx}");
                assert_eq!(slice(&input, l.closer), closer, "{ctx}");
            }
        }
        // Two math nodes then a tail: both have parts.
        let input = format!("{} $$x$$ $$y$$ tail\n", prefixes[0].trim_end());
        let (blocks, parts) = parse(&input, format);
        let math: Vec<&Block> = blocks
            .iter()
            .filter(|b| matches!(b, Block::DisplayedMath { .. }))
            .collect();
        assert_eq!(math.len(), 2, "{blocks:?}");
        for b in math {
            let l = literal_of(b).unwrap_or_else(|| panic!("{input:?} {blocks:?} {parts:?}"));
            assert_eq!(
                (slice(&input, l.opener), slice(&input, l.closer)),
                ("$$", "$$")
            );
        }
    }
}

#[test]
fn entries_without_parts_carry_none() {
    let input =
        "SCHEDULED: <2026-01-01 Thu>\n# h\n+ [x] i\n```\nx\n```\n#+BEGIN_NOTE\nx\n#+END_NOTE\n";
    for format in ["md", "org"] {
        let legacy = lsdoc::__parse_format_legacy(input, format).blocks;
        assert!(Parts::of(&legacy).is_empty(), "{format}: {legacy:?}");
        let projected = lsdoc::parse_format(input, format).blocks;
        assert!(Parts::of(&projected).is_empty(), "{format}: {projected:?}");
        let mut stamps = Vec::new();
        let inline = lsdoc::inline(input, format);
        collect_inlines(&inline, &mut stamps);
        assert!(
            !stamps.is_empty()
                && stamps
                    .iter()
                    .all(|s| matches!(s, Inline::Timestamp { planning: None, .. }))
        );
    }
}

// ---- The cost of parts: one allocation per part, none in nested bodies. ----

mod counting {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    pub struct Counting;

    thread_local! {
        static COUNT: Cell<u64> = const { Cell::new(0) };
    }

    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let _ = COUNT.try_with(|c| c.set(c.get() + 1));
            System.alloc(layout)
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            System.dealloc(ptr, layout)
        }
        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            let _ = COUNT.try_with(|c| c.set(c.get() + 1));
            System.realloc(ptr, layout, new_size)
        }
    }

    /// Allocation calls (allocations and reallocations) made by this thread.
    pub fn count() -> u64 {
        COUNT.with(Cell::get)
    }
}

#[global_allocator]
static ALLOC: counting::Counting = counting::Counting;

/// `f`'s allocation calls on this thread, with its result.
fn allocations<T>(f: impl FnOnce() -> T) -> (u64, T) {
    let before = counting::count();
    let out = f();
    (counting::count() - before, out)
}

/// `d` nested callouts with distinct names, a planning stamp before each child, a closed
/// fence at the bottom (the fence sends every level's body through the fallback).
fn nested_callouts_stamps_fence(d: usize) -> String {
    let mut s = String::new();
    for k in 0..d {
        s.push_str(&format!("#+BEGIN_N{k:04}\nSCHEDULED: <2026-01-01 Thu>\n"));
    }
    s.push_str("```\nx\n```\n");
    for k in (0..d).rev() {
        s.push_str(&format!("#+END_N{k:04}\n"));
    }
    s
}

#[test]
fn parts_allocate_one_box_each() {
    for format in ["md", "org"] {
        for d in [8, 16, 32, 64] {
            let input = nested_callouts_stamps_fence(d);
            let (plain, blocks) = allocations(|| lsdoc::parse(&input, format));
            drop(blocks);
            let (with, blocks) = allocations(|| lsdoc::parse_with_source_parts(&input, format));
            let parts = Parts::of(&blocks).len() as u64;
            assert_eq!(
                parts, 1,
                "{format} depth {d}: only the root container has parts"
            );
            assert_eq!(
                with,
                plain + parts,
                "{format} depth {d}: {plain} plain, {with} with parts"
            );
        }
    }
    // The same on a mix of root parts.
    let input = "# TODO h SCHEDULED: <2026-01-01 Thu>\n+ [x] i\n```\nx\n```\n$$m$$\n#+BEGIN_NOTE\nn\n#+END_NOTE\n";
    let (plain, _) = allocations(|| lsdoc::parse(input, "md"));
    let (with, blocks) = allocations(|| lsdoc::parse_with_source_parts(input, "md"));
    let parts = Parts::of(&blocks).len() as u64;
    assert!(parts >= 6, "{blocks:?}");
    assert_eq!(with, plain + parts);
}

// ---- Generated inputs: every part re-reads in the input, and none is below the top level. ----

const MARKERS: &[&str] = &[
    "TODO",
    "DOING",
    "WAITING",
    "WAIT",
    "DONE",
    "CANCELED",
    "CANCELLED",
    "STARTED",
    "IN-PROGRESS",
    "NOW",
    "LATER",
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

/// The top level of one parse: the root blocks, the items of root lists (their lines are
/// read from the input) with their stamps, and everything below (`below`), which must
/// carry no part.
#[derive(Default)]
struct TopLevel<'a> {
    blocks: Vec<&'a Block>,
    stamps: Vec<&'a Inline>,
    /// (item, whether it is a top-level item of its list).
    items: Vec<(&'a ListItem, bool)>,
    below: Parts,
}

fn top_level(blocks: &[Block]) -> TopLevel<'_> {
    fn items<'a>(level: &'a [ListItem], top: bool, t: &mut TopLevel<'a>) {
        for item in level {
            t.items.push((item, top));
            collect_inlines(&item.name, &mut t.stamps);
            t.below.blocks(&item.content);
            items(&item.items, false, t);
        }
    }
    let mut t = TopLevel::default();
    for block in blocks {
        t.blocks.push(block);
        block_inlines(block, &mut t.stamps);
        match block {
            Block::Quote { children, .. } | Block::Custom { children, .. } => {
                t.below.blocks(children)
            }
            Block::List { items: it, .. } => items(it, true, &mut t),
            _ => {}
        }
    }
    t
}

fn check_head(input: &str, block: &Block, h: &HeadParts, ctx: &str) {
    let (Block::Heading {
        span,
        marker,
        priority,
        ..
    }
    | Block::Bullet {
        span,
        marker,
        priority,
        ..
    }) = block
    else {
        unreachable!()
    };
    let span = span.unwrap();
    let parts: Vec<Span> = [h.heading_prefix, h.marker, h.priority, Some(h.title)]
        .into_iter()
        .flatten()
        .collect();
    // In order, disjoint, inside the node; gaps are layout: indentation and the dash
    // before the first part, parser spaces between parts, a line terminator after the title.
    let mut rebuilt = String::new();
    let mut pos = span.0;
    for (k, p) in parts.iter().enumerate() {
        assert!(
            pos <= p.0 && p.0 <= p.1 && p.1 <= span.1,
            "{ctx}: {h:?} in {span:?}"
        );
        let gap = &input.as_bytes()[pos..p.0];
        if k == 0 {
            assert!(
                gap.iter().all(|&b| is_space(b) || b == b'-'),
                "{ctx}: lead {gap:?}"
            );
        } else {
            assert!(gap.iter().all(|&b| is_space(b)), "{ctx}: gap {gap:?}");
        }
        rebuilt.push_str(&input[pos..p.1]);
        pos = p.1;
    }
    let tail = &input.as_bytes()[pos..span.1];
    let ws = tail.iter().take_while(|&&b| is_space(b)).count();
    assert!(
        tail[ws..].iter().all(|&b| b == b'\n' || b == b'\r'),
        "{ctx}: tail {tail:?}"
    );
    assert!(
        ws == 0 || h.title.0 == h.title.1,
        "{ctx}: spaces after a title"
    );
    rebuilt.push_str(&input[pos..span.1]);
    assert_eq!(rebuilt, slice(input, span), "{ctx}");
    assert_eq!(
        h.marker.map(|m| slice(input, m)),
        marker.as_deref(),
        "{ctx}"
    );
    assert!(
        MARKERS.contains(&h.marker.map_or("TODO", |m| slice(input, m))),
        "{ctx}"
    );
    assert_eq!(
        h.priority.map(|p| slice(input, p).to_string()),
        priority.as_ref().map(|p| format!("[#{p}]")),
        "{ctx}"
    );
    if let Some(prefix) = h.heading_prefix {
        let run = slice(input, prefix);
        assert!(
            !run.is_empty() && (run.bytes().all(|b| b == b'#') || run.bytes().all(|b| b == b'*')),
            "{ctx}"
        );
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
            assert!(
                trimmed.starts_with("```") || trimmed.starts_with("~~~"),
                "{ctx}: {closer:?}"
            );
            let Block::Src { code, .. } = block else {
                unreachable!()
            };
            assert_eq!(slice(input, l.body).replace("\r\n", "\n"), *code, "{ctx}");
        } else {
            assert!(
                opener.len() > 8 && opener[..8].eq_ignore_ascii_case("#+BEGIN_"),
                "{ctx}: {opener:?}"
            );
            assert!(
                trimmed.len() >= 6 && trimmed[..6].eq_ignore_ascii_case("#+END_"),
                "{ctx}: {closer:?}"
            );
            assert!(
                trimmed[6..].len() >= opener.len() - 8
                    && trimmed.as_bytes()[6..6 + opener.len() - 8]
                        .eq_ignore_ascii_case(opener[8..].as_bytes()),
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
    assert!(
        tail.iter().all(|&c| c == b'\n' || c == b'\r'),
        "{ctx}: tail {tail:?}"
    );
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
    containers: usize,
}

fn head_field(block: &Block) -> Option<&HeadParts> {
    match block {
        Block::Heading { head, .. } | Block::Bullet { head, .. } => head.as_deref(),
        _ => None,
    }
}

fn is_planning(ts: &str) -> bool {
    matches!(ts, "Scheduled" | "Deadline" | "Closed")
}

/// The rule on one input. Soundness: no node below the top level carries a part, and every
/// part re-reads in the input as what it says. Presence, for the named root shapes only:
/// every root head, closed root literal and root `#+BEGIN_X` container, and the checkbox
/// of every top-level item of a root list.
fn check_input(input: &str, format: &str, c: &mut Counts) {
    let Some(_) = lsdoc::__try_parse_format_v2(input, format) else {
        return;
    };
    let (blocks, _) = parse(input, format);
    let ctx = format!("{format} {input:?}");
    let t = top_level(&blocks);
    assert!(
        t.below.is_empty(),
        "{ctx}: parts below the top level {:?}",
        t.below
    );
    let is_head = |b: &Block| matches!(b, Block::Heading { .. } | Block::Bullet { .. });
    for block in &t.blocks {
        let span = block_span(block);
        if let Some(h) = head_field(block) {
            check_head(input, block, h, &ctx);
            c.heads += 1;
        } else {
            assert!(!is_head(block), "{ctx}: root head {span:?} without parts");
        }
        if let Some(l) = literal_of(block) {
            check_literal(input, block, &l, &ctx);
            c.literals += 1;
            if matches!(block, Block::Quote { .. } | Block::Custom { .. }) {
                c.containers += 1;
            }
        } else if matches!(
            block,
            Block::Src { .. }
                | Block::DisplayedMath { .. }
                | Block::Export { .. }
                | Block::CommentBlock { .. }
                | Block::Custom { .. }
        ) {
            panic!("{ctx}: literal {span:?} without parts: {block:?}");
        }
    }
    for (item, top) in &t.items {
        match (item.checkbox, item.checkbox_span.as_deref()) {
            (None, None) => {}
            (Some(_), None) => assert!(!top, "{ctx}: top-level checkbox without parts"),
            (Some(v), Some(s)) => {
                let text = slice(input, *s);
                assert!(
                    if v {
                        text == "[x]" || text == "[X]"
                    } else {
                        text == "[ ]"
                    },
                    "{ctx}: checkbox {text:?} for {v}"
                );
                c.checkboxes += 1;
            }
            (None, Some(s)) => panic!("{ctx}: checkbox part {s:?} without a checkbox"),
        }
    }
    for stamp in &t.stamps {
        let Inline::Timestamp {
            ts, span, planning, ..
        } = stamp
        else {
            unreachable!()
        };
        let Some(p) = planning else { continue };
        assert!(is_planning(ts), "{ctx}: planning on {ts}");
        let key = span.unwrap();
        assert!(
            key.0 == p.keyword.0 && p.keyword.1 <= p.timestamp.0 && p.timestamp.1 == key.1,
            "{ctx}: {p:?} in {key:?}"
        );
        let kw = slice(input, p.keyword);
        assert!(
            PLANNING_KEYWORDS.iter().any(|k| k.eq_ignore_ascii_case(kw)),
            "{ctx}: {kw:?}"
        );
        assert!(
            kw[..kw.len() - 1].eq_ignore_ascii_case(ts),
            "{ctx}: {kw:?} for {ts}"
        );
        let gap = &input.as_bytes()[p.keyword.1..p.timestamp.0];
        assert!(gap.iter().all(|&b| is_space(b)), "{ctx}: gap {gap:?}");
        let s = slice(input, p.timestamp).as_bytes();
        assert!(
            matches!((s[0], s[s.len() - 1]), (b'<', b'>') | (b'[', b']')),
            "{ctx}: {:?}",
            slice(input, p.timestamp)
        );
        c.planning += 1;
    }
    c.inputs += 1;
}

fn generated_cases() -> Vec<(String, String)> {
    let mut cases = Vec::new();
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/source-parts-fuzz.json"
    );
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
        "+ [X] x",
        "- [ ] x",
        "```js\nx\n```",
        "#+BEGIN_SRC c\ny\n#+END_SRC",
        "$$a$$ $$b$$ tail",
        "| CLOSED: [2026-01-03 Sat] | c |",
        "p SCHEDULED: <2026-01-04\n Sun>",
        "# h SCHEDULED: <2026-01-05 Mon>",
        "# h\nDEADLINE: <2026-01-05 Mon>",
        "term DEADLINE: <2026-01-06 Tue>\n: def",
        "$$x$$\n+ $$x$$",
        "```\nx\n```\n* i\n  ```\n  x\n  ```",
        "prop:: SCHEDULED: <2026-11-19 Thu>",
        ":NAME:\nDEADLINE: <2026-11-19 Thu>\n:END:",
        ":PROPERTIES:\n:foo: CLOSED: <2026-11-19 Thu>\n:END:",
    ];
    let wrap: [fn(&str) -> String; 12] = [
        |s| s.to_string(),
        |s| s.lines().map(|l| format!("> {l}\n")).collect(),
        |s| format!("#+BEGIN_NOTE\n{s}\n#+END_NOTE"),
        |s| {
            format!(
                "#+BEGIN_QUOTE\n{}\n#+END_QUOTE",
                s.lines().map(|l| format!("  {l}\n")).collect::<String>()
            )
        },
        |s| {
            format!(
                "- x\n{}",
                s.lines().map(|l| format!("  {l}\n")).collect::<String>()
            )
        },
        |s| format!("#+BEGIN_A\n#+BEGIN_B\n{s}\n#+END_B\n#+END_A"),
        |s| format!("---\nk: v\n---\n{s}"),
        |s| {
            format!("#+BEGIN_A\n#+BEGIN_B\nSCHEDULED: <2026-01-07 Wed>\n{s}\n```\nf\n```\n#+END_B\n#+END_A")
        },
        // A clean container beside a de-indented sibling, with and without a later fence.
        |s| {
            format!("#+BEGIN_NOTE\n#+BEGIN_QUOTE\n{s}\n#+END_QUOTE\n#+BEGIN_B\n  x\n#+END_B\n#+END_NOTE")
        },
        |s| {
            format!("#+BEGIN_QUOTE\n#+BEGIN_NOTE\n{s}\n#+END_NOTE\n#+BEGIN_B\n\tx\n#+END_B\n#+END_QUOTE")
        },
        |s| {
            format!("#+BEGIN_NOTE\n#+BEGIN_QUOTE\n{s}\n#+END_QUOTE\n#+BEGIN_B\n  x\n#+END_B\n```\nf\n```\n#+END_NOTE")
        },
        // The leaf as a container's whole body, in an Org-style quote.
        |s| format!("#+BEGIN_QUOTE\n{s}\n#+END_QUOTE"),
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
    assert!(
        c.inputs > 6000 && c.heads > 1000 && c.literals > 300 && c.planning > 10,
        "{c:?}"
    );
    let mut nested = Counts::default();
    for input in nested_cases() {
        for format in ["md", "org"] {
            check_input(&input, format, &mut nested);
        }
    }
    assert!(
        nested.checkboxes > 10 && nested.planning > 10 && nested.containers > 10,
        "{nested:?}"
    );
    eprintln!("generated: {c:?}\nnested: {nested:?}");
}
