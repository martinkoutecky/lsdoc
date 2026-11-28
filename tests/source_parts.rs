//! Source parts (`lsdoc::parse_with_source_parts`): head parts, list-item checkboxes,
//! planning stamps and delimited-literal parts, each a field of the node it describes.
//! Parts exist only at the top level of the input: nothing inside a container, a list
//! item's content or text the parser rebuilt carries one. Every assertion runs on the
//! public parse, in the coordinates of the input given to the parser.

use lsdoc::ast::{Block, HeadParts, Inline, ListItem, LiteralParts, PlanningParts, Span};
use lsdoc::{Format, ReadOptions, SlotEntry, SlotMode};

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

/// The entries that publish no parts do the work and make the allocation calls they made
/// before parts existed (counted on 0b498d3): planning lines read without an origin, and
/// an unclosed front matter before a long line. Not timed, so not noisy. The scan counter
/// exists only with debug assertions.
#[cfg(debug_assertions)]
#[test]
fn the_entries_without_parts_do_their_old_work() {
    let stamps = "SCHEDULED: <2026-01-01 Thu>\n\n".repeat(1000);
    let open = format!("---\n{}", "x".repeat(100_000));
    for (format, input, outline, pinned) in [
        ("md", &stamps, false, (220_011, 19_019)),
        ("org", &stamps, false, (164_011, 19_019)),
        ("md", &stamps, true, (220_011, 19_021)),
        ("org", &stamps, true, (164_011, 19_021)),
        ("md", &open, false, (700_041, 7)),
        ("org", &open, false, (500_046, 8)),
        ("md", &open, true, (700_041, 8)),
        ("org", &open, true, (500_046, 10)),
    ] {
        lsdoc::__scan_work_take();
        let (calls, ()) = allocations(|| {
            if outline {
                drop(lsdoc::parse_outline(input, format));
            } else {
                drop(lsdoc::parse(input, format));
            }
        });
        let work = lsdoc::__scan_work_take();
        assert_eq!(
            (work, calls),
            pinned,
            "{format} outline={outline} {} bytes",
            input.len()
        );
    }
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

// ---- Tree walks. ----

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
        | Block::Table { span, .. }
        | Block::RawHtml { span, .. }
        | Block::Drawer { span, .. }
        | Block::Directive { span, .. }
        | Block::Comment { span, .. }
        | Block::LatexEnv { span, .. }
        | Block::Properties { span, .. }
        | Block::Hr { span }
        | Block::FootnoteDef { span, .. }
        | Block::Hiccup { span, .. }
        | Block::Results { span } => *span,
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
/// read from the input) with their list's span, the stamps read from those, and everything
/// below (`below`), which must carry no part.
#[derive(Default)]
struct TopLevel<'a> {
    blocks: Vec<&'a Block>,
    stamps: Vec<&'a Inline>,
    /// (item, whether it is a top-level item of its list, the root list's span).
    items: Vec<(&'a ListItem, bool, Option<Span>)>,
    below: Parts,
}

fn top_level(blocks: &[Block]) -> TopLevel<'_> {
    fn items<'a>(level: &'a [ListItem], top: bool, list: Option<Span>, t: &mut TopLevel<'a>) {
        for item in level {
            t.items.push((item, top, list));
            collect_inlines(&item.name, &mut t.stamps);
            t.below.blocks(&item.content);
            items(&item.items, false, list, t);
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
            Block::List {
                items: it, span, ..
            } => items(it, true, *span, &mut t),
            _ => {}
        }
    }
    t
}

// ---- What a present part claims: the model's predicate (`model.rs`), with the parser's
// vocabulary as its policy and each claim anchored by the node that owns the part. ----

#[path = "source_parts/model.rs"]
mod model;
use model::{Claim, HeadKind, LineKind, Planning, Policy, Shape};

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

fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | 0x1a | 0x0c)
}

fn trim_spaces(raw: &[u8]) -> &[u8] {
    &raw[raw.iter().take_while(|&&b| is_space(b)).count()..]
}

/// Before the first field: indentation, and for a Markdown bullet its dash and spaces.
fn head_lead(kind: HeadKind, raw: &[u8]) -> bool {
    let tail = trim_spaces(raw);
    tail.is_empty()
        || (kind == HeadKind::Bullet && tail[0] == b'-' && tail[1..].iter().all(|&b| is_space(b)))
}

fn marker(raw: &[u8]) -> bool {
    MARKERS.iter().any(|m| m.as_bytes() == raw)
}

/// One ASCII byte between `[#` and `]`.
fn priority(raw: &[u8]) -> bool {
    raw.len() == 1 && raw[0].is_ascii()
}

fn keyword(kind: Planning, raw: &[u8]) -> bool {
    raw.eq_ignore_ascii_case(match kind {
        Planning::Scheduled => b"SCHEDULED:",
        Planning::Deadline => b"DEADLINE:",
        Planning::Closed => b"CLOSED:",
    })
}

fn begin_end(name: &str, op: &[u8], close: &[u8]) -> bool {
    let end = format!("#+end_{name}");
    !name.is_empty()
        && op.eq_ignore_ascii_case(format!("#+begin_{name}").as_bytes())
        && close.len() >= end.len()
        && close[..end.len()].eq_ignore_ascii_case(end.as_bytes())
}

/// The opener token and the closer line (after its indentation) the parser pairs.
fn delimiters(kind: &LineKind, op: &[u8], close: &[u8]) -> bool {
    let close = trim_spaces(close);
    let fence =
        (op == b"```" || op == b"~~~") && (close.starts_with(b"```") || close.starts_with(b"~~~"));
    match kind {
        LineKind::Src => fence || begin_end("src", op, close),
        LineKind::Raw(name) | LineKind::Container(name) => begin_end(name, op, close),
    }
}

/// A stamp policy from the node's own date: the claimed bytes, read alone by the stamp
/// recogniser, are one stamp with that date (its bracket, date, weekday, time and
/// repeater), in whatever spelling the recogniser accepts.
fn stamp_of<'a>(
    date: &'a serde_json::Value,
    format: &'a str,
) -> impl Fn(Planning, &[u8]) -> bool + 'a {
    move |_, raw| {
        let Ok(text) = std::str::from_utf8(raw) else {
            return false;
        };
        matches!(
            lsdoc::inline(text, format).as_slice(),
            [Inline::Timestamp { ts, date: d, .. }] if ts == "Date" && d == date
        )
    }
}

fn no_stamp(_: Planning, _: &[u8]) -> bool {
    false
}

fn policy<'a>(stamp: &'a dyn Fn(Planning, &[u8]) -> bool) -> Policy<'a> {
    Policy {
        space: is_space,
        head_lead,
        marker,
        priority,
        keyword,
        stamp,
        delimiters,
    }
}

/// `s` relative to its owning node's extent; a part outside the node becomes a range no
/// check accepts.
fn rel(extent: Span, s: Span) -> Span {
    match (s.0.checked_sub(extent.0), s.1.checked_sub(extent.0)) {
        (Some(a), Some(b)) => Span(a, b),
        _ => Span(usize::MAX, usize::MAX),
    }
}

fn head_claim(block: &Block, h: &HeadParts, format: &str) -> Claim {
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
    let extent = span.expect("a root head has a span");
    let kind = match (format, block) {
        ("org", _) => HeadKind::Org,
        (_, Block::Heading { .. }) => HeadKind::Atx,
        _ => HeadKind::Bullet,
    };
    let value = |v: &Option<String>| v.clone().unwrap_or_default().into_bytes();
    Claim {
        extent,
        shape: Shape::Head {
            kind,
            heading: h.heading_prefix.map(|s| rel(extent, s)),
            marker: h.marker.map(|s| (rel(extent, s), value(marker))),
            priority: h.priority.map(|s| (rel(extent, s), value(priority))),
            title: rel(extent, h.title),
        },
    }
}

fn literal_claim(block: &Block, l: &LiteralParts) -> Claim {
    let extent = block_span(block).expect("a root literal has a span");
    let r = |s| rel(extent, s);
    let lines = |kind| Shape::Lines {
        kind,
        opener: r(l.opener),
        info: l.info.map_or(Span(usize::MAX, usize::MAX), r),
        body: r(l.body),
        closer: r(l.closer),
    };
    let shape = match block {
        Block::DisplayedMath { text, .. } if l.info.is_none() => Shape::Math {
            opener: r(l.opener),
            body: r(l.body),
            closer: r(l.closer),
            text: text.clone().into_bytes(),
        },
        // Math with an info range: a shape no check accepts.
        Block::DisplayedMath { .. } => lines(LineKind::Raw(String::new())),
        Block::Src { .. } => lines(LineKind::Src),
        Block::Example { .. } => lines(LineKind::Raw("example".into())),
        Block::Export { .. } => lines(LineKind::Raw("export".into())),
        Block::CommentBlock { .. } => lines(LineKind::Raw("comment".into())),
        Block::Quote { .. } => lines(LineKind::Container("quote".into())),
        Block::Custom { name, .. } => lines(LineKind::Container(name.clone())),
        _ => unreachable!(),
    };
    Claim { extent, shape }
}

/// A head whose priority is directly followed by text the parser drops, because the next
/// line starts a block that takes no paragraph (`# [#A]x` before `---`): its span covers
/// that text, which no field holds, so it carries no parts. Read from the node's own
/// priority and empty title.
fn drops_glued_text(block: &Block, input: &str) -> bool {
    let (Block::Heading {
        span: Some(span),
        priority: Some(p),
        inline,
        ..
    }
    | Block::Bullet {
        span: Some(span),
        priority: Some(p),
        inline,
        ..
    }) = block
    else {
        return false;
    };
    let token = format!("[#{p}]");
    let text = slice(input, *span);
    inline.is_empty()
        && text.find(&token).is_some_and(|at| {
            text.as_bytes()
                .get(at + token.len())
                .is_some_and(|&b| !is_space(b) && b != b'\n' && b != b'\r')
        })
}

/// The checkbox's line up to the checkbox is its own item's marker: the item's
/// indentation, a marker of its kind (its number for an ordered item) and spaces.
fn on_own_item_line(item: &ListItem, input: &str, s: Span) -> bool {
    let line = input[..s.0].rfind(['\n', '\r']).map_or(0, |k| k + 1);
    let prefix = &input.as_bytes()[line..s.0];
    let ws = prefix.iter().take_while(|&&b| is_space(b)).count();
    let rest = &prefix[ws..];
    let marker = if item.ordered {
        let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
        let number = std::str::from_utf8(&rest[..digits])
            .ok()
            .and_then(|d| d.parse().ok());
        if number != item.number || !matches!(rest.get(digits), Some(b'.' | b')')) {
            return false;
        }
        digits + 1
    } else if matches!(rest.first(), Some(b'-' | b'+' | b'*')) {
        1
    } else {
        return false;
    };
    ws == item.indent as usize && rest.len() > marker && rest[marker..].iter().all(|&b| is_space(b))
}

/// Every present checkbox part: the token for its node's value, inside its root list, on
/// its own item's line, and after the part of every item before it (items in document
/// order), so two items' ranges exchanged fail. The number of parts checked.
fn checkboxes_hold(
    items: &[(&ListItem, bool, Option<Span>)],
    input: &str,
) -> Result<usize, String> {
    let p = policy(&no_stamp);
    let mut last: Option<(Span, usize)> = None;
    let mut n = 0;
    for (item, _, list) in items {
        let Some(&s) = item.checkbox_span.as_deref() else {
            continue;
        };
        let (Some(v), Some(list)) = (item.checkbox, *list) else {
            return Err(format!("checkbox part {s:?} without a checkbox or a list"));
        };
        let claim = Claim {
            extent: s,
            shape: Shape::Checkbox(v),
        };
        let after = last.is_none_or(|(l, end)| l != list || end <= s.0);
        if !(list.0 <= s.0
            && s.1 <= list.1
            && claim.check(&p, input.as_bytes())
            && on_own_item_line(item, input, s)
            && after)
        {
            return Err(format!("the checkbox {s:?} of {item:?} does not hold"));
        }
        last = Some((list, s.1));
        n += 1;
    }
    Ok(n)
}

fn planning_kind(ts: &str) -> Option<Planning> {
    match ts {
        "Scheduled" => Some(Planning::Scheduled),
        "Deadline" => Some(Planning::Deadline),
        "Closed" => Some(Planning::Closed),
        _ => None,
    }
}

#[derive(Default, Debug)]
struct Counts {
    inputs: usize,
    heads: usize,
    checkboxes: usize,
    planning: usize,
    literals: usize,
    containers: usize,
    /// Root heads without parts: their span covers text glued to the priority.
    dropped_heads: usize,
    /// Planning stamps in a root paragraph's own text: [rebuilt, borrowed].
    paragraph_stamps: [usize; 2],
}

/// The rule on one input. Every present part's claim holds on the unmodified input; no
/// node below the top level carries a part; and, for the root shapes whose presence is
/// unconditional, the part is there: every root head, closed root literal and root
/// `#+BEGIN_X` container, and the checkbox of every top-level item of a root list.
fn check_input(input: &str, format: &str, c: &mut Counts) {
    let Some(_) = lsdoc::__try_parse_format_v2(input, format) else {
        return;
    };
    let (blocks, _) = parse(input, format);
    check_blocks(input, format, &blocks, c);
}

/// [`check_input`]'s rule on `blocks`, top-level nodes read from `input` with every span in
/// `input`'s coordinates (the whole parse, or one slot of it).
fn check_blocks(input: &str, format: &str, blocks: &[Block], c: &mut Counts) {
    let ctx = format!("{format} {input:?}");
    let bytes = input.as_bytes();
    let t = top_level(&blocks);
    assert!(
        t.below.is_empty(),
        "{ctx}: parts below the top level {:?}",
        t.below
    );
    let holds = |claim: &Claim, stamp: &dyn Fn(Planning, &[u8]) -> bool| {
        assert!(
            claim.check(&policy(stamp), bytes),
            "{ctx}: the claim {claim:?} does not hold"
        );
    };
    for block in &t.blocks {
        let span = block_span(block);
        match block {
            Block::Heading { head, .. } | Block::Bullet { head, .. } => match head.as_deref() {
                Some(h) => {
                    holds(&head_claim(block, h, format), &no_stamp);
                    c.heads += 1;
                }
                None => {
                    assert!(
                        drops_glued_text(block, input),
                        "{ctx}: root head {span:?} without parts"
                    );
                    c.dropped_heads += 1;
                }
            },
            // A stamp in a root paragraph's own text: its part is there exactly when the
            // paragraph is read from the input as it stands, which is when none of its
            // lines (nor the bare CR of a head line it starts at) ends in a CR.
            Block::Paragraph {
                inline,
                span: Some(ps),
            } => {
                let borrowed = !slice(input, *ps).contains('\r');
                for stamp in inline {
                    if let Inline::Timestamp { ts, planning, .. } = stamp {
                        if planning_kind(ts).is_some() {
                            assert_eq!(
                                planning.is_some(),
                                borrowed,
                                "{ctx}: stamp {stamp:?} in paragraph {ps:?}"
                            );
                            c.paragraph_stamps[usize::from(borrowed)] += 1;
                        }
                    }
                }
            }
            _ => {}
        }
        if let Some(l) = literal_of(block) {
            holds(&literal_claim(block, &l), &no_stamp);
            // Beyond the claim: a fence's body is its code, breaks normalised.
            if let Block::Src { code, .. } = block {
                let body = slice(input, l.body).replace("\r\n", "\n");
                if matches!(slice(input, l.opener), "```" | "~~~") && !body.contains('\r') {
                    assert_eq!(body, *code, "{ctx}");
                }
            }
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
    for (item, top, _) in &t.items {
        if item.checkbox.is_some() && item.checkbox_span.is_none() {
            assert!(!top, "{ctx}: top-level checkbox without parts");
        }
    }
    c.checkboxes += checkboxes_hold(&t.items, input).unwrap_or_else(|e| panic!("{ctx}: {e}"));
    for stamp in &t.stamps {
        let Inline::Timestamp {
            ts,
            date,
            span,
            planning,
        } = stamp
        else {
            unreachable!()
        };
        let Some(p) = planning else { continue };
        let kind = planning_kind(ts).unwrap_or_else(|| panic!("{ctx}: planning on {ts}"));
        let extent = span.expect("a stamp has a span");
        holds(
            &Claim {
                extent,
                shape: Shape::Planning {
                    kind,
                    keyword: rel(extent, p.keyword),
                    stamp: rel(extent, p.timestamp),
                },
            },
            &stamp_of(date, format),
        );
        c.planning += 1;
    }
    c.inputs += 1;
}

/// The harness corpora the property reads, in this order, each entry in both formats.
/// Only tracked files: generated and local JSON under `harness/` never counts.
const GENERATED_INPUTS: &[&str] = &[
    "tests/fixtures/source-parts-fuzz.json",
    "harness/corpus.json",
    "harness/corpus.blocks.json",
    "harness/corpus.blockgate.json",
    "harness/corpus.inline.json",
    "harness/corpus.mined.json",
    "harness/corpus.org.json",
    "harness/corpus.org.mined.json",
    "harness/corpus.property.json",
    "harness/bare-cr-probe.json",
    "harness/drawer-spans-probe.json",
];

fn generated_inputs() -> Vec<String> {
    let mut inputs = Vec::new();
    for file in GENERATED_INPUTS {
        let path = format!("{}/{file}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let serde_json::Value::Array(entries) = serde_json::from_str(&text).unwrap() else {
            panic!("{path}: not an array");
        };
        let before = inputs.len();
        inputs.extend(
            entries
                .iter()
                .filter_map(|e| e.get("input")?.as_str().map(String::from)),
        );
        assert!(inputs.len() > before, "{path}: no inputs");
    }
    inputs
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
                out.push(s.replace('\n', "\r"));
                if i == 2 {
                    // One CRLF line inside an LF body.
                    out.push(format!("{}\n", s.replacen("\n", "\r\n", 2)));
                }
            }
        }
    }
    out
}

/// Heads whose priority (or a marker-like word) is directly followed by text, before each
/// kind of following line, in every line ending: the inputs where a head can drop text.
fn glued_head_cases() -> Vec<String> {
    let heads = ["#", "##", "-", "- ##", "  -", "*", "**"];
    let fields = ["[#A]", "TODO [#A]", "DONE [#B]", "TODOx", "[#A] "];
    let tails = ["x", "x y", "$$m$$", "[[p]]", "#+TITLE: t", "```"];
    let next = [
        "",
        "#+TITLE: next",
        ":LOGBOOK:\n:END:",
        ": verbatim",
        "| a | b |",
        "```\nf\n```",
        "#+BEGIN_SRC c\ns\n#+END_SRC",
        "#+BEGIN_NOTE\nn\n#+END_NOTE",
        "$$m$$",
        "<div>\nh\n</div>",
        "> q",
        "---",
        "-----",
        "***",
        "p",
        "# n",
        "+ [ ] i",
        "SCHEDULED: <2026-01-02 Fri>",
    ];
    let mut out = Vec::new();
    for h in heads {
        for f in fields {
            for t in tails {
                for n in next {
                    for gap in ["\n", "\n\n"] {
                        let s = format!("{h} {f}{t}{gap}{n}");
                        out.push(format!("{s}\n"));
                        out.push(s.clone());
                        out.push(crlf(&s));
                        out.push(s.replace('\n', "\r"));
                    }
                }
            }
        }
    }
    out
}

#[test]
fn every_part_holds_its_claim_on_generated_inputs() {
    let mut c = Counts::default();
    for input in generated_inputs() {
        for format in ["md", "org"] {
            check_input(&input, format, &mut c);
        }
    }
    assert!(
        c.inputs > 16000
            && c.heads > 1500
            && c.literals > 1400
            && c.planning > 60
            && c.checkboxes > 20
            && c.containers > 1200,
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
    let mut glued = Counts::default();
    for input in glued_head_cases() {
        for format in ["md", "org"] {
            check_input(&input, format, &mut glued);
        }
    }
    assert!(glued.heads > 1000 && glued.dropped_heads > 100, "{glued:?}");
    eprintln!("generated: {c:?}\nnested: {nested:?}\nglued: {glued:?}");
}

// ---- One slot read alone (`lsdoc::parse_slot_with_source_parts`): the page read's nodes. ----

/// A slot read takes LF text: every corpus input in its LF form.
fn lf(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

fn slot_read(
    page: &str,
    format: &str,
    range: std::ops::Range<usize>,
    mode: SlotMode,
    options: ReadOptions,
) -> Vec<Block> {
    lsdoc::parse_slot_with_source_parts(SlotEntry {
        page,
        range: range.clone(),
        format: if format == "org" {
            Format::Org
        } else {
            Format::Md
        },
        mode,
        options,
    })
    .unwrap_or_else(|e| panic!("{format} {page:?} {range:?}: {e:?}"))
}

/// The opening text and every slot of `parse_outline(page)`.
fn slots(page: &str, format: &str) -> Vec<(std::ops::Range<usize>, SlotMode)> {
    let starts: Vec<usize> = lsdoc::parse_outline(page, format)
        .unwrap()
        .headers
        .iter()
        .map(|h| h.header_start)
        .collect();
    let first = starts.first().copied().unwrap_or(page.len());
    let mut out = vec![(0..first, SlotMode::Headerless)];
    for (k, &start) in starts.iter().enumerate() {
        let end = starts.get(k + 1).copied().unwrap_or(page.len());
        out.push((start..end, SlotMode::Slot));
    }
    out
}

fn ends_inside_a_line(page: &str, end: usize) -> bool {
    end < page.len() && page.as_bytes()[end - 1] != b'\n'
}

#[derive(Debug, Default)]
struct SlotCounts {
    pages: usize,
    /// Slots of the outline (the opening text is not one).
    slots: usize,
    /// Non-empty opening texts.
    openings: usize,
    mid_line: usize,
}

/// The equality on one page: each slot read equals the nodes of the page read whose span
/// starts in the slot, field for field and parts included, and those selections take every
/// node of the page read. With `claims`, each read's parts hold their claims
/// ([`check_blocks`]).
fn check_slots(page: &str, format: &str, c: &mut SlotCounts, mut claims: Option<&mut Counts>) {
    if lsdoc::__try_parse_format_v2(page, format).is_none() {
        return;
    }
    let whole = lsdoc::parse_with_source_parts(page, format);
    // Only front-matter directives have no span: they are the page's first nodes, and
    // belong to the opening text.
    let spanned = whole.iter().position(|b| block_span(b).is_some());
    for b in &whole[..spanned.unwrap_or(whole.len())] {
        assert!(
            matches!(b, Block::Directive { .. }),
            "{format} {page:?}: {b:?}"
        );
    }
    let start_of = |b: &Block| block_span(b).map_or(0, |s| s.0);
    assert!(
        whole[spanned.unwrap_or(0)..]
            .iter()
            .all(|b| block_span(b).is_some()),
        "{format} {page:?}: a node without a span after the front matter"
    );
    let mut taken = 0;
    for (range, mode) in slots(page, format) {
        let expected: Vec<Block> = whole
            .iter()
            .filter(|b| range.contains(&start_of(b)))
            .cloned()
            .collect();
        let read = slot_read(page, format, range.clone(), mode, ReadOptions::default());
        assert_eq!(read, expected, "{format} {page:?}: slot {range:?} {mode:?}");
        if let Some(claims) = claims.as_deref_mut() {
            check_blocks(page, format, &read, claims);
        }
        taken += read.len();
        match mode {
            SlotMode::Slot => {
                assert!(
                    matches!(
                        read.first(),
                        Some(Block::Heading { span: Some(s), .. } | Block::Bullet { span: Some(s), .. })
                            if s.0 == range.start
                    ),
                    "{format} {page:?}: slot {range:?} does not open with its head"
                );
                c.slots += 1;
                c.mid_line += usize::from(ends_inside_a_line(page, range.end));
            }
            SlotMode::Headerless => c.openings += usize::from(!range.is_empty()),
        }
    }
    assert_eq!(
        taken,
        whole.len(),
        "{format} {page:?}: nodes outside every slot"
    );
    c.pages += 1;
}

/// Inputs where a slot ends inside a line: a header starts after a closer on the same line.
const MID_LINE_PAGES: &[(&str, &str)] = &[
    ("org", "* :D:\n\n:PROPERTIES:\n:y:\n:END:*"),
    ("org", "* a\n:PROPERTIES:\n:k: v\n:END:* Kept\n"),
    ("md", "- $$x$$ # #+BEGIN_NOTE\nx\n#+END_NOTE"),
    (
        "md",
        "- $$x$$ # #+BEGIN_NOTE\n---\n   > emde vcgn\n\t   -\n",
    ),
    ("md", "- $$x$$ - b\n"),
];

/// Corpus inputs joined as the slots of pages: each piece under a header (or none), glued to
/// the text before it by a line break, a blank line or nothing, so a header can follow a
/// closer on its line. A fixed xorshift sequence picks the pieces.
fn composed_pages(inputs: &[String], format: &str, pages: usize) -> Vec<String> {
    let heads: &[&str] = if format == "org" {
        &["* ", "** ", "*** ", "* TODO ", ""]
    } else {
        &["- ", "  - ", "    - ", "# ", "- ## ", "- TODO ", ""]
    };
    let closers = [":PROPERTIES:\n:k: v\n:END:", ":LOGBOOK:\nx\n:END:", "$$x$$"];
    let glue = ["\n", "\n\n", ""];
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = |m: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % m as u64) as usize
    };
    (0..pages)
        .map(|_| {
            let mut page = String::new();
            for k in 0..2 + next(4) {
                if k > 0 {
                    page.push_str(glue[next(glue.len())]);
                }
                page.push_str(heads[next(heads.len())]);
                match next(4) {
                    0 => page.push_str(closers[next(closers.len())]),
                    _ => page.push_str(&lf(&inputs[next(inputs.len())])),
                }
            }
            page
        })
        .collect()
}

#[test]
fn a_slot_read_is_the_page_reads_nodes_of_the_slot() {
    let generated: Vec<String> = generated_inputs().iter().map(|s| lf(s)).collect();
    let others: Vec<String> = nested_cases()
        .into_iter()
        .chain(glued_head_cases())
        .map(|s| lf(&s))
        .collect();
    let mut claims = Counts::default();
    for (label, inputs, at_least) in [
        ("generated", &generated, (16_000, 1_500)),
        ("nested and glued", &others, (60_000, 30_000)),
    ] {
        let mut c = SlotCounts::default();
        for input in inputs {
            for format in ["md", "org"] {
                check_slots(input, format, &mut c, Some(&mut claims));
            }
        }
        eprintln!("{label}: {c:?}");
        assert!(
            c.pages > at_least.0 && c.slots > at_least.1,
            "{label}: {c:?}"
        );
    }
    let mut mid = SlotCounts::default();
    for (format, page) in MID_LINE_PAGES {
        let before = mid.mid_line;
        check_slots(page, format, &mut mid, Some(&mut claims));
        assert!(
            mid.mid_line > before,
            "{format} {page:?}: no slot ends inside a line"
        );
    }
    eprintln!("mid-line: {mid:?}");
    // Front matter, then slots whose list items have content.
    let mut fm = SlotCounts::default();
    for (format, page) in [
        (
            "md",
            "---\nk: v\n---\n- a\n  * [x] item\n    more\n- b\n  1. one\n     two\n",
        ),
        ("md", "---\nk: v\n---\n- a\n* [x] item\n  more\n"),
        ("org", "---\nk: v\n---\n* a\n- [x] item\n  more\n* b\n"),
    ] {
        check_slots(page, format, &mut fm, Some(&mut claims));
    }
    eprintln!("front matter: {fm:?}");
    for format in ["md", "org"] {
        let mut c = SlotCounts::default();
        for page in composed_pages(&generated, format, 4000) {
            // Equality only: on these pages the page read's own parts can fail the claim
            // predicate (a list item that starts after `:END:` on its line).
            check_slots(&page, format, &mut c, None);
        }
        eprintln!("composed {format}: {c:?}");
        assert!(
            c.slots > 8000 && c.mid_line > 20,
            "composed {format}: {c:?}"
        );
    }
    eprintln!("claims on the slot reads: {claims:?}");
    assert!(
        claims.heads > 10_000 && claims.literals > 1_000,
        "{claims:?}"
    );
}

/// The text after front matter is read in place: a list item's content keeps spans local
/// to that content, as without the front matter, and every other span moves by its length.
#[test]
fn front_matter_leaves_item_content_spans_local() {
    let body = "- a\n  * [x] item\n    more\n";
    let fm = "---\nk: v\n---\n";
    let list = |blocks: Vec<Block>| {
        blocks
            .into_iter()
            .find_map(|b| match b {
                Block::List { items, span } => Some((items, span)),
                _ => None,
            })
            .unwrap()
    };
    let (alone, alone_span) = list(lsdoc::parse(body, "md"));
    let (after, after_span) = list(lsdoc::parse(&format!("{fm}{body}"), "md"));
    let content_span = |items: &[ListItem]| block_span(&items[0].content[0]);
    assert_eq!(content_span(&after), content_span(&alone));
    assert_eq!(content_span(&alone), Some(sp(0, 9)));
    let moved = |s: Option<Span>| s.map(|s| sp(s.0 + fm.len(), s.1 + fm.len()));
    assert_eq!(after_span, moved(alone_span));
}

/// A closer is a whole line: in `:END:*` the drawer does not close, and the next header
/// starts at the `*`. A read of the slot's bytes alone closes the drawer; the slot read
/// sees the line to its end and gives the page read's nodes.
#[test]
fn a_slot_that_ends_inside_a_line_is_read_to_the_line_end() {
    let page = "* :D:\n\n:PROPERTIES:\n:y:\n:END:*";
    let slots = slots(page, "org");
    let (slot, _) = &slots[1];
    assert_eq!(*slot, 0..page.len() - 1);
    let read = slot_read(
        page,
        "org",
        slot.clone(),
        SlotMode::Slot,
        ReadOptions::default(),
    );
    let kinds: Vec<&str> = read
        .iter()
        .map(|b| match b {
            Block::Heading { .. } | Block::Bullet { .. } => "heading",
            Block::Example { .. } => "example",
            Block::Properties { .. } => "properties",
            Block::Drawer { .. } => "drawer",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["heading", "example", "properties"], "{read:?}");
    let whole = lsdoc::parse_with_source_parts(page, "org");
    assert_eq!(read[..], whole[..3]);
    let alone = lsdoc::parse_with_source_parts(&page[slot.clone()], "org");
    assert_ne!(alone, read, "the slot's bytes alone read differently");
}

// ---- `ReadOptions::leading_code_is_not_property`. ----

const CODE: ReadOptions = ReadOptions {
    leading_code_is_not_property: true,
};

/// The top-level property keys and the code spans read anywhere in the tree's inline text.
fn props_and_code(blocks: &[Block]) -> (Vec<String>, Vec<String>) {
    let t = top_level(blocks);
    let keys = t
        .blocks
        .iter()
        .flat_map(|b| match b {
            Block::Properties { props, .. } => props.iter().map(|p| p.0.clone()).collect(),
            _ => Vec::new(),
        })
        .collect();
    fn code(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::Object(m) => {
                if m.get("k").and_then(|k| k.as_str()) == Some("code") {
                    out.push(m["text"].as_str().unwrap().to_string());
                }
                m.values().for_each(|v| code(v, out));
            }
            serde_json::Value::Array(a) => a.iter().for_each(|v| code(v, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    code(&serde_json::to_value(blocks).unwrap(), &mut out);
    (keys, out)
}

#[test]
fn leading_code_with_colons_is_code_under_the_option() {
    // (input, keys and code with the option off, the same with it on)
    type Read = (&'static [&'static str], &'static [&'static str]);
    let cases: &[(&str, Read, Read)] = &[
        // The title line and a later line, one and two backticks.
        (
            "- `a:: b` tail\n- next\n",
            (&["`a"], &[]),
            (&[], &["a:: b"]),
        ),
        ("- x\n  `a:: b` tail\n", (&["`a"], &[]), (&[], &["a:: b"])),
        ("`a:: b` tail\n", (&["`a"], &[]), (&[], &["a:: b"])),
        ("- ``a:: b`` tail\n", (&["``a"], &[]), (&[], &["a:: b"])),
        (
            "- x\n  ``a:: b`` tail\n",
            (&["``a"], &[]),
            (&[], &["a:: b"]),
        ),
        // Not closed on its line: still a property line.
        ("- x\n  `a:: b tail\n", (&["`a"], &[]), (&["`a"], &[])),
        ("- x\n  `a:: b\n  c` tail\n", (&["`a"], &[]), (&["`a"], &[])),
        ("- x\n  ``a:: b` tail\n", (&["``a"], &[]), (&["``a"], &[])),
        // A span without `::`: unchanged.
        ("- x\n  `ab`:: c\n", (&["`ab`"], &[]), (&["`ab`"], &[])),
    ];
    let mut c = Counts::default();
    for &(input, off, on) in cases {
        let plain = lsdoc::parse_with_source_parts(input, "md");
        let without =
            lsdoc::parse_with_source_parts_and_options(input, "md", ReadOptions::default());
        assert_eq!(without, plain, "{input:?}: the option off reads as before");
        let with = lsdoc::parse_with_source_parts_and_options(input, "md", CODE);
        let read = |b: &[Block]| {
            let (k, c) = props_and_code(b);
            (k, c)
        };
        let strs = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(read(&without), (strs(off.0), strs(off.1)), "{input:?} off");
        assert_eq!(
            read(&with),
            (strs(on.0), strs(on.1)),
            "{input:?} on: {with:?}"
        );
        // The parts are published and hold their claims, and a slot read under the option
        // is the page read's under it.
        check_blocks(input, "md", &with, &mut c);
        for (range, mode) in slots(input, "md") {
            let expected: Vec<Block> = with
                .iter()
                .filter(|b| block_span(b).is_some_and(|s| range.contains(&s.0)))
                .cloned()
                .collect();
            assert_eq!(
                slot_read(input, "md", range, mode, CODE),
                expected,
                "{input:?}"
            );
        }
        // The option is scoped to its call.
        assert_eq!(lsdoc::parse_with_source_parts(input, "md"), plain);
    }
    assert!(c.heads >= 7, "{c:?}");
    // Org reads no `key:: value` line: no effect.
    for input in [
        "* `a:: b` tail\n",
        "* x\n`a:: b` tail\n",
        "* x\n  ``a:: b`` tail\n",
    ] {
        assert_eq!(
            lsdoc::parse_with_source_parts_and_options(input, "org", CODE),
            lsdoc::parse_with_source_parts(input, "org"),
            "{input:?}"
        );
    }
}

/// The cost of a slot read is a scan of the slot and of at most the rest of its last line:
/// on a page of many slots the reads together do the counted work of about one page read.
#[cfg(debug_assertions)]
#[test]
fn the_slot_reads_of_a_page_do_the_work_of_one_page_read() {
    let mut page = String::new();
    for k in 0..2000 {
        page.push_str(&format!(
            "- TODO [#A] block {k} SCHEDULED: <2026-01-01 Thu>\n  id:: {k}\n  ```js\n  x\n  ```\n  text [[p]] $$m$$\n"
        ));
    }
    let org = page
        .replace("- ", "* ")
        .replace("  id:: ", ":PROPERTIES:\n:id: ")
        .replace("\n  ```js", "\n:END:\n  ```js");
    for (format, page) in [("md", &page), ("org", &org)] {
        let slots = slots(page, format);
        assert!(slots.len() > 2000, "{format}");
        lsdoc::__scan_work_take();
        drop(lsdoc::parse_with_source_parts(page, format));
        let whole = lsdoc::__scan_work_take();
        for (range, mode) in slots {
            drop(slot_read(page, format, range, mode, ReadOptions::default()));
        }
        let reads = lsdoc::__scan_work_take();
        eprintln!("{format}: slot reads {reads}, page read {whole}");
        assert!(
            reads <= whole + whole / 10,
            "{format}: slot reads {reads}, page read {whole}"
        );
    }
}

/// The predicate rejects what a part must not claim: each mutation of a true claim fails.
#[test]
fn the_predicate_rejects_false_claims() {
    let p = policy(&no_stamp);
    let input = b"- TODO [#A] title\n";
    let head = |marker: (usize, usize, &str), title: (usize, usize)| Claim {
        extent: sp(0, input.len()),
        shape: Shape::Head {
            kind: HeadKind::Bullet,
            heading: None,
            marker: Some((sp(marker.0, marker.1), marker.2.into())),
            priority: Some((sp(7, 11), b"A".to_vec())),
            title: sp(title.0, title.1),
        },
    };
    assert!(head((2, 6, "TODO"), (12, 17)).check(&p, input));
    assert!(!head((2, 6, "DONE"), (12, 17)).check(&p, input));
    assert!(!head((2, 7, "TODO"), (12, 17)).check(&p, input));
    assert!(!head((2, 6, "TODO"), (12, 18)).check(&p, input));
    assert!(!head((2, 6, "TODO"), (12, 16)).check(&p, input));
    let fence = |info: (usize, usize), body: (usize, usize)| Claim {
        extent: sp(0, 23),
        shape: Shape::Lines {
            kind: LineKind::Src,
            opener: sp(0, 3),
            info: sp(info.0, info.1),
            body: sp(body.0, body.1),
            closer: sp(11, 23),
        },
    };
    let input = b"````js\r\nx\r\n  ~~~ suffix\n";
    assert!(fence((3, 6), (8, 11)).check(&p, input));
    // The CRLF seam: the terminator is one break, never a CR and a body starting with LF.
    assert!(!fence((3, 6), (7, 11)).check(&p, input));
    assert!(!fence((3, 7), (8, 11)).check(&p, input));
    let math = |text: &str| Claim {
        extent: sp(6, 11),
        shape: Shape::Math {
            opener: sp(0, 2),
            body: sp(2, 3),
            closer: sp(3, 5),
            text: text.into(),
        },
    };
    assert!(math("x").check(&p, b"$$x$$ $$x$$"));
    assert!(!math("y").check(&p, b"$$x$$ $$x$$"));
    // The node's date, as `check_input` takes it.
    let input = "x cLOSed:  [2026-01-01 Thu]";
    let blocks = lsdoc::parse(input, "md");
    let t = top_level(&blocks);
    let [Inline::Timestamp { date, .. }] = t.stamps[..] else {
        panic!("{blocks:?}")
    };
    let stamp = stamp_of(date, "md");
    let p = policy(&stamp);
    let closed = |kw: (usize, usize)| Claim {
        extent: sp(2, 27),
        shape: Shape::Planning {
            kind: Planning::Closed,
            keyword: sp(kw.0, kw.1),
            stamp: sp(9, 25),
        },
    };
    assert!(closed((0, 7)).check(&p, b"x cLOSed:  [2026-01-01 Thu]"));
    assert!(!closed((0, 8)).check(&p, b"x cLOSed:  [2026-01-01 Thu]"));
    assert!(!closed((0, 7)).check(&p, b"x cLOSed:  [2026-01-02 Thu]"));
}

/// A blank title with trailing space before a CRLF: the parser reads the space and the
/// break into the paragraph below, so its span holds a CR and the stamp has no part.
#[test]
fn a_blank_title_before_crlf_leaves_the_stamp_without_a_part() {
    let mut c = Counts::default();
    for (lead, format) in [
        ("# ", "md"),
        ("## ", "md"),
        ("- ", "md"),
        ("- ## ", "md"),
        ("- TODO ", "md"),
        ("* ", "org"),
        ("** ", "org"),
        ("* TODO [#A] ", "org"),
    ] {
        for stamp in [
            "SCHEDULED: <2026-01-02 Fri>",
            "DEADLINE: <2026-01-02 Fri>",
            "CLOSED: [2026-01-02 Fri]",
        ] {
            for end in ["\n", ""] {
                check_input(&format!("{lead}\r\n{stamp}{end}"), format, &mut c);
            }
        }
    }
    assert_eq!(c.paragraph_stamps, [48, 0], "rebuilt, borrowed");
}

/// A checkbox claim is its own item's: two items' ranges exchanged fail, and so does one
/// item's range moved onto a sibling's token.
#[test]
fn a_checkbox_claim_is_its_own_items() {
    fn items_of(blocks: &mut [Block]) -> &mut Vec<ListItem> {
        let Some(Block::List { items, .. }) = blocks.first_mut() else {
            panic!("no root list")
        };
        items
    }
    for format in ["md", "org"] {
        let input = "+ [x] first\n+ [x] second\n";
        let (mut blocks, _) = parse(input, format);
        assert_eq!(checkboxes_hold(&top_level(&blocks).items, input), Ok(2));
        let items = items_of(&mut blocks);
        let first = items[0].checkbox_span.take();
        items[0].checkbox_span = items[1].checkbox_span.take();
        items[1].checkbox_span = first;
        assert!(checkboxes_hold(&top_level(&blocks).items, input).is_err());

        let input = "1. [x] a\n2. [x] b\n";
        let (mut blocks, _) = parse(input, format);
        assert_eq!(checkboxes_hold(&top_level(&blocks).items, input), Ok(2));
        let items = items_of(&mut blocks);
        items[1].checkbox_span = items[0].checkbox_span.take();
        assert!(checkboxes_hold(&top_level(&blocks).items, input).is_err());
    }
}

// ---- Presence: for each named root shape, in each format where it exists, one fixture
// per line ending, asserting the part with its exact ranges, or its absence. ----

#[derive(Clone, Copy, Debug, PartialEq)]
enum Eol {
    Lf,
    CrLf,
    Cr,
    /// The shape's last line ends the input; earlier lines end in LF.
    Eof,
}

const EOLS: [Eol; 4] = [Eol::Lf, Eol::CrLf, Eol::Cr, Eol::Eof];

/// `lines`, each ended by `eol`, and the start of each line (one past the end too).
fn doc(lines: &[&str], eol: Eol) -> (String, Vec<usize>) {
    let mut text = String::new();
    let mut starts = Vec::new();
    for (k, line) in lines.iter().enumerate() {
        starts.push(text.len());
        text.push_str(line);
        text.push_str(match eol {
            Eol::Lf => "\n",
            Eol::CrLf => "\r\n",
            Eol::Cr => "\r",
            Eol::Eof if k + 1 < lines.len() => "\n",
            Eol::Eof => "",
        });
    }
    starts.push(text.len());
    (text, starts)
}

/// Which node of a parse a fixture is about: the n-th root head, root literal, item of the
/// first root list, or top-level planning stamp.
#[derive(Clone, Copy, Debug)]
enum Node {
    Head(usize),
    Literal(usize),
    Item(usize),
    Stamp(usize),
}

#[derive(Debug, PartialEq)]
enum Part {
    Head(HeadParts),
    Literal(LiteralParts),
    Checkbox(Span),
    Planning(PlanningParts),
}

/// The node's part, or `Err` when the parse has no such node.
fn part_of(input: &str, format: &str, node: Node) -> Result<Option<Part>, String> {
    let (blocks, _) = parse(input, format);
    let t = top_level(&blocks);
    let missing = || format!("no {node:?} in {blocks:?}");
    match node {
        Node::Head(n) => {
            let h = t
                .blocks
                .iter()
                .filter_map(|b| match b {
                    Block::Heading { head, .. } | Block::Bullet { head, .. } => Some(head),
                    _ => None,
                })
                .nth(n)
                .ok_or_else(missing)?;
            Ok(h.as_deref().map(|h| Part::Head(*h)))
        }
        Node::Literal(n) => {
            let b = t
                .blocks
                .iter()
                .filter(|b| {
                    matches!(
                        b,
                        Block::Src { .. }
                            | Block::Example { .. }
                            | Block::Export { .. }
                            | Block::CommentBlock { .. }
                            | Block::DisplayedMath { .. }
                            | Block::Quote { .. }
                            | Block::Custom { .. }
                    )
                })
                .nth(n)
                .ok_or_else(missing)?;
            Ok(literal_of(b).map(Part::Literal))
        }
        Node::Item(n) => {
            let Some(Block::List { items, .. }) =
                blocks.iter().find(|b| matches!(b, Block::List { .. }))
            else {
                return Err(missing());
            };
            let item = items.get(n).ok_or_else(missing)?;
            item.checkbox.ok_or_else(missing)?;
            Ok(item.checkbox_span.as_deref().map(|s| Part::Checkbox(*s)))
        }
        Node::Stamp(n) => {
            let s = t
                .stamps
                .iter()
                .filter(
                    |s| matches!(s, Inline::Timestamp { ts, .. } if planning_kind(ts).is_some()),
                )
                .nth(n)
                .ok_or_else(missing)?;
            let Inline::Timestamp { planning, .. } = s else {
                unreachable!()
            };
            Ok(planning.as_deref().map(|p| Part::Planning(*p)))
        }
    }
}

/// What a fixture asserts: the part with these exact ranges, its absence, or that the
/// parser reads no such node (a bare CR ends no list item or delimited line there).
#[derive(Debug, PartialEq)]
enum Want {
    Part(Part),
    Absent,
    NoNode,
}

struct Fixture {
    format: &'static str,
    shape: String,
    eol: Eol,
    input: String,
    node: Node,
    want: Want,
}

fn literal_lines(lead: &str, op: &str, info: &str, close: &str, eol: Eol) -> (String, Part) {
    let first = format!("{lead}{op}{info}");
    let (input, at) = doc(&[&first, "x", close], eol);
    let opener = sp(lead.len(), lead.len() + op.len());
    let part = Part::Literal(LiteralParts {
        opener,
        info: Some(sp(opener.1, at[0] + first.len())),
        body: sp(at[1], at[2]),
        closer: sp(at[2], at[2] + close.len()),
    });
    (input, part)
}

fn planning_at(at: usize, kw: &str, stamp: &str) -> Part {
    Part::Planning(PlanningParts {
        keyword: sp(at, at + kw.len()),
        timestamp: sp(at + kw.len() + 1, at + kw.len() + 1 + stamp.len()),
    })
}

/// The presence list, one fixture per line ending.
fn presence_fixtures() -> Vec<Fixture> {
    let mut out = Vec::new();
    let both = ["md", "org"];
    let prefixes = [("md", "- "), ("md", "## "), ("org", "* ")];
    for eol in EOLS {
        let mut add = |format, shape: String, input: String, node, want| {
            out.push(Fixture {
                format,
                shape,
                eol,
                input,
                node,
                want,
            })
        };
        // A root head.
        for (format, line, h) in [
            ("md", "# h", head(Some((0, 1)), None, None, (2, 3))),
            (
                "md",
                "- TODO [#A] title",
                head(None, Some((2, 6)), Some((7, 11)), (12, 17)),
            ),
            (
                "md",
                "## DONE x",
                head(Some((0, 2)), Some((3, 7)), None, (8, 9)),
            ),
            (
                "org",
                "** TODO [#B] t",
                head(Some((0, 2)), Some((3, 7)), Some((8, 12)), (13, 14)),
            ),
        ] {
            let lines: &[&str] = if eol == Eol::Eof {
                &[line]
            } else {
                &[line, "x"]
            };
            let (input, _) = doc(lines, eol);
            add(
                format,
                format!("root head {line:?}"),
                input,
                Node::Head(0),
                Want::Part(Part::Head(h)),
            );
        }
        // A root head whose priority is directly followed by text, before a line that
        // drops that text: the head's span covers it, so the head has no parts. After a
        // bare CR `---` is no rule: the text is a paragraph and the head has its parts.
        for (format, lead, prefix, next) in [
            ("md", "#", Some((0, 1)), "---"),
            ("md", "##", Some((0, 2)), "#+TITLE: next"),
            ("md", "-", None, "---"),
            ("md", "- ##", Some((2, 4)), "#+TITLE: next"),
            ("org", "*", Some((0, 1)), "#+TITLE: next"),
            ("org", "**", Some((0, 2)), "#+TITLE: next"),
        ] {
            for marker in [false, true] {
                let line = format!("{lead} {}[#A]x", if marker { "TODO " } else { "" });
                let (input, _) = doc(&[&line, next], eol);
                let at = lead.len() + 1;
                let p = if marker { at + 5 } else { at };
                let want = if eol == Eol::Cr && next == "---" {
                    Want::Part(Part::Head(head(
                        prefix,
                        marker.then_some((at, at + 4)),
                        Some((p, p + 4)),
                        (p + 4, p + 4),
                    )))
                } else {
                    Want::Absent
                };
                add(
                    format,
                    format!("root head {line:?} before {next:?}"),
                    input,
                    Node::Head(0),
                    want,
                );
            }
        }
        // A fence, a `#+BEGIN_SRC`-family block, display math and a container, as a root
        // block and after a root prefix. A bare CR ends no delimited line: the lines are one
        // paragraph.
        let lined = [
            ("```", "js", "```"),
            ("~~~", "", "~~~"),
            ("#+BEGIN_SRC", " c", "#+END_SRC"),
            ("#+BEGIN_EXAMPLE", "", "#+END_EXAMPLE"),
            ("#+BEGIN_EXPORT", " html", "#+END_EXPORT"),
            ("#+BEGIN_COMMENT", "", "#+END_COMMENT"),
            ("#+BEGIN_NOTE", "", "#+END_NOTE"),
            ("#+BEGIN_QUOTE", "", "#+END_QUOTE"),
        ];
        let leads = both
            .iter()
            .map(|f| (*f, ""))
            .chain(prefixes.iter().copied());
        for (format, lead) in leads {
            for (op, info, close) in lined {
                let (input, part) = literal_lines(lead, op, info, close, eol);
                let want = if eol == Eol::Cr {
                    Want::NoNode
                } else {
                    Want::Part(part)
                };
                add(
                    format,
                    format!("{op} after {lead:?}"),
                    input,
                    Node::Literal(0),
                    want,
                );
            }
            let at = lead.len();
            let (input, _) = doc(&[&format!("{lead}$$x$$")], eol);
            let math = |at: usize| {
                Part::Literal(LiteralParts {
                    opener: sp(at, at + 2),
                    info: None,
                    body: sp(at + 2, at + 3),
                    closer: sp(at + 3, at + 5),
                })
            };
            add(
                format,
                format!("$$ after {lead:?}"),
                input,
                Node::Literal(0),
                Want::Part(math(at)),
            );
            let (input, _) = doc(&[&format!("{lead}$$x$$ $$y$$ tail")], eol);
            add(
                format,
                format!("second $$ after {lead:?}"),
                input,
                Node::Literal(1),
                Want::Part(math(at + 6)),
            );
        }
        // The checkbox of a top-level item of a root list. A bare CR ends no list item.
        for (format, first, second) in [
            ("md", "+ [X] a", "* [ ] b"),
            ("md", "1. [x] a", "2. [ ] b"),
            ("org", "+ [X] a", "- [ ] b"),
            ("org", "1. [x] a", "2. [ ] b"),
        ] {
            let (input, at) = doc(&[first, second], eol);
            let item = |k: usize, line: &str| {
                let c = at[k] + line.find('[').unwrap();
                if eol == Eol::Cr {
                    Want::NoNode
                } else {
                    Want::Part(Part::Checkbox(sp(c, c + 3)))
                }
            };
            add(
                format,
                format!("checkbox {first:?}"),
                input.clone(),
                Node::Item(0),
                item(0, first),
            );
            add(
                format,
                format!("checkbox {second:?}"),
                input,
                Node::Item(1),
                item(1, second),
            );
        }
        // A planning line directly under a root head and in a root paragraph. The paragraph
        // run of a CRLF or bare-CR planning line is rebuilt, so it has no part.
        let rebuilt = matches!(eol, Eol::CrLf | Eol::Cr);
        let stamps = [
            ("SCHEDULED:", "<2026-11-19 Thu>"),
            ("DEADLINE:", "<2026-11-20 Fri>"),
            ("CLOSED:", "[2026-11-21 Sat]"),
        ];
        for (format, lines) in [
            ("md", &["# h"][..]),
            ("md", &["- h"][..]),
            ("org", &["* h"][..]),
            ("md", &["p"][..]),
            ("org", &["p"][..]),
            ("md", &[][..]),
            ("org", &[][..]),
        ] {
            for (kw, stamp) in stamps {
                let line = format!("{kw} {stamp}");
                let mut all: Vec<&str> = lines.to_vec();
                all.push(&line);
                let (input, at) = doc(&all, eol);
                let want = if rebuilt {
                    Want::Absent
                } else {
                    Want::Part(planning_at(at[lines.len()], kw, stamp))
                };
                add(
                    format,
                    format!("{kw} line after {lines:?}"),
                    input,
                    Node::Stamp(0),
                    want,
                );
            }
        }
        // A planning stamp in a root heading title.
        for (format, title) in [
            ("md", "# h "),
            ("md", "- h "),
            ("md", "## TODO h "),
            ("org", "* h "),
            ("org", "** TODO [#B] h "),
        ] {
            for (kw, stamp) in stamps {
                let (input, _) = doc(&[&format!("{title}{kw} {stamp}")], eol);
                add(
                    format,
                    format!("{kw} in title {title:?}"),
                    input,
                    Node::Stamp(0),
                    Want::Part(planning_at(title.len(), kw, stamp)),
                );
            }
        }
    }
    // A planning line's part depends on every line of its paragraph: a CRLF or bare CR on
    // a later line rebuilds it, an LF line before it does not. In these fixtures the CRLF
    // after a root head with a title stays outside the paragraph.
    let stamps = [
        ("SCHEDULED:", "<2026-11-19 Thu>"),
        ("DEADLINE:", "<2026-11-20 Fri>"),
        ("CLOSED:", "[2026-11-21 Sat]"),
    ];
    for (kw, stamp) in stamps {
        let line = format!("{kw} {stamp}");
        let mut cases = Vec::new();
        for format in ["md", "org"] {
            cases.push((format, Eol::CrLf, format!("{line}\np\r\n"), None));
            cases.push((format, Eol::Cr, format!("{line}\np\r"), None));
            cases.push((format, Eol::Lf, format!("p\n{line}\n"), Some(2)));
        }
        for (format, head) in [("md", "# h"), ("md", "- h"), ("org", "* h")] {
            let at = head.len() + 2;
            cases.push((format, Eol::Lf, format!("{head}\r\n{line}\n"), Some(at)));
            cases.push((format, Eol::Eof, format!("{head}\r\n{line}"), Some(at)));
        }
        for (format, eol, input, at) in cases {
            out.push(Fixture {
                format,
                shape: format!("{kw} line, mixed line endings"),
                eol,
                input,
                node: Node::Stamp(0),
                want: at.map_or(Want::Absent, |at| Want::Part(planning_at(at, kw, &stamp))),
            });
        }
    }
    // Every date spelling the stamp recogniser accepts, in both brackets.
    for (kw, wday) in [
        ("SCHEDULED:", "Fri"),
        ("DEADLINE:", "Fri"),
        ("CLOSED:", "Fri"),
    ] {
        for date in [
            "2026-1-2",
            "26-01-02",
            "+2026-01-02",
            "02026-01-02",
            "2026-+1-+2",
            "-62-01-02",
        ] {
            for (open, close) in [("<", ">"), ("[", "]")] {
                let stamp = format!("{open}{date} {wday}{close}");
                for format in ["md", "org"] {
                    out.push(Fixture {
                        format,
                        shape: format!("{kw} spelled {stamp}"),
                        eol: Eol::Lf,
                        input: format!("{kw} {stamp}\n"),
                        node: Node::Stamp(0),
                        want: Want::Part(planning_at(0, kw, &stamp)),
                    });
                }
            }
        }
    }
    out
}

#[test]
fn presence_table() {
    let fixtures = presence_fixtures();
    let mut wrong = Vec::new();
    let mut c = Counts::default();
    for f in &fixtures {
        check_input(&f.input, f.format, &mut c);
        let got = part_of(&f.input, f.format, f.node);
        let ok = match (&got, &f.want) {
            (Ok(Some(p)), Want::Part(w)) => p == w,
            (Ok(None), Want::Absent) | (Err(_), Want::NoNode) => true,
            _ => false,
        };
        if !ok {
            wrong.push(format!(
                "{} {:?} {}: {:?}\n  want {:?}\n  got  {:?}",
                f.format, f.eol, f.shape, f.input, f.want, got
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        fixtures.len(),
        wrong.join("\n")
    );
    assert_eq!(c.inputs, fixtures.len());
}

/// Exact positions on the inputs the predicate was designed against.
#[test]
fn model_witnesses() {
    let at = |input: &str, format: &str, node| part_of(input, format, node).unwrap();
    let mut c = Counts::default();
    let lit =
        |o: (usize, usize), i: Option<(usize, usize)>, b: (usize, usize), cl: (usize, usize)| {
            Some(Part::Literal(LiteralParts {
                opener: sp(o.0, o.1),
                info: i.map(|(a, b)| sp(a, b)),
                body: sp(b.0, b.1),
                closer: sp(cl.0, cl.1),
            }))
        };
    let planning = |kw: (usize, usize), ts: (usize, usize)| {
        Some(Part::Planning(PlanningParts {
            keyword: sp(kw.0, kw.1),
            timestamp: sp(ts.0, ts.1),
        }))
    };
    let cases: Vec<(&str, &str, Node, Option<Part>)> = vec![
        (
            "md",
            "- TODO [#A] title\n",
            Node::Head(0),
            Some(Part::Head(head(
                None,
                Some((2, 6)),
                Some((7, 11)),
                (12, 17),
            ))),
        ),
        (
            "org",
            "** TODO [#B] t\r\n",
            Node::Head(0),
            Some(Part::Head(head(
                Some((0, 2)),
                Some((3, 7)),
                Some((8, 12)),
                (13, 14),
            ))),
        ),
        (
            "md",
            "+ [X] item\n",
            Node::Item(0),
            Some(Part::Checkbox(sp(2, 5))),
        ),
        (
            "org",
            "+ [X] item\n",
            Node::Item(0),
            Some(Part::Checkbox(sp(2, 5))),
        ),
        (
            "md",
            "## h SCHEDULED: <2026-11-19 Thu>",
            Node::Stamp(0),
            planning((5, 15), (16, 32)),
        ),
        (
            "md",
            "- h\nSCHEDULED: <2026-11-19 Thu>",
            Node::Stamp(0),
            planning((4, 14), (15, 31)),
        ),
        (
            "md",
            "SCHEDULED: <2026-11-19 Thu>",
            Node::Stamp(0),
            planning((0, 10), (11, 27)),
        ),
        (
            "md",
            "sChEdUlEd: \t <2026-11-19 Thu>",
            Node::Stamp(0),
            planning((0, 10), (13, 29)),
        ),
        (
            "md",
            "x cLOSed:  [2026-01-01 Thu]",
            Node::Stamp(0),
            planning((2, 9), (11, 27)),
        ),
        (
            "md",
            "---\na: b\n---\nSCHEDULED: <2026-01-01 Thu>",
            Node::Stamp(0),
            planning((13, 23), (24, 40)),
        ),
        (
            "md",
            "SCHEDULED: <2026-11-19 Thu>\n: definition\n",
            Node::Stamp(0),
            planning((0, 10), (11, 27)),
        ),
        (
            "md",
            "$$x$$ $$x$$",
            Node::Literal(1),
            lit((6, 8), None, (8, 9), (9, 11)),
        ),
        (
            "md",
            "$$$$",
            Node::Literal(0),
            lit((0, 2), None, (2, 2), (2, 4)),
        ),
        (
            "md",
            "````js\r\nx\r\n  ~~~ suffix\n",
            Node::Literal(0),
            lit((0, 3), Some((3, 6)), (8, 11), (11, 23)),
        ),
        (
            "md",
            "$$x$$tail\n+ $$z$$\n",
            Node::Literal(0),
            lit((0, 2), None, (2, 3), (3, 5)),
        ),
        (
            "md",
            "```\n\n```\n+ ```\n  z\n  ```\n",
            Node::Literal(0),
            lit((0, 3), Some((3, 3)), (4, 5), (5, 8)),
        ),
        (
            "md",
            "#+BEGIN_SRC\n\n#+END_SRC\n+ #+BEGIN_SRC\n  z\n  #+END_SRC\n",
            Node::Literal(0),
            lit((0, 11), Some((11, 11)), (12, 13), (13, 22)),
        ),
        (
            "md",
            "```\r\nold\r\n```\r\n",
            Node::Literal(0),
            lit((0, 3), Some((3, 3)), (5, 10), (10, 13)),
        ),
        (
            "md",
            "- ```\r\n  old\r\n  ```\r\n",
            Node::Literal(0),
            lit((2, 5), Some((5, 5)), (7, 14), (14, 19)),
        ),
        (
            "md",
            "- λ",
            Node::Head(0),
            Some(Part::Head(head(None, None, None, (2, 4)))),
        ),
    ];
    let mut wrong = Vec::new();
    for (format, input, node, want) in cases {
        check_input(input, format, &mut c);
        let got = at(input, format, node);
        if got != want {
            wrong.push(format!(
                "{format} {input:?} {node:?}: want {want:?}, got {got:?}"
            ));
        }
    }
    // A rejected keyword, or a stamp in a property or drawer the parser rewrites: no part.
    // (`prop::` is Markdown property syntax; Org reads that line as a root paragraph.)
    for (format, input) in [
        ("md", "prop:: SCHEDULED: <2026-11-19 Thu>\n"),
        ("md", "x closed:  [2026-01-01 Thu]"),
        ("org", "x closed:  [2026-01-01 Thu]"),
    ]
    .into_iter()
    .chain(["md", "org"].into_iter().flat_map(|format| {
        [
            ":NAME:\nSCHEDULED: <2026-11-19 Thu>\n:END:\n",
            ":PROPERTIES:\n:foo: SCHEDULED: <2026-11-19 Thu>\n:END:\n",
        ]
        .map(|input| (format, input))
    })) {
        {
            check_input(input, format, &mut c);
            let (_, parts) = parse(input, format);
            if !parts.planning.is_empty() {
                wrong.push(format!("{format} {input:?}: {:?}", parts.planning));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
