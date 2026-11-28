//! `blocks_to_json_mapped`: the JSON of a tree with every position written through a
//! caller's map. With the identity map it is `blocks_to_json`, byte for byte, and both are
//! the bytes `serde` writes; with any other map exactly the positions change.

use lsdoc::ast::{Block, Inline, Span};
use serde_json::Value;

/// Tracked inputs, each parsed in both formats, with and without source parts.
const CORPORA: &[&str] = &[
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

/// Inputs that together reach every node kind the parser makes, and a `span_map`. The
/// only list is a definition list: the blocks inside a `*`, `+` or `1.` item are parsed
/// on their own and their spans are offsets into the item's content, not into the input,
/// so `parser_positions_move_with_the_input` cannot hold for them.
const FIXTURE: &[(&str, &str)] = &[
    ("md", "plain *em* **b** `c` [[Page]] ((11111111-1111-1111-1111-111111111111)) #tag {{embed [[x]]}} $x$ <span>h</span> [^1] [:b \"x\"] [l](http://a.b \"t\") ![i](a.png){:width 10}"),
    ("md", "hard  \nbreak\\\nnext"),
    ("md", "# Heading"),
    ("md", "- TODO [#A] bullet #t SCHEDULED: <2026-01-01 Thu>"),
    ("md", "- ## sized"),
    ("md", "> quote\n> more"),
    ("md", "#+BEGIN_NOTE\nn\n#+END_NOTE"),
    ("md", "| a | b |\n|:--|--:|\n| c | d |"),
    ("md", "[^1]: def"),
    ("md", "```js\ncode\n```"),
    ("md", "#+BEGIN_EXPORT html\nx\n#+END_EXPORT"),
    ("md", "#+BEGIN_COMMENT\nc\n#+END_COMMENT"),
    ("md", "<div>x</div>"),
    ("md", "$$\nx\n$$"),
    ("md", ":LOGBOOK:\nCLOCK: x\n:END:"),
    ("md", "#+TITLE: t"),
    ("md", "#+BEGIN_EXAMPLE\ne\n#+END_EXAMPLE"),
    ("md", "\\begin{equation}\nx\n\\end{equation}"),
    ("md", "a:: b\nc:: [[d]]"),
    ("md", "---"),
    ("md", "[:div \"x\"]"),
    ("md", "[[a [[b]] c]]"),
    ("md", "x <a@b.com> y"),
    ("md", "[1/2] [50%]"),
    ("md", "@@html: <b>x</b>@@"),
    ("md", "\\alpha \\Delta{}"),
    ("md", "a\\*b \\[c\\]"),
    ("md", "term\n: definition"),
    ("org", "* TODO [#A] h :tag:\nSCHEDULED: <2026-01-01 Thu>"),
    ("org", "# comment"),
    ("org", "a_{b} c^{d} =v= ~c~ <<t>> \\alpha [fn:1] [1/2]"),
    ("org", ":PROPERTIES:\n:a: b\n:END:"),
    ("org", "#+RESULTS:\n: x"),
    ("org", "#+BEGIN_SRC c\nx\n#+END_SRC"),
];

fn corpus_inputs() -> Vec<String> {
    let mut inputs = Vec::new();
    for file in CORPORA {
        let path = format!("{}/{file}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let Value::Array(entries) = serde_json::from_str(&text).unwrap() else {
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

/// Joins of one to four fixture inputs, from a fixed seed.
fn generated_inputs() -> Vec<String> {
    const JOINS: &[&str] = &["\n", "\n\n", " ", "\n  ", "\n> ", "\n- ", "\r\n"];
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = |n: usize| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as usize % n
    };
    (0..2000)
        .map(|_| {
            let mut input = String::from(FIXTURE[next(FIXTURE.len())].1);
            for _ in 0..next(4) {
                input.push_str(JOINS[next(JOINS.len())]);
                input.push_str(FIXTURE[next(FIXTURE.len())].1);
            }
            input
        })
        .collect()
}

fn trees(inputs: &[String]) -> Vec<Vec<Block>> {
    let mut trees = Vec::new();
    for input in inputs {
        for format in ["md", "org"] {
            trees.push(lsdoc::parse(input, format));
            trees.push(lsdoc::parse_with_source_parts(input, format));
        }
    }
    trees
}

#[test]
fn identity_map_writes_the_serde_bytes() {
    let mut inputs = corpus_inputs();
    inputs.extend(generated_inputs());
    for tree in trees(&inputs) {
        let serde = serde_json::to_string(&tree).unwrap();
        assert_eq!(lsdoc::blocks_to_json(&tree).unwrap(), serde);
        assert_eq!(lsdoc::blocks_to_json_mapped(&tree, &|p| p).unwrap(), serde);
    }
}

/// `mapped` is `plain` with `map` applied to both numbers of every `span` and to the middle
/// number of every `span_map` segment, and with every other value equal. Returns the number
/// of positions it checked.
fn assert_mapped(plain: &Value, mapped: &Value, map: &dyn Fn(usize) -> usize) -> usize {
    let position = |v: &Value| v.as_u64().expect("a position is a number") as usize;
    let mut checked = 0;
    let mut pending = vec![(plain, mapped)];
    while let Some((plain, mapped)) = pending.pop() {
        match (plain, mapped) {
            (Value::Object(p), Value::Object(m)) => {
                assert!(p.keys().eq(m.keys()), "keys differ: {p:?} vs {m:?}");
                for (key, value) in p {
                    let other = &m[key];
                    match key.as_str() {
                        "span" => {
                            let (Value::Array(ps), Value::Array(ms)) = (value, other) else {
                                panic!("span is not an array: {value}");
                            };
                            assert_eq!(ps.len(), 2);
                            assert_eq!(ms.len(), 2);
                            for (p, m) in ps.iter().zip(ms) {
                                assert_eq!(
                                    position(m),
                                    map(position(p)),
                                    "span {value} -> {other}"
                                );
                                checked += 1;
                            }
                        }
                        "span_map" => {
                            let (Value::Array(ps), Value::Array(ms)) = (value, other) else {
                                panic!("span_map is not an array: {value}");
                            };
                            assert_eq!(ps.len(), ms.len());
                            for (p, m) in ps.iter().zip(ms) {
                                let (p, m) = (p.as_array().unwrap(), m.as_array().unwrap());
                                assert_eq!(p.len(), 3);
                                assert_eq!(m.len(), 3);
                                assert_eq!(p[0], m[0], "a segment's text offset is not a position");
                                assert_eq!(position(&m[1]), map(position(&p[1])));
                                assert_eq!(p[2], m[2], "a segment's length is not a position");
                                checked += 1;
                            }
                        }
                        _ => pending.push((value, other)),
                    }
                }
            }
            (Value::Array(p), Value::Array(m)) => {
                assert_eq!(p.len(), m.len());
                pending.extend(p.iter().zip(m));
            }
            (p, m) => assert_eq!(p, m, "a value that is not a position changed"),
        }
    }
    checked
}

fn assert_tree_mapped(tree: &[Block], map: &dyn Fn(usize) -> usize) -> usize {
    let plain: Value = serde_json::from_str(&lsdoc::blocks_to_json(tree).unwrap()).unwrap();
    let mapped: Value =
        serde_json::from_str(&lsdoc::blocks_to_json_mapped(tree, map).unwrap()).unwrap();
    assert_mapped(&plain, &mapped, map)
}

#[test]
fn a_map_moves_every_position_and_nothing_else() {
    let mut inputs = corpus_inputs();
    inputs.extend(generated_inputs());
    let shift = |p: usize| p + 1000;
    let stretch = |p: usize| 3 * p + 7;
    let (mut spans, mut segments) = (0, 0);
    for tree in trees(&inputs) {
        let json = lsdoc::blocks_to_json(&tree).unwrap();
        spans += json.matches("\"span\":").count();
        segments += json.matches("\"span_map\":").count();
        let checked = assert_tree_mapped(&tree, &shift);
        assert_eq!(assert_tree_mapped(&tree, &stretch), checked);
        let calls = std::cell::Cell::new(0);
        let counted = |p: usize| {
            calls.set(calls.get() + 1);
            p
        };
        lsdoc::blocks_to_json_mapped(&tree, &counted).unwrap();
        assert_eq!(
            calls.get(),
            checked,
            "the map runs once per position written"
        );
    }
    assert!(
        spans > 100_000 && segments > 100,
        "{spans} spans, {segments} span maps"
    );
    // The parser makes no `Results` node; its span goes through the map all the same.
    let results = [Block::Results {
        span: Some(Span(2, 5)),
    }];
    assert_eq!(assert_tree_mapped(&results, &shift), 2);
}

/// The variant tags `serde` accepts for `T`, from its unknown-variant message.
fn variant_tags<T: serde::de::DeserializeOwned + std::fmt::Debug>(tag_key: &str) -> Vec<String> {
    let probe = format!("{{\"{tag_key}\":\"?\"}}");
    let message = serde_json::from_str::<T>(&probe).unwrap_err().to_string();
    let list = message
        .split_once("expected one of ")
        .unwrap_or_else(|| panic!("{message}"))
        .1;
    list.split('`')
        .skip(1)
        .step_by(2)
        .map(String::from)
        .collect()
}

fn collect_tags(value: &Value, tags: &mut Vec<String>) {
    let mut pending = vec![value];
    while let Some(value) = pending.pop() {
        match value {
            Value::Object(fields) => {
                for (key, field) in fields {
                    match (key.as_str(), field) {
                        ("kind" | "k", Value::String(tag)) => tags.push(format!("{key}={tag}")),
                        ("span_map", _) => tags.push("span_map".into()),
                        _ => {}
                    }
                    pending.push(field);
                }
            }
            Value::Array(items) => pending.extend(items),
            _ => {}
        }
    }
}

/// The oracle here is the parser, not a list of keys: a heading put in front of an input
/// moves every position the parser writes by the heading's length, so the mapped JSON of
/// the input must equal the plain JSON of the longer input with the heading's node dropped.
/// A position written past the map, under any key, breaks the equality. The fixture
/// reaches every node kind, so a position field added to any kind is checked.
#[test]
fn parser_positions_move_with_the_input() {
    const HEAD: &str = "# p\n";
    let mut tags = Vec::new();
    for (format, input) in FIXTURE {
        let mapped =
            lsdoc::blocks_to_json_mapped(&lsdoc::parse(input, format), &|p| p + HEAD.len())
                .unwrap();
        let mut longer = lsdoc::parse(&format!("{HEAD}{input}"), format);
        assert!(!longer.is_empty(), "{format} {input:?}");
        longer.remove(0);
        assert_eq!(
            mapped,
            lsdoc::blocks_to_json(&longer).unwrap(),
            "{format} {input:?}"
        );
        collect_tags(&serde_json::from_str(&mapped).unwrap(), &mut tags);
    }
    // The parser makes no `Results` node.
    let unreached = ["kind=block:Results"];
    let mut kinds: Vec<String> = variant_tags::<Block>("kind")
        .into_iter()
        .map(|tag| format!("kind={tag}"))
        .chain(
            variant_tags::<Inline>("k")
                .into_iter()
                .map(|tag| format!("k={tag}")),
        )
        .collect();
    assert!(kinds.len() > 40, "{kinds:?}");
    kinds.push("span_map".into());
    for kind in kinds {
        assert_eq!(
            tags.contains(&kind),
            !unreached.contains(&kind.as_str()),
            "{kind}: the fixture should reach exactly the kinds not listed as unreached"
        );
    }
}
