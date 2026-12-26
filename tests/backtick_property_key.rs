//! A Markdown property's key never begins with a backtick (DIVERGENCES D52, intentional): a
//! line that opens with one, after its leading blanks, is ordinary text and its code spans
//! are read as everywhere. mldoc reads `` `a:: b` tail `` as the property `` `a ``.

use lsdoc::ast::Block;
use serde_json::Value;

/// `(what the line is, input, the blocks as [`block`] writes them)`.
type Case = (&'static str, &'static str, &'static [&'static str]);

fn span(node: &Value) -> String {
    match node.get("span").filter(|s| !s.is_null()) {
        Some(s) => format!(" {}..{}", s[0], s[1]),
        None => String::new(),
    }
}

fn list(node: &Value, key: &str, sep: &str, f: impl Fn(&Value) -> String) -> Option<String> {
    let nodes = node.get(key)?.as_array()?;
    Some(nodes.iter().map(f).collect::<Vec<_>>().join(sep))
}

fn inline(node: &Value) -> String {
    let text = node.get("text").or(node.get("full"));
    let text = text.map(Value::to_string).unwrap_or_default();
    format!("{}{text}{}", node["k"].as_str().unwrap(), span(node))
}

fn item(node: &Value) -> String {
    let name = list(node, "name", ", ", inline).map(|n| format!(" [{n}]"));
    let content = list(node, "content", " | ", block).unwrap();
    format!("item{} {{{content}}}", name.unwrap_or_default())
}

/// `kind start..end`, then its properties, code, inline nodes and children.
fn block(node: &Value) -> String {
    let mut s = format!("{}{}", node["kind"].as_str().unwrap(), span(node));
    let pair = |p: &Value| format!("{}={}", p[0].as_str().unwrap(), p[1].as_str().unwrap());
    if let Some(props) = list(node, "props", " ; ", pair) {
        s += &format!(" {props}");
    }
    if let Some(code) = node.get("code") {
        s += &format!(" {} {code}", node["lang"].as_str().unwrap());
    }
    if let Some(nodes) = list(node, "inline", ", ", inline) {
        s += &format!(" [{nodes}]");
    }
    if let Some(nodes) = list(node, "children", " | ", block) {
        s += &format!(" {{{nodes}}}");
    }
    if let Some(items) = list(node, "items", " | ", item) {
        s += &format!(" {{{items}}}");
    }
    s
}

/// Every text and code node covers its own text in the source.
fn check_slices(input: &str, node: &Value) {
    if let (Some(text), Some(s)) = (node.get("text"), node.get("span")) {
        let slice = &input[s[0].as_u64().unwrap() as usize..s[1].as_u64().unwrap() as usize];
        let text = text.as_str().unwrap();
        match node["k"].as_str().unwrap() {
            "code" => assert!(
                slice.starts_with('`') && slice.ends_with('`') && slice.contains(text),
                "{input:?}: {slice:?}"
            ),
            _ => assert_eq!(slice, text, "{input:?}"),
        }
    }
    match node {
        Value::Array(nodes) => nodes.iter().for_each(|n| check_slices(input, n)),
        Value::Object(fields) => fields.values().for_each(|n| check_slices(input, n)),
        _ => {}
    }
}

fn check(format: &str, cases: &[Case]) {
    for (name, input, expected) in cases {
        let blocks = lsdoc::parse(input, format);
        let json = serde_json::to_value(&blocks).unwrap();
        let got: Vec<String> = json.as_array().unwrap().iter().map(block).collect();
        assert_eq!(got, *expected, "{name}: {input:?}");
        check_slices(input, &json);

        let parts = serde_json::to_value(lsdoc::parse_with_source_parts(input, format)).unwrap();
        let got: Vec<String> = parts.as_array().unwrap().iter().map(block).collect();
        assert_eq!(got, *expected, "{name}, with source parts: {input:?}");
    }
}

#[test]
fn code_that_opens_a_line_is_text() {
    check(
        "md",
        &[
            (
                "a code span with a colon pair at the start of a bullet",
                "- `a:: b` tail",
                &[
                    r#"bullet 0..14 [code"a:: b" 2..9, plain" tail" 9..14]"#,
                ],
            ),
            (
                "a code span left open at its line end",
                "- `a b\ncontinued` tail",
                &[
                    r#"bullet 0..7 [plain"`a b" 2..6]"#,
                    r#"paragraph 7..22 [plain"continued` tail" 7..22]"#,
                ],
            ),
            (
                "an open backtick before a colon pair",
                "- `a:: b\ncontinued` tail",
                &[
                    r#"bullet 0..9 [plain"`a:: b" 2..8]"#,
                    r#"paragraph 9..24 [plain"continued` tail" 9..24]"#,
                ],
            ),
            (
                "then a line that is all code",
                "- `a:: b\n``inside``\ncontinued` tail",
                &[
                    r#"bullet 0..9 [plain"`a:: b" 2..8]"#,
                    r#"paragraph 9..35 [code"inside" 9..19, break 19..20, plain"continued` tail" 20..35]"#,
                ],
            ),
            (
                "then a line that looks like a fence, and a second such line",
                "- `a:: b\n```inside\ncontinued` tail\n`x:: y`",
                &[
                    r#"bullet 0..9 [plain"`a:: b" 2..8]"#,
                    r#"paragraph 9..42 [plain"```inside" 9..18, break 18..19, plain"continued` tail" 19..34, break 34..35, code"x:: y" 35..42]"#,
                ],
            ),
            (
                "after a fence that holds such a line",
                "- ```sh\n`x:: 1\n```\n`a:: b` tail",
                &[
                    r#"bullet 0..2 []"#,
                    r#"src 2..19 sh "`x:: 1\n""#,
                    r#"paragraph 19..31 [code"a:: b" 19..26, plain" tail" 26..31]"#,
                ],
            ),
            (
                "after a fence whose line is left open",
                "- intro\n```\n`example:: unfinished\n```\n`a:: b` tail",
                &[
                    r#"bullet 0..8 [plain"intro" 2..7]"#,
                    r#"src 8..38  "`example:: unfinished\n""#,
                    r#"paragraph 38..50 [code"a:: b" 38..45, plain" tail" 45..50]"#,
                ],
            ),
            (
                "a real fence after an open backtick",
                "- intro\n```\nx\n```\n`unfinished\n```text\nexample:: one\nend`\nprivate:: example\n```",
                &[
                    r#"bullet 0..8 [plain"intro" 2..7]"#,
                    r#"src 8..18  "x\n""#,
                    r#"paragraph 18..30 [plain"`unfinished" 18..29, break 29..30]"#,
                    r#"src 30..78 text "example:: one\nend`\nprivate:: example\n""#,
                ],
            ),
            (
                "after a fence, then a line that looks like a fence",
                "- intro\n```\ncode\n```\n`a:: b\n```inside continued` tail",
                &[
                    r#"bullet 0..8 [plain"intro" 2..7]"#,
                    r#"src 8..21  "code\n""#,
                    r#"paragraph 21..53 [plain"`a:: b" 21..27, break 27..28, plain"``" 28..30, code"inside continued" 30..48, plain" tail" 48..53]"#,
                ],
            ),
            (
                "two backticks",
                "- ``a:: b`` tail",
                &[
                    r#"bullet 0..16 [code"a:: b" 2..11, plain" tail" 11..16]"#,
                ],
            ),
            (
                "on a later line, with references inside and outside the code",
                "- body\n`tine.view:: [[Inside]] grid` and [[Outside]]",
                &[
                    r#"bullet 0..7 [plain"body" 2..6]"#,
                    r#"paragraph 7..52 [code"tine.view:: [[Inside]] grid" 7..36, plain" and " 36..41, link"[[Outside]]" 41..52]"#,
                ],
            ),
            (
                "after a real property",
                "- real:: x\n`tine.view:: grid`",
                &[
                    r#"bullet 0..2 []"#,
                    r#"properties 2..11 real=x"#,
                    r#"paragraph 11..29 [code"tine.view:: grid" 11..29]"#,
                ],
            ),
            (
                "a real property between open backticks",
                "- `code\na:: b\nend` tail",
                &[
                    r#"bullet 0..8 [plain"`code" 2..7]"#,
                    r#"properties 8..14 a=b"#,
                    r#"paragraph 14..23 [plain"end` tail" 14..23]"#,
                ],
            ),
            (
                "no colon pair, a line that looks like a fence",
                "- `a b\n```inside\ncontinued` tail\nz",
                &[
                    r#"bullet 0..7 [plain"`a b" 2..6]"#,
                    r#"paragraph 7..34 [plain"```inside" 7..16, break 16..17, plain"continued` tail" 17..32, break 32..33, plain"z" 33..34]"#,
                ],
            ),
            (
                "no colon pair, a line that is all code",
                "- `a b\n``inside``\ncontinued` tail",
                &[
                    r#"bullet 0..7 [plain"`a b" 2..6]"#,
                    r#"paragraph 7..33 [code"inside" 7..17, break 17..18, plain"continued` tail" 18..33]"#,
                ],
            ),
        ],
    );
}

#[test]
fn wherever_a_property_could_start() {
    check(
        "md",
        &[
            (
                "a heading title",
                "# `a:: b` tail",
                &[r#"heading 0..14 [code"a:: b" 2..9, plain" tail" 9..14]"#],
            ),
            (
                "after a task marker",
                "- TODO `a:: b`",
                &[r#"bullet 0..14 [code"a:: b" 7..14]"#],
            ),
            (
                "a line that joins the paragraph around it",
                "a\n`b:: c`\nd",
                &[
                    r#"paragraph 0..11 [plain"a" 0..1, break 1..2, code"b:: c" 2..9, break 9..10, plain"d" 10..11]"#,
                ],
            ),
            (
                "a quote",
                "> x\n> `a:: b` c",
                &[
                    r#"quote 0..15 {paragraph [plain"x" 2..3, break 3..4, code"a:: b" 6..13, plain" c" 13..15, break 15..15]}"#,
                ],
            ),
            (
                "the lazy line of a quote",
                "> x\n`a:: b`",
                &[
                    r#"quote 0..11 {paragraph [plain"x" 2..3, break 3..4, code"a:: b" 4..11, break 11..11]}"#,
                ],
            ),
            (
                "after a quote",
                "> x\n\n`a:: b`",
                &[
                    r#"quote 0..4 {paragraph [plain"x" 2..3, break 3..4]}"#,
                    r#"paragraph 5..12 [code"a:: b" 5..12]"#,
                ],
            ),
            (
                "a quote container",
                "#+BEGIN_QUOTE\n`a:: b` c\nd\n#+END_QUOTE",
                &[
                    r#"quote 0..37 {paragraph 14..26 [code"a:: b" 14..21, plain" c" 21..23, break 23..24, plain"d" 24..25, break 25..26]}"#,
                ],
            ),
            (
                "list items",
                "* `a:: b` c\n* x\n  `c:: d`",
                &[
                    r#"list 0..25 {item {paragraph 0..9 [code"a:: b" 2..9, plain" c" 9..11]} | item {paragraph 0..9 [plain"x" 14..15, break 15..16, code"c:: d" 18..25]}}"#,
                ],
            ),
            (
                "after a list item and a blank line",
                "+ x\n\n  `a:: b`",
                &[
                    r#"list 0..5 {item {paragraph 0..1 [plain"x" 2..3]}}"#,
                    r#"paragraph 5..14 [plain"  " 5..7, code"a:: b" 7..14]"#,
                ],
            ),
            (
                "a definition term",
                "`a:: b`\n: def",
                &[r#"list 0..13 {item [code"a:: b" 0..7] {paragraph [plain"def" 10..13]}}"#],
            ),
            (
                "leading blanks",
                "- x\n  `a:: b` tail",
                &[
                    r#"bullet 0..4 [plain"x" 2..3]"#,
                    r#"paragraph 4..18 [plain"  " 4..6, code"a:: b" 6..13, plain" tail" 13..18]"#,
                ],
            ),
            (
                "a leading tab",
                "- x\n\t `a:: b`",
                &[
                    r#"bullet 0..4 [plain"x" 2..3]"#,
                    r#"paragraph 4..13 [plain"\t " 4..6, code"a:: b" 6..13]"#,
                ],
            ),
            (
                "a leading form feed and SUB",
                "\u{c}\u{1a}`a:: b`",
                &[r#"paragraph 0..9 [plain"\f\u001a" 0..2, code"a:: b" 2..9]"#],
            ),
            (
                "CRLF",
                "`a:: b`\r\nk:: v\r\n`c:: d` e\r\n",
                &[
                    r#"paragraph 0..9 [code"a:: b" 0..7, break 7..8, break 8..9]"#,
                    r#"properties 9..16 k=v"#,
                    r#"paragraph 16..27 [code"c:: d" 16..23, plain" e" 23..25, break 25..26, break 26..27]"#,
                ],
            ),
            (
                "bare CR",
                "`a:: b`\r`c:: d`\ne",
                &[
                    r#"paragraph 0..17 [code"a:: b" 0..7, break 7..8, code"c:: d" 8..15, break 15..16, plain"e" 16..17]"#,
                ],
            ),
            (
                "between two properties",
                "k:: v\n`a:: b`\nl:: w",
                &[
                    r#"properties 0..6 k=v"#,
                    r#"paragraph 6..14 [code"a:: b" 6..13, break 13..14]"#,
                    r#"properties 14..19 l=w"#,
                ],
            ),
            (
                "before and after a property group",
                "`a:: b`\nk:: v\n#+c: d\n`e:: f`\n",
                &[
                    r#"paragraph 0..8 [code"a:: b" 0..7, break 7..8]"#,
                    r#"properties 8..21 k=v ; c=d"#,
                    r#"paragraph 21..29 [code"e:: f" 21..28, break 28..29]"#,
                ],
            ),
            (
                "an empty value",
                "`a::",
                &[r#"paragraph 0..4 [plain"`a::" 0..4]"#],
            ),
            (
                "after a property drawer",
                ":PROPERTIES:\n:k: v\n:END:\n`a:: b` c",
                &[
                    r#"properties 0..25 k=v"#,
                    r#"paragraph 25..34 [code"a:: b" 25..32, plain" c" 32..34]"#,
                ],
            ),
            (
                "on the closer line of a property drawer",
                ":PROPERTIES:\n:k: v\n:END:`a:: b` c",
                &[
                    r#"properties 0..24 k=v"#,
                    r#"paragraph 24..33 [code"a:: b" 24..31, plain" c" 31..33]"#,
                ],
            ),
            (
                "in a drawer that lists `key:: value` lines",
                ":PROPERTIES:\na:: 1\n`b:: 2` x\n:END:\nz",
                &[r#"drawer 0..35"#, r#"paragraph 35..36 [plain"z" 35..36]"#],
            ),
            (
                "in a drawer left open",
                ":PROPERTIES:\n`a:: b`\nx",
                &[
                    r#"paragraph 0..22 [plain":PROPERTIES:" 0..12, break 12..13, code"a:: b" 13..20, break 20..21, plain"x" 21..22]"#,
                ],
            ),
            (
                "a drawer property is not a `key::` line",
                ":PROPERTIES:\n:`a: b\n:END:",
                &[r#"properties 0..25 `a=b"#],
            ),
            (
                "a fence whose language holds a colon pair",
                "```x:: y\ncode\n```",
                &[r#"src 0..17 x:: "code\n""#],
            ),
            (
                "a fence between two properties",
                "k:: v\n```x:: y\ncode\n```\nl:: w",
                &[
                    r#"properties 0..6 k=v"#,
                    r#"src 6..24 x:: "code\n""#,
                    r#"properties 24..29 l=w"#,
                ],
            ),
            (
                "three backticks that no fence closes",
                "```x:: y\ncode",
                &[r#"paragraph 0..13 [plain"```x:: y" 0..8, break 8..9, plain"code" 9..13]"#],
            ),
            (
                "three backticks closed on their line",
                "```x:: y``` z",
                &[r#"paragraph 0..13 [code"`x:: y" 0..10, plain"` z" 10..13]"#],
            ),
        ],
    );
}

#[test]
fn org_is_unchanged() {
    check(
        "org",
        &[
            (
                "Org",
                "`a:: b` c",
                &[r#"paragraph 0..9 [plain"`a:: b` c" 0..9]"#],
            ),
            (
                "Org, a directive before",
                "#+k: v\n`a:: b`",
                &[
                    r#"directive 0..7"#,
                    r#"paragraph 7..14 [plain"`a:: b`" 7..14]"#,
                ],
            ),
        ],
    );
}

#[test]
fn references_come_from_the_text_outside_the_code() {
    let input = "- body\n`tine.view:: [[Inside]] grid` and [[Outside]]";
    assert_eq!(lsdoc::refs(input, "md").page, ["Outside"]);
}

#[test]
fn the_line_reader_and_the_older_parser_agree() {
    for line in ["`a:: b`", " \t`a:: b", "``a::", "```x:: y", "\u{c}`a:: b"] {
        assert_eq!(lsdoc::markdown_property_line(line), None, "{line:?}");
        let blocks = lsdoc::__parse_format_legacy(line, "md").blocks;
        assert!(
            !blocks.iter().any(|b| matches!(b, Block::Properties { .. })),
            "{line:?}: {blocks:?}"
        );
    }
    // A backtick anywhere else in a key stays legal.
    assert_eq!(
        lsdoc::markdown_property_line(" a`b`:: c "),
        Some((1..5, 8..9))
    );
}
