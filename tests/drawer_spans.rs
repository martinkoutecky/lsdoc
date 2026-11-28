//! Delimiter and entry spans of property drawers, generic drawers and directives.
//!
//! `P` below is `Title\n:PROPERTIES:\n:a: A\n` (25 bytes): the opener is `[6,19)`, the entry
//! `a` is `[19,25)`, and the closer starts at byte 25.

use lsdoc::ast::{Block, DrawerSpan, EntrySpan, EntrySyntax, ListItem, Span};

const P: &str = "Title\n:PROPERTIES:\n:a: A\n";

fn sp(a: usize, b: usize) -> Span {
    Span(a, b)
}

fn drawer(open: (usize, usize), close: (usize, usize)) -> DrawerSpan {
    DrawerSpan {
        open: sp(open.0, open.1),
        close: sp(close.0, close.1),
    }
}

fn entry(
    line: (usize, usize),
    key: (usize, usize),
    value: (usize, usize),
    syntax: EntrySyntax,
) -> EntrySpan {
    EntrySpan {
        line: sp(line.0, line.1),
        key: sp(key.0, key.1),
        value: sp(value.0, value.1),
        syntax,
    }
}

/// The `a` entry of `P`.
fn entry_a() -> EntrySpan {
    entry((19, 25), (20, 21), (23, 24), EntrySyntax::Drawer)
}

/// Every `Properties` node: `(keys, node span, drawers, entries)`.
fn properties(
    input: &str,
    format: &str,
) -> Vec<(Vec<String>, Span, Vec<DrawerSpan>, Vec<EntrySpan>)> {
    lsdoc::parse(input, format)
        .into_iter()
        .filter_map(|b| match b {
            Block::Properties {
                props,
                span,
                drawers,
                entries,
            } => Some((
                props.iter().map(|p| p.0.clone()).collect(),
                span.unwrap(),
                drawers,
                entries,
            )),
            _ => None,
        })
        .collect()
}

fn one_properties(
    input: &str,
    format: &str,
) -> (Vec<String>, Span, Vec<DrawerSpan>, Vec<EntrySpan>) {
    let mut nodes = properties(input, format);
    assert_eq!(nodes.len(), 1, "{format} {input:?}: {nodes:?}");
    nodes.remove(0)
}

fn keys(k: &[&str]) -> Vec<String> {
    k.iter().map(|s| s.to_string()).collect()
}

fn crlf(s: &str) -> String {
    s.replace('\n', "\r\n")
}

#[test]
fn closer_suffixes_are_never_part_of_the_closer() {
    // mldoc makes every suffix after the property `:END:` marker (whitespace included) the
    // start of the next block, so `close` stops at the marker.
    for suffix in [" ", "\t", "\u{c}", "\u{a0}", "\u{1a}", " rest"] {
        for format in ["org", "md"] {
            let input = format!("{P}:END:{suffix}\nafter");
            assert_eq!(
                one_properties(&input, format),
                (
                    keys(&["a"]),
                    sp(6, 30),
                    vec![drawer((6, 19), (25, 30))],
                    vec![entry_a()]
                ),
                "{format} {input:?}"
            );
            // CRLF: one more byte per earlier line break.
            let input = crlf(&input);
            assert_eq!(
                one_properties(&input, format),
                (
                    keys(&["a"]),
                    sp(7, 33),
                    vec![drawer((7, 21), (28, 33))],
                    vec![entry((21, 28), (22, 23), (25, 26), EntrySyntax::Drawer)]
                ),
                "{format} {input:?}"
            );
        }
    }
}

#[test]
fn whole_line_closers_own_their_terminator_and_indent() {
    for format in ["org", "md"] {
        let input = format!("{P}:END:\nafter");
        assert_eq!(
            one_properties(&input, format),
            (
                keys(&["a"]),
                sp(6, 31),
                vec![drawer((6, 19), (25, 31))],
                vec![entry_a()]
            )
        );
        let input = format!("{P}  :END:\nafter");
        assert_eq!(
            one_properties(&input, format),
            (
                keys(&["a"]),
                sp(6, 33),
                vec![drawer((6, 19), (25, 33))],
                vec![entry_a()]
            )
        );
        let input = crlf(&format!("{P}:END:\nafter"));
        assert_eq!(
            one_properties(&input, format),
            (
                keys(&["a"]),
                sp(7, 35),
                vec![drawer((7, 21), (28, 35))],
                vec![entry((21, 28), (22, 23), (25, 26), EntrySyntax::Drawer)]
            )
        );
    }
}

#[test]
fn bare_cr_after_the_closer_joins_only_a_following_directive() {
    for format in ["org", "md"] {
        let input = format!("{P}:END:\rafter");
        assert_eq!(
            one_properties(&input, format),
            (
                keys(&["a"]),
                sp(6, 30),
                vec![drawer((6, 19), (25, 30))],
                vec![entry_a()]
            )
        );
        let input = format!("{P}:END:\r#+x: y\nafter");
        assert_eq!(
            one_properties(&input, format),
            (
                keys(&["a", "x"]),
                sp(6, 38),
                vec![drawer((6, 19), (25, 31))],
                vec![
                    entry_a(),
                    entry((31, 38), (33, 34), (36, 37), EntrySyntax::Directive)
                ]
            )
        );
    }
}

#[test]
fn shared_closer_opener_line_splits_at_the_marker() {
    for format in ["org", "md"] {
        let input = format!("{P}:END::PROPERTIES:\n:b: B\n:END:\nafter");
        assert_eq!(
            one_properties(&input, format),
            (
                keys(&["a", "b"]),
                sp(6, 55),
                vec![drawer((6, 19), (25, 30)), drawer((30, 43), (49, 55))],
                vec![
                    entry_a(),
                    entry((43, 49), (44, 45), (47, 48), EntrySyntax::Drawer)
                ]
            ),
            "{format}"
        );
    }
}

#[test]
fn same_line_entries_start_after_the_marker() {
    for format in ["org", "md"] {
        let input = format!("{P}:END:#+x: tail\nafter");
        assert_eq!(
            one_properties(&input, format),
            (
                keys(&["a", "x"]),
                sp(6, 40),
                vec![drawer((6, 19), (25, 30))],
                vec![
                    entry_a(),
                    entry((30, 40), (32, 33), (35, 39), EntrySyntax::Directive)
                ]
            )
        );
    }
    let input = format!("{P}:END:key:: value\nafter");
    assert_eq!(
        one_properties(&input, "md"),
        (
            keys(&["a", "key"]),
            sp(6, 42),
            vec![drawer((6, 19), (25, 30))],
            vec![
                entry_a(),
                entry((30, 42), (30, 33), (36, 41), EntrySyntax::Markdown)
            ]
        )
    );
}

#[test]
fn a_tail_after_the_closer_ends_the_node() {
    // ` rest` is not an entry, so nothing after it folds into the node.
    for format in ["org", "md"] {
        let blocks = lsdoc::parse(&format!("{P}:END: rest\n#+x: y\nafter"), format);
        assert!(
            matches!(&blocks[1], Block::Properties { span: Some(Span(6, 30)), drawers, .. }
                if drawers == &vec![drawer((6, 19), (25, 30))]),
            "{format} {blocks:?}"
        );
        assert!(matches!(
            &blocks[2],
            Block::Paragraph {
                span: Some(Span(30, 36)),
                ..
            }
        ));
        assert_eq!(
            blocks[3],
            Block::Directive {
                name: "x".into(),
                value: "y".into(),
                span: Some(sp(36, 43)),
                line: Some(sp(36, 43)),
                key: Some(sp(38, 39)),
                value_span: Some(sp(41, 42)),
            }
        );
        let nodes = properties(
            &format!("{P}:END: rest\n:PROPERTIES:\n:b: B\n:END:\nafter"),
            format,
        );
        assert_eq!(
            nodes,
            vec![
                (
                    keys(&["a"]),
                    sp(6, 30),
                    vec![drawer((6, 19), (25, 30))],
                    vec![entry_a()]
                ),
                (
                    keys(&["b"]),
                    sp(36, 61),
                    vec![drawer((36, 49), (55, 61))],
                    vec![entry((49, 55), (50, 51), (53, 54), EntrySyntax::Drawer)]
                ),
            ]
        );
    }
    let nodes = properties(&format!("{P}:END: rest\nb:: B\nafter"), "md");
    assert_eq!(
        nodes,
        vec![
            (
                keys(&["a"]),
                sp(6, 30),
                vec![drawer((6, 19), (25, 30))],
                vec![entry_a()]
            ),
            (
                keys(&["b"]),
                sp(36, 42),
                vec![],
                vec![entry((36, 42), (36, 37), (40, 41), EntrySyntax::Markdown)]
            ),
        ]
    );
}

#[test]
fn a_rejected_later_drawer_keeps_its_entries() {
    for format in ["org", "md"] {
        let input = format!("{P}:END:\n:PROPERTIES:\n:b: B\nstray\n:END:\nafter");
        let blocks = lsdoc::parse(&input, format);
        assert_eq!(
            properties(&input, format),
            vec![(
                keys(&["a"]),
                sp(6, 31),
                vec![drawer((6, 19), (25, 31))],
                vec![entry_a()]
            )]
        );
        assert_eq!(
            blocks[2],
            Block::Drawer {
                name: "properties".into(),
                span: Some(sp(31, 62)),
                open: Some(sp(31, 44)),
                close: Some(sp(56, 62)),
            }
        );
        // The same rejected drawer opening right after the first closer.
        let input = format!("{P}:END::PROPERTIES:\n:b: B\nstray\n:END:\nafter");
        let blocks = lsdoc::parse(&input, format);
        assert_eq!(
            blocks[2],
            Block::Drawer {
                name: "properties".into(),
                span: Some(sp(30, 61)),
                open: Some(sp(30, 43)),
                close: Some(sp(55, 61)),
            },
            "{format}"
        );
    }
}

#[test]
fn a_later_drawer_with_a_tail_still_folds() {
    for format in ["org", "md"] {
        let input = format!("{P}:END:\n:PROPERTIES:\n:b: B\n:END: rest\nafter");
        let b = entry((44, 50), (45, 46), (48, 49), EntrySyntax::Drawer);
        assert_eq!(
            one_properties(&input, format),
            (
                keys(&["a", "b"]),
                sp(6, 55),
                vec![drawer((6, 19), (25, 31)), drawer((31, 44), (50, 55))],
                vec![entry_a(), b]
            )
        );
        let input = format!("{P}:END:\n:PROPERTIES:\n:b: B\n:END:\r#+x: y\nafter");
        assert_eq!(
            one_properties(&input, format),
            (
                keys(&["a", "b", "x"]),
                sp(6, 63),
                vec![drawer((6, 19), (25, 31)), drawer((31, 44), (50, 56))],
                vec![
                    entry_a(),
                    b,
                    entry((56, 63), (58, 59), (61, 62), EntrySyntax::Directive)
                ]
            )
        );
    }
    let input = "Title\nx:: Y\n:PROPERTIES:\n:a: A\n:END: rest\nafter";
    assert_eq!(
        one_properties(input, "md"),
        (
            keys(&["x", "a"]),
            sp(6, 36),
            vec![drawer((12, 25), (31, 36))],
            vec![
                entry((6, 12), (6, 7), (10, 11), EntrySyntax::Markdown),
                entry((25, 31), (26, 27), (29, 30), EntrySyntax::Drawer)
            ]
        )
    );
}

#[test]
fn generic_drawer_closer_owns_its_trim_bytes() {
    for format in ["org", "md"] {
        let input = "Title\n:LOGBOOK:\nCLOCK: [2026-11-27 Fri 10:00]\n:END: \nafter";
        assert_eq!(
            lsdoc::parse(input, format)[1],
            Block::Drawer {
                name: "logbook".into(),
                span: Some(sp(6, 53)),
                open: Some(sp(6, 16)),
                close: Some(sp(46, 53)),
            }
        );
        let input = "Title\n:LOGBOOK:\nCLOCK: [2026-11-27 Fri 10:00]\n:END: \rafter";
        assert_eq!(
            lsdoc::parse(input, format)[1],
            Block::Drawer {
                name: "logbook".into(),
                span: Some(sp(6, 52)),
                open: Some(sp(6, 16)),
                close: Some(sp(46, 52)),
            }
        );
        let input = "Title\n:LOGBOOK:\nCLOCK: x\n:END:\n:LOGBOOK:\nCLOCK: y\n:END:\nafter";
        let blocks = lsdoc::parse(input, format);
        assert_eq!(
            blocks[1..3],
            [
                Block::Drawer {
                    name: "logbook".into(),
                    span: Some(sp(6, 31)),
                    open: Some(sp(6, 16)),
                    close: Some(sp(25, 31)),
                },
                Block::Drawer {
                    name: "logbook".into(),
                    span: Some(sp(31, 56)),
                    open: Some(sp(31, 41)),
                    close: Some(sp(50, 56)),
                },
            ]
        );
    }
}

#[test]
fn directive_line_never_takes_a_folded_blank_line() {
    for format in ["org", "md"] {
        assert_eq!(
            lsdoc::parse("#+x: y\n\nafter", format)[0],
            Block::Directive {
                name: "x".into(),
                value: "y".into(),
                span: Some(sp(0, 8)),
                line: Some(sp(0, 7)),
                key: Some(sp(2, 3)),
                value_span: Some(sp(5, 6)),
            }
        );
        // The value keeps the NBSP the AST keeps (two bytes).
        assert_eq!(
            lsdoc::parse("#+x:  y\u{a0}", format)[0],
            Block::Directive {
                name: "x".into(),
                value: "y\u{a0}".into(),
                span: Some(sp(0, 9)),
                line: Some(sp(0, 9)),
                key: Some(sp(2, 3)),
                value_span: Some(sp(6, 9)),
            }
        );
    }
}

#[test]
fn org_roam_header_directive_folds_after_the_drawer() {
    for format in ["org", "md"] {
        assert_eq!(
            one_properties(":PROPERTIES:\n:ID: U\n:END:\n#+title: Foo\n", format),
            (
                keys(&["ID", "title"]),
                sp(0, 39),
                vec![drawer((0, 13), (20, 26))],
                vec![
                    entry((13, 20), (14, 16), (18, 19), EntrySyntax::Drawer),
                    entry((26, 39), (28, 33), (35, 38), EntrySyntax::Directive)
                ]
            )
        );
    }
}

fn quote_example_codes(input: &str) -> Vec<String> {
    let blocks = lsdoc::parse(input, "org");
    let [Block::Quote { children, .. } | Block::Custom { children, .. }] = &blocks[..] else {
        panic!("{input:?}: {blocks:?}");
    };
    children
        .iter()
        .map(|b| match b {
            Block::Example { code, .. } => code.clone(),
            other => panic!("{input:?}: {other:?}"),
        })
        .collect()
}

#[test]
fn org_quote_bodies_read_a_property_drawer_as_fixed_width_lines() {
    // Org block content has no drawer parser: the drawer is one colon run, and a blank
    // line ends it, so the next colon line is a second example.
    let drawer = ":PROPERTIES:\n:a: A\n:END:\n\n: hello\n";
    let gt: String = drawer
        .lines()
        .map(|l| {
            if l.is_empty() {
                ">\n".into()
            } else {
                format!("> {l}\n")
            }
        })
        .collect();
    let wrapped = [
        format!("#+BEGIN_QUOTE\n{drawer}#+END_QUOTE\n"),
        format!("#+BEGIN_NOTE\n{drawer}#+END_NOTE\n"),
        gt.clone(),
        gt.replace(">\n", "> \n"),
    ];
    for input in wrapped.iter().flat_map(|s| [s.clone(), crlf(s)]) {
        assert_eq!(
            quote_example_codes(&input),
            ["PROPERTIES:\na: A\nEND:\n", "hello\n"],
            "{input:?}"
        );
    }
    for input in [
        "#+BEGIN_QUOTE\n: a\n\n: b\n#+END_QUOTE\n",
        "> : a\n>\n> : b\n",
    ] {
        assert_eq!(quote_example_codes(input), ["a\n", "b\n"], "{input:?}");
    }
    // Adjacent colon runs with nothing between them are still one example.
    assert_eq!(
        quote_example_codes("#+BEGIN_QUOTE\n:PROPERTIES:\n:a: A\n:END:\n: hello\n#+END_QUOTE\n"),
        ["PROPERTIES:\na: A\nEND:\nhello\n"]
    );
}

#[test]
fn parts_are_source_bytes_in_a_quote_and_empty_in_list_item_content() {
    let blocks = lsdoc::parse("#+BEGIN_QUOTE\n#+x: y\n#+END_QUOTE\n", "org");
    let [Block::Quote { children, .. }] = &blocks[..] else {
        panic!("{blocks:?}");
    };
    assert_eq!(
        children[..],
        [Block::Directive {
            name: "x".into(),
            value: "y".into(),
            span: Some(sp(14, 21)),
            line: Some(sp(14, 21)),
            key: Some(sp(16, 17)),
            value_span: Some(sp(19, 20)),
        }]
    );
    // A list item's content is parsed in its own coordinates, which the quote's remap
    // cannot place in the source, so its directive carries no parts.
    let item = "#+BEGIN_QUOTE\n- item\n  #+x: y\n#+END_QUOTE\n";
    let indented = "  #+BEGIN_QUOTE\n  - item\n    #+x: y\n  #+END_QUOTE\n";
    for input in [item.to_string(), crlf(item), indented.to_string()] {
        let blocks = lsdoc::parse(&input, "org");
        let [Block::Quote { children, .. }] = &blocks[..] else {
            panic!("{blocks:?}");
        };
        let [Block::List { items, .. }] = &children[..] else {
            panic!("{children:?}");
        };
        let Some(Block::Directive {
            name,
            line,
            key,
            value_span,
            ..
        }) = items[0].content.last()
        else {
            panic!("{items:?}");
        };
        assert_eq!(
            (name.as_str(), *line, *key, *value_span),
            ("x", None, None, None),
            "{input:?}"
        );
    }
}

#[test]
fn values_are_the_ast_bytes() {
    // A drawer value keeps its trailing space; a Markdown value is `String.trim`med.
    let (_, _, _, entries) = one_properties(":PROPERTIES:\n:a: A \n:END:\n", "org");
    assert_eq!(
        entries,
        vec![entry((13, 20), (14, 15), (17, 19), EntrySyntax::Drawer)]
    );
    let (_, _, _, entries) = one_properties("k::  v \nnext:: \n", "md");
    assert_eq!(
        entries,
        vec![
            entry((0, 8), (0, 1), (5, 6), EntrySyntax::Markdown),
            entry((8, 16), (8, 12), (15, 15), EntrySyntax::Markdown)
        ]
    );
}

// ---- invariants over every harness probe and corpus input ----

/// Where a block sits: at the document root (source coordinates, and every byte of a
/// property node is a part or a line terminator), inside a quote or `#+BEGIN_X` body
/// (source coordinates through the body's origin map, with stripped prefixes between the
/// parts), or inside list-item content (item-local spans, so no parts at all).
#[derive(Clone, Copy, PartialEq)]
enum At {
    Root,
    Body,
    Item,
}

/// The part's bytes after mldoc's leading `spaces` (space, tab, SUB, FF), uppercased.
fn upper_trim(input: &str, s: Span) -> String {
    input[s.0..s.1]
        .trim_start_matches([' ', '\t', '\u{1a}', '\u{c}'])
        .to_ascii_uppercase()
}

fn check_node(input: &str, at: At, block: &Block, ctx: &str) {
    match block {
        Block::Properties {
            props,
            span,
            drawers,
            entries,
        } => {
            if at == At::Item {
                assert!(drawers.is_empty() && entries.is_empty(), "{ctx}");
                return;
            }
            let Some(span) = span else { return };
            assert_eq!(entries.len(), props.len(), "{ctx}");
            let mut pieces: Vec<Span> = entries.iter().map(|e| e.line).collect();
            for d in drawers {
                pieces.push(d.open);
                pieces.push(d.close);
            }
            pieces.sort_by_key(|p| p.0);
            let mut prev = span.0;
            for p in &pieces {
                assert!(
                    p.0 >= prev && p.0 <= p.1 && p.1 <= span.1,
                    "{ctx}: {pieces:?} in {span:?}"
                );
                prev = p.1;
            }
            for (e, prop) in entries.iter().zip(props) {
                assert!(
                    e.line.0 <= e.key.0 && e.key.1 <= e.value.0 && e.value.1 <= e.line.1,
                    "{ctx}"
                );
                assert_eq!(&input[e.key.0..e.key.1], prop.0, "{ctx}");
                assert_eq!(&input[e.value.0..e.value.1], prop.1, "{ctx}");
            }
            for d in drawers {
                assert!(
                    upper_trim(input, d.open).starts_with(":PROPERTIES:"),
                    "{ctx}"
                );
                assert!(upper_trim(input, d.close).starts_with(":END:"), "{ctx}");
            }
            if at != At::Root {
                return;
            }
            // Every byte outside the delimiters and entries is a line terminator.
            let mut pos = span.0;
            for p in pieces.iter().chain(std::iter::once(&Span(span.1, span.1))) {
                assert!(
                    input.as_bytes()[pos..p.0]
                        .iter()
                        .all(|&b| b == b'\n' || b == b'\r'),
                    "{ctx}: gap {:?} in {span:?}",
                    &input[pos..p.0]
                );
                pos = pos.max(p.1);
            }
        }
        Block::Drawer {
            name,
            span,
            open,
            close,
        } => {
            if at == At::Item {
                assert!(open.is_none() && close.is_none(), "{ctx}");
                return;
            }
            let (Some(span), Some(open), Some(close)) = (span, open, close) else {
                return;
            };
            assert!(
                span.0 == open.0 && open.1 <= close.0 && close.1 == span.1,
                "{ctx}"
            );
            let opener = format!(":{}:", name.to_ascii_uppercase());
            assert!(upper_trim(input, *open).starts_with(&opener), "{ctx}");
            assert!(upper_trim(input, *close).starts_with(":END:"), "{ctx}");
        }
        Block::Directive {
            name,
            value,
            span,
            line,
            key,
            value_span,
        } => {
            if at == At::Item {
                assert!(
                    line.is_none() && key.is_none() && value_span.is_none(),
                    "{ctx}"
                );
                return;
            }
            let (Some(span), Some(line), Some(key), Some(v)) = (span, line, key, value_span) else {
                return;
            };
            assert!(span.0 == line.0 && line.1 <= span.1, "{ctx}");
            assert!(line.0 <= key.0 && key.1 <= v.0 && v.1 <= line.1, "{ctx}");
            assert!(input[line.0..key.0].ends_with("#+"), "{ctx}");
            assert_eq!(&input[key.0..key.1], name, "{ctx}");
            assert_eq!(&input[v.0..v.1], value, "{ctx}");
        }
        Block::Quote { children, .. } | Block::Custom { children, .. } => {
            let inner = if at == At::Item { At::Item } else { At::Body };
            for child in children {
                check_node(input, inner, child, ctx);
            }
        }
        Block::List { items, .. } => check_items(input, items, ctx),
        _ => {}
    }
}

fn check_items(input: &str, items: &[ListItem], ctx: &str) {
    for item in items {
        for block in &item.content {
            check_node(input, At::Item, block, ctx);
        }
        check_items(input, &item.items, ctx);
    }
}

#[test]
fn span_invariants_hold_on_every_harness_input() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/harness");
    let mut checked = 0usize;
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    for path in paths {
        let Ok(serde_json::Value::Array(cases)) =
            serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&path).unwrap())
        else {
            continue;
        };
        for case in cases {
            let Some(input) = case.get("input").and_then(|v| v.as_str()) else {
                continue;
            };
            let format = case.get("format").and_then(|v| v.as_str()).unwrap_or("md");
            let format = if format == "org" { "org" } else { "md" };
            let Some(projection) = lsdoc::__try_parse_format_v2(input, format) else {
                continue;
            };
            let blocks = projection.blocks;
            let ctx = format!("{} {format} {input:?}", path.display());
            for block in &blocks {
                check_node(input, At::Root, block, &ctx);
            }
            checked += 1;
        }
    }
    assert!(checked > 2000, "only {checked} inputs");
}

/// A `>` quote whose body holds a generic drawer keeps its children's spans local to the
/// quote body (no source remap), so no child carries parts: every part present slices
/// the source exactly, and these are absent.
#[test]
fn quote_with_generic_drawer_children_carry_no_parts() {
    fn no_parts(blocks: &[Block]) -> bool {
        blocks.iter().all(|b| match b {
            Block::Properties {
                drawers, entries, ..
            } => drawers.is_empty() && entries.is_empty(),
            Block::Drawer { open, close, .. } => open.is_none() && close.is_none(),
            Block::Directive {
                line,
                key,
                value_span,
                ..
            } => line.is_none() && key.is_none() && value_span.is_none(),
            Block::Quote { children, .. } | Block::Custom { children, .. } => no_parts(children),
            _ => true,
        })
    }
    let cases = [
        "> :LOGBOOK:\n> :END:\n> #+x: y\n",
        ">:LOGBOOK:\n>:END:\n>#+x: y\n",
        "  > :LOGBOOK:\n  > :END:\n  > #+x: y\n",
        "> #+x: y\n> :NOTES:\n> :END:\n",
        "#+BEGIN_NOTE\n> :LOGBOOK:\n> :END:\n> #+x: y\n#+END_NOTE\n",
    ];
    for case in cases {
        for input in [case.to_string(), crlf(case)] {
            let blocks = lsdoc::parse(&input, "org");
            let quotes: Vec<&Block> = blocks
                .iter()
                .flat_map(|b| match b {
                    Block::Custom { children, .. } => children.iter().collect::<Vec<_>>(),
                    other => vec![other],
                })
                .filter(|b| matches!(b, Block::Quote { .. }))
                .collect();
            assert!(!quotes.is_empty(), "{input:?}: {blocks:?}");
            for q in quotes {
                let Block::Quote { children, .. } = q else {
                    unreachable!()
                };
                assert!(no_parts(children), "{input:?}: {children:?}");
            }
        }
    }
}
