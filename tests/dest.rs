use lsdoc::ast::{Block, Inline, Span};
#[test]
fn dest_bytes() {
    for (fmt, token, start, expect) in [
        ("md", "[same](same)", 7, "same"),
        ("md", "[a [b]](a(b)c)", 8, "a(b)c"),
        ("md", r#"[x](<a b> "T")"#, 5, "a b"),
        ("md", r#"[x](a "bad" extra)"#, 4, r#"a "bad" extra"#),
        ("md", "[x]()", 4, ""),
        ("md", "[x](   )", 7, ""),
        ("md", "[x]([[P]])", 6, "P"),
        ("md", "[x](((b)))", 6, "b"),
        ("md", r"[x](a\(b\))", 4, r"a\(b\)"),
        ("md", "![a](foo.png){:width 40}", 5, "foo.png"),
        ("md", "![a](data:x;base64,QQ==)", 5, "data:x;base64,QQ=="),
        ("md", "<mailto:a@b.cc>", 1, "mailto:a@b.cc"),
        ("md", "https://a.org/b(c).", 0, "https://a.org/b(c)"),
        ("md", "[x](https:////a)", 4, "https:////a"),
        ("md", "[x](a[[P]]b)", 4, "a[[P]]b"),
        ("md", "[[一]]", 2, "一"),
        ("org", "[[file:a.org][label]]", 2, "file:a.org"),
        ("org", "[[file:a.org]]", 2, "file:a.org"),
        (
            "org",
            "[[file:../pages/My%20Page.org][A]]",
            2,
            "file:../pages/My%20Page.org",
        ),
        ("org", "<https://example.org/p>", 1, "https://example.org/p"),
        ("org", "[[a][a]]", 2, "a"),
        ("org", "[[https:a][L]]", 2, "https:a"),
        ("org", "[[://x]]", 2, "://x"),
        ("org", "[[x][a [b] c]]", 2, "x"),
        ("org", r"[[a\]b][L]]", 2, r"a\]b"),
        ("org", "[[α][字]]", 2, "α"),
        ("org", "((b))", 2, "b"),
        ("md", "((b))", 2, "b"),
    ] {
        let prefix = "é🙂 ";
        let src = format!("{prefix}{token}");
        let nodes = lsdoc::inline(&src, fmt);
        let (whole, d) = nodes
            .iter()
            .find_map(|n| match n {
                Inline::Link {
                    span: Some(s),
                    dest_span: Some(d),
                    ..
                } => Some((s, d.span())),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{src}: {nodes:?}"));
        let i = prefix.len() + start;
        assert_eq!(d, Span(i, i + expect.len()), "{src}");
        assert_eq!(&src[d.0..d.1], expect);
        assert!(whole.0 <= d.0 && whole.1 >= d.1);
        assert!(!serde_json::to_string(&nodes).unwrap().contains("dest_span"));
    }
}
#[test]
fn nested_and_mapped() {
    for (fmt, s, d) in [
        ("md", "> é\r\n> [lab](<a b> \"T\")", "a b"),
        ("md", "**[é](x)**", "x"),
        ("org", "* é [[file:a.org][*L*]]", "file:a.org"),
    ] {
        let b = lsdoc::parse(s, fmt);
        fn find(b: &[Block]) -> Option<Span> {
            for n in b {
                match n {
                    Block::Paragraph { inline, .. }
                    | Block::Heading { inline, .. }
                    | Block::Bullet { inline, .. } => {
                        if let Some(sp) = links(inline) {
                            return Some(sp);
                        }
                    }
                    Block::Quote { children, .. } => {
                        if let Some(sp) = find(children) {
                            return Some(sp);
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        fn links(ns: &[Inline]) -> Option<Span> {
            ns.iter().find_map(|n| match n {
                Inline::Link {
                    dest_span: Some(d), ..
                } => Some(d.span()),
                Inline::Emphasis { children, .. } => links(children),
                _ => None,
            })
        }
        let pos = s.find(d).unwrap();
        assert_eq!(find(&b), Some(Span(pos, pos + d.len())), "{b:?}");
        assert!(!lsdoc::blocks_to_json(&b).unwrap().contains("dest_span"));
    }
    for (fmt, s) in [
        ("md", "[[outer [[inner]]]]"),
        ("org", "[[outer [[inner]]]]"),
        ("md", "[a](broken"),
        ("md", "<a@b.com>"),
        ("org", "<a@b.com>"),
    ] {
        assert!(!lsdoc::inline(s, fmt)
            .iter()
            .any(|n| matches!(n, Inline::Link { .. })));
    }
}

#[test]
fn fast_and_general_paths_and_containers() {
    // Fast path vs general path (emphasis forces general resolver) for page ref, block ref, and bare URL at byte 0.
    for (src, expect) in [
        ("[[P]]", "P"),
        ("*e* [[P]]", "P"),
        ("((b-1))", "b-1"),
        ("*e* ((b-1))", "b-1"),
        ("https://example.org", "https://example.org"),
        ("*e* https://example.org", "https://example.org"),
    ] {
        let nodes = lsdoc::inline(src, "md");
        let (whole, d) = nodes
            .iter()
            .find_map(|n| match n {
                Inline::Link {
                    span: Some(s),
                    dest_span: Some(d),
                    ..
                } => Some((s, d.span())),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{src}: {nodes:?}"));
        let pos = src.find(expect).unwrap();
        assert_eq!(d, Span(pos, pos + expect.len()), "{src}");
        assert_eq!(&src[d.0..d.1], expect, "{src}");
        assert!(whole.0 <= d.0 && d.1 <= whole.1, "{src}");
    }

    // Offset walkers on multi-block headings/bullets and CRLF #+BEGIN_QUOTE / > quotes with nested label links.
    let doc = "intro\n\n## é [lab](https://example.org \"T\")\n\n> é\r\n> [**[[p]]**](<Ω x> \"title\")\r\n\r\n#+BEGIN_QUOTE\r\n[q](dest)\r\n#+END_QUOTE\r\n";
    let blocks = lsdoc::parse(doc, "md");
    let mut found = Vec::new();
    fn collect<'a>(blocks: &[Block], doc: &'a str, out: &mut Vec<(&'a str, Span)>) {
        fn walk_inlines<'a>(ns: &[Inline], doc: &'a str, out: &mut Vec<(&'a str, Span)>) {
            for n in ns {
                match n {
                    Inline::Link {
                        label,
                        span: Some(whole),
                        dest_span: Some(d),
                        ..
                    } => {
                        let sp = d.span();
                        assert!(whole.0 <= sp.0 && sp.1 <= whole.1);
                        out.push((&doc[sp.0..sp.1], sp));
                        walk_inlines(label, doc, out);
                    }
                    Inline::Emphasis { children, .. }
                    | Inline::Subscript { children, .. }
                    | Inline::Superscript { children, .. }
                    | Inline::Tag { children, .. } => walk_inlines(children, doc, out),
                    _ => {}
                }
            }
        }
        for b in blocks {
            match b {
                Block::Paragraph { inline, .. }
                | Block::Heading { inline, .. }
                | Block::Bullet { inline, .. } => walk_inlines(inline, doc, out),
                Block::Quote { children, .. } | Block::Custom { children, .. } => {
                    collect(children, doc, out)
                }
                _ => {}
            }
        }
    }
    collect(&blocks, doc, &mut found);
    let slices: Vec<&str> = found.iter().map(|(s, _)| *s).collect();
    assert_eq!(slices, vec!["https://example.org", "Ω x", "p", "dest"]);

    // List-item inline spans are remapped into the document envelope while keeping dest_span in sync with whole span.
    let list_doc = "prefix\n1. [lab](target)\n";
    let list_blocks = lsdoc::parse(list_doc, "md");
    let Block::List { items, .. } = &list_blocks[1] else {
        panic!("{list_blocks:?}");
    };
    let Block::Paragraph { inline, .. } = &items[0].content[0] else {
        panic!("{items:?}");
    };
    let Inline::Link {
        span: Some(whole),
        dest_span: Some(d),
        ..
    } = &inline[0]
    else {
        panic!("{inline:?}");
    };
    let pos = list_doc.find("[lab](target)").unwrap();
    assert_eq!(*whole, Span(pos, pos + "[lab](target)".len()));
    assert_eq!(d.span(), Span(pos + 6, pos + 12));
    assert_eq!(&list_doc[d.span().0..d.span().1], "target");

    // Org `>` quote holding a drawer still remaps inline whole/dest_span in sync into the quote source.
    let org_quote = "prefix\n\n> :DRAWER:\n> body\n> :END:\n> [[file:a.org][L]]\n";
    let org_blocks = lsdoc::parse(org_quote, "org");
    let Block::Quote { children, .. } = &org_blocks[1] else {
        panic!("{org_blocks:?}");
    };
    let link = children.iter().find_map(|b| match b {
        Block::Paragraph { inline, .. } => inline.iter().find_map(|n| match n {
            Inline::Link {
                span: Some(whole),
                dest_span: Some(d),
                ..
            } => Some((*whole, d.span())),
            _ => None,
        }),
        _ => None,
    });
    let (q_whole, q_dest) = link.expect("expected link in org quote");
    assert!(q_whole.0 <= q_dest.0 && q_dest.1 <= q_whole.1);
    assert_eq!(&org_quote[q_whole.0..q_whole.1], "[[file:a.org][L]]");
    assert_eq!(&org_quote[q_dest.0..q_dest.1], "file:a.org");
}
#[test]
fn label_has_its_own_range_and_old_wire_has_none() {
    let source = r#"[**[[p]]**](<Ω x> "title")"#;
    let input = lsdoc::inline(source, "md");
    let [Inline::Link {
        dest_span: Some(outer),
        label,
        ..
    }] = input.as_slice()
    else {
        panic!("{input:?}")
    };
    let [Inline::Emphasis { children, .. }] = label.as_slice() else {
        panic!()
    };
    let [Inline::Link {
        dest_span: Some(inner),
        ..
    }] = children.as_slice()
    else {
        panic!()
    };
    assert_eq!(outer.span(), Span(13, 17));
    assert_eq!(inner.span(), Span(5, 6));
    let wire = serde_json::to_string(&input).unwrap();
    assert!(!wire.contains("dest_span"));
    let old: Vec<Inline> = serde_json::from_str(&wire).unwrap();
    assert!(matches!(
        old.as_slice(),
        [Inline::Link {
            dest_span: None,
            title: Some(t),
            ..
        }] if t.as_str() == "title"
    ));
    // Derived PartialEq includes dest_span, so a parsed node compares unequal to its JSON copy.
    assert_ne!(input, old);

    // Explicit pre-v0.5.17 JSON without dest_span deserializes cleanly.
    let legacy: Inline = serde_json::from_str(
        r#"{"k":"link","url":{"type":"search","v":"a b"},"full":"[x](a b)","title":"T","span":[0,8]}"#,
    )
    .unwrap();
    assert!(matches!(
        legacy,
        Inline::Link {
            dest_span: None,
            title: Some(t),
            span: Some(Span(0, 8)),
            ..
        } if t.as_str() == "T"
    ));
}
#[test]
fn lengths_are_not_provenance() {
    fn one<'a>(s: &'a str, fmt: &str) -> (lsdoc::ast::Url, &'a str) {
        let v = lsdoc::inline(s, fmt);
        let [Inline::Link {
            url,
            dest_span: Some(d),
            ..
        }] = v.as_slice()
        else {
            panic!("{v:?}")
        };
        let Span(a, b) = d.span();
        (url.clone(), &s[a..b])
    }
    for (a, b, f) in [
        ("[l](https://a)", "[l](https:////a)", "md"),
        ("[[https:a][L]]", "[[https://a][L]]", "org"),
    ] {
        let (u, x) = one(a, f);
        let (v, y) = one(b, f);
        assert_eq!(u, v);
        assert_ne!(x, y);
    }
    for (s, f, d) in [
        (r#"[x](<a\>b> "t")"#, "md", r"a\>b"),
        ("[l](<>)", "md", "<>"),
        ("[l](   a  )", "md", "a"),
        ("[[  P  ]]", "org", "  P  "),
        ("[[https://a][]]", "org", "https://a"),
        ("[[:x][L]]", "org", ":x"),
        ("[[https:/a][L]]", "org", "https:/a"),
        ("[l](file:///q.md)", "md", "file:///q.md"),
        ("[[x][L]]{:width 40}", "org", "x"),
    ] {
        assert_eq!(one(s, f).1, d);
    }
}
