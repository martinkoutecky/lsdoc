//! DIVERGENCES D52 (intentional): raw HTML that opens a line is inline HTML in the line's
//! title or paragraph unless the rest of the line is only whitespace and more HTML. mldoc
//! splits `- <b>x</b> rest` into an empty title, a `Raw_Html` block and a paragraph
//! (logseq/mldoc#100); lsdoc reads it like the same tag mid-line. The harness proves every
//! corpus row of this family against mldoc (`line-start-inline-html` classifier); these
//! tests pin the exact trees and source spans.

fn blocks(input: &str, format: &str) -> serde_json::Value {
    serde_json::from_str(&lsdoc::blocks_to_json(&lsdoc::parse(input, format)).unwrap()).unwrap()
}

fn json(s: &str) -> serde_json::Value {
    serde_json::from_str(s).unwrap()
}

#[test]
fn line_start_html_before_text_is_inline() {
    let cases = [
        (
            "md",
            "- <mark style=\"background-color: red\">x</mark> rest",
            r#"[{"kind":"bullet","level":1,"inline":[{"k":"inline_html","text":"<mark style=\"background-color: red\">x</mark>","span":[2,46]},{"k":"plain","text":" rest","span":[46,51]}],"span":[0,51]}]"#,
        ),
        (
            "md",
            "- TODO [#A] <mark>x</mark> rest",
            r#"[{"kind":"bullet","level":1,"inline":[{"k":"inline_html","text":"<mark>x</mark>","span":[12,26]},{"k":"plain","text":" rest","span":[26,31]}],"marker":"TODO","priority":"A","span":[0,31]}]"#,
        ),
        // A later line of the block, CRLF, a run of tags before the text.
        (
            "md",
            "- title\r\n  <b>a</b> <i>b</i> rest\r\n",
            r#"[{"kind":"bullet","level":1,"inline":[{"k":"plain","text":"title","span":[2,7]}],"span":[0,9]},{"kind":"paragraph","inline":[{"k":"plain","text":"  ","span":[9,11]},{"k":"inline_html","text":"<b>a</b>","span":[11,19]},{"k":"plain","text":" ","span":[19,20]},{"k":"inline_html","text":"<i>b</i>","span":[20,28]},{"k":"plain","text":" rest","span":[28,33]},{"k":"break","span":[33,34]},{"k":"break","span":[34,35]}],"span":[9,35]}]"#,
        ),
        // The line no longer ends the paragraph above it.
        (
            "md",
            "para\n<mark>x</mark> rest",
            r#"[{"kind":"paragraph","inline":[{"k":"plain","text":"para","span":[0,4]},{"k":"break","span":[4,5]},{"k":"inline_html","text":"<mark>x</mark>","span":[5,19]},{"k":"plain","text":" rest","span":[19,24]}],"span":[0,24]}]"#,
        ),
        (
            "org",
            "* TODO <mark>x</mark> rest",
            r#"[{"kind":"bullet","level":1,"inline":[{"k":"inline_html","text":"<mark>x</mark>","span":[7,21]},{"k":"plain","text":" rest","span":[21,26]}],"marker":"TODO","span":[0,26]}]"#,
        ),
    ];
    for (format, input, expected) in cases {
        assert_eq!(blocks(input, format), json(expected), "{format} {input:?}");
    }
}

#[test]
fn line_start_html_title_matches_the_mid_line_reading() {
    // `- <tag>…` gives the title `- a <tag>…` gives, minus the leading `a ` and its 2 bytes.
    for (format, start, mid) in [
        ("md", "- <mark>x</mark> rest", "- a <mark>x</mark> rest"),
        ("md", "- TODO <b>x</b> rest", "- TODO a <b>x</b> rest"),
        ("org", "* <mark>x</mark> rest", "* a <mark>x</mark> rest"),
    ] {
        let mut want = blocks(mid, format);
        let title = want[0]["inline"].as_array_mut().unwrap();
        let first = title.remove(0);
        assert_eq!(first["text"], "a ", "{mid:?}");
        for node in title.iter_mut() {
            for edge in node["span"].as_array_mut().unwrap() {
                *edge = (edge.as_u64().unwrap() - 2).into();
            }
        }
        let end = want[0]["span"][1].as_u64().unwrap() - 2;
        want[0]["span"][1] = end.into();
        assert_eq!(blocks(start, format), want, "{format} {start:?}");
    }
}

#[test]
fn whole_line_and_multi_line_html_stay_blocks() {
    let cases = [
        (
            "md",
            "- <mark>x</mark>",
            r#"[{"kind":"bullet","level":1,"inline":[],"span":[0,2]},{"kind":"raw_html","text":"<mark>x</mark>","span":[2,16]}]"#,
        ),
        // The short last tag is HTML for the rule, though mldoc's 10-byte peek reads it as text.
        (
            "md",
            "- <b>a</b> <i>b</i>",
            r#"[{"kind":"bullet","level":1,"inline":[],"span":[0,2]},{"kind":"raw_html","text":"<b>a</b>","span":[2,10]},{"kind":"paragraph","inline":[{"k":"plain","text":" <i>b</i>","span":[10,19]}],"span":[10,19]}]"#,
        ),
        (
            "md",
            "- <div>a\nb</div> rest",
            r#"[{"kind":"bullet","level":1,"inline":[],"span":[0,2]},{"kind":"raw_html","text":"<div>a\nb</div>","span":[2,16]},{"kind":"paragraph","inline":[{"k":"plain","text":" rest","span":[16,21]}],"span":[16,21]}]"#,
        ),
        (
            "org",
            "* <mark>x</mark>",
            r#"[{"kind":"bullet","level":1,"inline":[],"span":[0,2]},{"kind":"raw_html","text":"<mark>x</mark>","span":[2,16]}]"#,
        ),
        // Under mldoc's 10-byte peek this is not HTML at all.
        (
            "md",
            "- <i>x</i>",
            r#"[{"kind":"bullet","level":1,"inline":[{"k":"plain","text":"<i>x</i>","span":[2,10]}],"span":[0,10]}]"#,
        ),
    ];
    for (format, input, expected) in cases {
        assert_eq!(blocks(input, format), json(expected), "{format} {input:?}");
    }
}

// D52 is a line-start and title-start rule. An element reached after another block on
// the same line keeps mldoc's split, so the heading after it stays in the outline.
#[test]
fn html_after_another_block_on_its_line_keeps_the_mldoc_split() {
    let cases = [
        (
            "md",
            "$$x$$ <mark>x</mark># h",
            r#"[{"kind":"displayed_math","text":"x","span":[0,5]},{"kind":"raw_html","text":"<mark>x</mark>","span":[5,20]},{"kind":"heading","level":1,"size":1,"inline":[{"k":"plain","text":"h","span":[22,23]}],"span":[20,23]}]"#,
        ),
        (
            "md",
            "[:div]<kbd>x</kbd>tail",
            r#"[{"kind":"hiccup","v":"[:div]","span":[0,6]},{"kind":"raw_html","text":"<kbd>x</kbd>","span":[6,18]},{"kind":"paragraph","inline":[{"k":"plain","text":"tail","span":[18,22]}],"span":[18,22]}]"#,
        ),
        // After multi-line HTML closes mid-line.
        (
            "md",
            "<div>\nx</div><mark>y</mark> rest",
            r#"[{"kind":"raw_html","text":"<div>\nx</div>","span":[0,13]},{"kind":"raw_html","text":"<mark>y</mark>","span":[13,27]},{"kind":"paragraph","inline":[{"k":"plain","text":" rest","span":[27,32]}],"span":[27,32]}]"#,
        ),
    ];
    for (format, input, expected) in cases {
        assert_eq!(blocks(input, format), json(expected), "{format} {input:?}");
    }
    let outline = lsdoc::parse_outline("$$x$$ <mark>x</mark># h", "md").unwrap();
    assert_eq!(
        outline.headers.len(),
        1,
        "the suffix heading is an outline entry"
    );
}

// `<!>` is no declaration, but its `>` is a closer, so a later `<!DOCTYPE html>` in the
// same body still is one.
#[test]
fn an_empty_declaration_does_not_hide_a_later_one() {
    let cases = [
        (
            "md",
            "<!>\n<!DOCTYPE html>",
            r#"[{"kind":"paragraph","inline":[{"k":"plain","text":"<!>","span":[0,3]},{"k":"break","span":[3,4]}],"span":[0,4]},{"kind":"raw_html","text":"<!DOCTYPE html>","span":[4,19]}]"#,
        ),
        (
            "org",
            "<mark>x</mark> <!>\r<mark>y</mark> <!DOCTYPE html>",
            r#"[{"kind":"paragraph","inline":[{"k":"inline_html","text":"<mark>x</mark>","span":[0,14]},{"k":"plain","text":" <!>","span":[14,18]},{"k":"break","span":[18,19]}],"span":[0,19]},{"kind":"raw_html","text":"<mark>y</mark>","span":[19,33]},{"kind":"raw_html","text":"<!DOCTYPE html>","span":[33,49]}]"#,
        ),
    ];
    for (format, input, expected) in cases {
        assert_eq!(blocks(input, format), json(expected), "{format} {input:?}");
    }
}
