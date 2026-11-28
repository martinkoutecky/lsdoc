//! lsdoc's AST — the render-complete, `serde`-serializable parse tree, re-exported
//! as the public, frozen [`crate::ast`] (see that module + `AST.md` for the wire
//! contract). It is **both** the integration surface Tine renders from AND the
//! "observable projection" diffed against mldoc: its `serde` output matches
//! `harness/lib/normalize.mjs` exactly (key names + value shapes), so the Node
//! `compare.mjs` can deep-equal the two sides, gating every field to 0-diff.
//!
//! (Earlier this was framed as a lossy "comparison-only" view distinct from a
//! richer real AST. That framing is retired: render-relevant fields are carried
//! and gated; the only excluded detail is inline source spans — out of scope for a
//! read-only renderer, verified by lsdoc's own unit tests. See `DECISIONS.md`.)

use serde::{Deserialize, Serialize};

/// One input's parse result: block tree + OG-faithful ref set.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Projection {
    pub blocks: Vec<Block>,
    pub refs: Refs,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Refs {
    pub page: Vec<String>,
    pub block: Vec<String>,
}

/// Serialize a projection without following recursive block/list/inline children on
/// the native call stack. This is the JSON wire equivalent of `Serialize`, intended
/// for deep parser output and WASM/CLI boundaries.
pub fn projection_to_json(projection: &Projection) -> serde_json::Result<String> {
    let mut out = String::from("{\"blocks\":");
    write_json_tasks(&mut out, vec![JsonTask::Blocks(&projection.blocks)])?;
    out.push_str(",\"refs\":");
    out.push_str(&serde_json::to_string(&projection.refs)?);
    out.push('}');
    Ok(out)
}

/// Stack-safe JSON serialization for the render-only block API.
pub fn blocks_to_json(blocks: &[Block]) -> serde_json::Result<String> {
    let mut out = String::new();
    write_json_tasks(&mut out, vec![JsonTask::Blocks(blocks)])?;
    Ok(out)
}

enum JsonTask<'a> {
    Raw(&'static str),
    Owned(String),
    Blocks(&'a [Block]),
    Block(&'a Block),
    ListItems(&'a [ListItem]),
    ListItem(&'a ListItem),
    Inlines(&'a [Inline]),
    Inline(&'a Inline),
    Cells(&'a [Vec<Inline>]),
    Rows(&'a [Vec<Vec<Inline>>]),
}

fn json<T: Serialize + ?Sized>(value: &T) -> serde_json::Result<String> {
    serde_json::to_string(value)
}

fn push_span(out: &mut String, span: &Option<Span>) -> serde_json::Result<()> {
    if let Some(span) = span {
        out.push_str(",\"span\":");
        out.push_str(&json(span)?);
    }
    Ok(())
}

fn push_array_tasks<'a, T>(
    tasks: &mut Vec<JsonTask<'a>>,
    slice: &'a [T],
    wrap: fn(&'a T) -> JsonTask<'a>,
) {
    tasks.push(JsonTask::Raw("]"));
    for (index, item) in slice.iter().enumerate().rev() {
        tasks.push(wrap(item));
        if index != 0 {
            tasks.push(JsonTask::Raw(","));
        }
    }
    tasks.push(JsonTask::Raw("["));
}

fn write_json_tasks<'a>(out: &mut String, mut tasks: Vec<JsonTask<'a>>) -> serde_json::Result<()> {
    while let Some(task) = tasks.pop() {
        match task {
            JsonTask::Raw(raw) => out.push_str(raw),
            JsonTask::Owned(raw) => out.push_str(&raw),
            JsonTask::Blocks(blocks) => {
                push_array_tasks(&mut tasks, blocks, |block| JsonTask::Block(block));
            }
            JsonTask::ListItems(items) => {
                push_array_tasks(&mut tasks, items, |item| JsonTask::ListItem(item));
            }
            JsonTask::Inlines(inlines) => {
                push_array_tasks(&mut tasks, inlines, |inline| JsonTask::Inline(inline));
            }
            JsonTask::Cells(cells) => {
                push_array_tasks(&mut tasks, cells, |cell| JsonTask::Inlines(cell));
            }
            JsonTask::Rows(rows) => {
                push_array_tasks(&mut tasks, rows, |row| JsonTask::Cells(row));
            }
            JsonTask::Block(block) => write_block_json(out, &mut tasks, block)?,
            JsonTask::ListItem(item) => write_list_item_json(out, &mut tasks, item)?,
            JsonTask::Inline(inline) => write_inline_json(out, &mut tasks, inline)?,
        }
    }
    Ok(())
}

fn write_block_json<'a>(
    out: &mut String,
    tasks: &mut Vec<JsonTask<'a>>,
    block: &'a Block,
) -> serde_json::Result<()> {
    match block {
        Block::Paragraph { inline, span } => {
            out.push_str("{\"kind\":\"paragraph\",\"inline\":");
            let mut tail = String::new();
            push_span(&mut tail, span)?;
            tail.push('}');
            tasks.push(JsonTask::Owned(tail));
            tasks.push(JsonTask::Inlines(inline));
        }
        Block::Heading {
            level,
            size,
            inline,
            marker,
            priority,
            htags,
            span,
            ..
        }
        | Block::Bullet {
            level,
            size,
            inline,
            marker,
            priority,
            htags,
            span,
            ..
        } => {
            let kind = if matches!(block, Block::Heading { .. }) {
                "heading"
            } else {
                "bullet"
            };
            out.push_str("{\"kind\":");
            out.push_str(&json(kind)?);
            out.push_str(",\"level\":");
            out.push_str(&level.to_string());
            if kind == "heading" || size.is_some() {
                out.push_str(",\"size\":");
                out.push_str(&json(size)?);
            }
            out.push_str(",\"inline\":");
            let mut tail = String::new();
            if let Some(marker) = marker {
                tail.push_str(",\"marker\":");
                tail.push_str(&json(marker)?);
            }
            if let Some(priority) = priority {
                tail.push_str(",\"priority\":");
                tail.push_str(&json(priority)?);
            }
            if !htags.is_empty() {
                tail.push_str(",\"htags\":");
                tail.push_str(&json(htags)?);
            }
            push_span(&mut tail, span)?;
            tail.push('}');
            tasks.push(JsonTask::Owned(tail));
            tasks.push(JsonTask::Inlines(inline));
        }
        Block::List { items, span } => {
            out.push_str("{\"kind\":\"list\",\"items\":");
            let mut tail = String::new();
            push_span(&mut tail, span)?;
            tail.push('}');
            tasks.push(JsonTask::Owned(tail));
            tasks.push(JsonTask::ListItems(items));
        }
        Block::Quote { children, span, .. } => {
            out.push_str("{\"kind\":\"quote\",\"children\":");
            let mut tail = String::new();
            push_span(&mut tail, span)?;
            tail.push('}');
            tasks.push(JsonTask::Owned(tail));
            tasks.push(JsonTask::Blocks(children));
        }
        Block::Custom {
            name,
            children,
            span,
            ..
        } => {
            out.push_str("{\"kind\":\"custom\",\"name\":");
            out.push_str(&json(name)?);
            out.push_str(",\"children\":");
            let mut tail = String::new();
            push_span(&mut tail, span)?;
            tail.push('}');
            tasks.push(JsonTask::Owned(tail));
            tasks.push(JsonTask::Blocks(children));
        }
        Block::Table {
            header,
            rows,
            aligns,
            span,
        } => {
            out.push_str("{\"kind\":\"table\",\"header\":");
            let mut tail = String::from(",\"aligns\":");
            tail.push_str(&json(aligns)?);
            push_span(&mut tail, span)?;
            tail.push('}');
            tasks.push(JsonTask::Owned(tail));
            tasks.push(JsonTask::Rows(rows));
            tasks.push(JsonTask::Raw(",\"rows\":"));
            match header {
                Some(header) => tasks.push(JsonTask::Cells(header)),
                None => tasks.push(JsonTask::Raw("null")),
            }
        }
        Block::FootnoteDef { name, inline, span } => {
            out.push_str("{\"kind\":\"footnote_def\",\"name\":");
            out.push_str(&json(name)?);
            out.push_str(",\"inline\":");
            let mut tail = String::new();
            push_span(&mut tail, span)?;
            tail.push('}');
            tasks.push(JsonTask::Owned(tail));
            tasks.push(JsonTask::Inlines(inline));
        }
        other => out.push_str(&json(other)?),
    }
    Ok(())
}

fn write_list_item_json<'a>(
    out: &mut String,
    tasks: &mut Vec<JsonTask<'a>>,
    item: &'a ListItem,
) -> serde_json::Result<()> {
    out.push_str("{\"ordered\":");
    out.push_str(if item.ordered { "true" } else { "false" });
    if let Some(number) = item.number {
        out.push_str(",\"number\":");
        out.push_str(&number.to_string());
    }
    out.push_str(",\"indent\":");
    out.push_str(&item.indent.to_string());
    out.push_str(",\"content\":");
    let mut after_content = String::from(",\"items\":");
    tasks.push(JsonTask::Raw("}"));
    if let Some(checkbox) = item.checkbox {
        tasks.push(JsonTask::Owned(format!(",\"checkbox\":{checkbox}")));
    }
    if !item.name.is_empty() {
        tasks.push(JsonTask::Inlines(&item.name));
        tasks.push(JsonTask::Raw(",\"name\":"));
    }
    tasks.push(JsonTask::ListItems(&item.items));
    tasks.push(JsonTask::Owned(std::mem::take(&mut after_content)));
    tasks.push(JsonTask::Blocks(&item.content));
    Ok(())
}

fn write_inline_json<'a>(
    out: &mut String,
    tasks: &mut Vec<JsonTask<'a>>,
    inline: &'a Inline,
) -> serde_json::Result<()> {
    match inline {
        Inline::Emphasis {
            emph,
            children,
            span,
        } => {
            out.push_str("{\"k\":\"emphasis\",\"emph\":");
            out.push_str(&json(emph)?);
            out.push_str(",\"children\":");
            let mut tail = String::new();
            push_span(&mut tail, span)?;
            tail.push('}');
            tasks.push(JsonTask::Owned(tail));
            tasks.push(JsonTask::Inlines(children));
        }
        Inline::Subscript { children, span }
        | Inline::Superscript { children, span }
        | Inline::Tag { children, span } => {
            let kind = match inline {
                Inline::Subscript { .. } => "subscript",
                Inline::Superscript { .. } => "superscript",
                _ => "tag",
            };
            out.push_str("{\"k\":");
            out.push_str(&json(kind)?);
            out.push_str(",\"children\":");
            let mut tail = String::new();
            push_span(&mut tail, span)?;
            tail.push('}');
            tasks.push(JsonTask::Owned(tail));
            tasks.push(JsonTask::Inlines(children));
        }
        Inline::Link {
            url,
            label,
            full,
            image,
            metadata,
            title,
            span,
        } => {
            out.push_str("{\"k\":\"link\",\"url\":");
            out.push_str(&json(url)?);
            if !label.is_empty() {
                out.push_str(",\"label\":");
                let mut tail = String::from(",\"full\":");
                tail.push_str(&json(full)?);
                if *image {
                    tail.push_str(",\"image\":true");
                }
                if !metadata.is_empty() {
                    tail.push_str(",\"metadata\":");
                    tail.push_str(&json(metadata)?);
                }
                if let Some(title) = title {
                    tail.push_str(",\"title\":");
                    tail.push_str(&json(title)?);
                }
                push_span(&mut tail, span)?;
                tail.push('}');
                tasks.push(JsonTask::Owned(tail));
                tasks.push(JsonTask::Inlines(label));
            } else {
                out.push_str(",\"full\":");
                out.push_str(&json(full)?);
                if *image {
                    out.push_str(",\"image\":true");
                }
                if !metadata.is_empty() {
                    out.push_str(",\"metadata\":");
                    out.push_str(&json(metadata)?);
                }
                if let Some(title) = title {
                    out.push_str(",\"title\":");
                    out.push_str(&json(title)?);
                }
                push_span(out, span)?;
                out.push('}');
            }
        }
        other => out.push_str(&json(other)?),
    }
    Ok(())
}

/// Property value provenance inside mldoc's `Property_Drawer` fold.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PropertyOrigin {
    /// parse1: markdown `k:: v` / drawer `:k: v`; values are walked for refs.
    #[default]
    Parse1,
    /// parse2: org-style `#+NAME: v`; mldoc stores an empty refs list for the entry.
    Parse2,
}

/// A serialized property pair plus skipped provenance used by ref extraction.
///
/// Serde still emits the public projection as the historical two-element tuple
/// `[key, value]`; the third field is internal-only.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Property(pub String, pub String, #[serde(skip)] pub PropertyOrigin);

impl Property {
    pub(crate) fn parse1((key, value): (String, String)) -> Self {
        Self(key, value, PropertyOrigin::Parse1)
    }

    pub(crate) fn parse2((key, value): (String, String)) -> Self {
        Self(key, value, PropertyOrigin::Parse2)
    }

    pub(crate) fn value(&self) -> &str {
        &self.1
    }

    pub(crate) fn is_parse2(&self) -> bool {
        self.2 == PropertyOrigin::Parse2
    }

    #[cfg(test)]
    pub(crate) fn pair(&self) -> (String, String) {
        (self.0.clone(), self.1.clone())
    }
}

impl PartialEq<(String, String)> for Property {
    fn eq(&self, other: &(String, String)) -> bool {
        self.0 == other.0 && self.1 == other.1
    }
}

impl PartialEq<Property> for (String, String) {
    fn eq(&self, other: &Property) -> bool {
        self.0 == other.0 && self.1 == other.1
    }
}

/// Block source span `[start, end]` (byte offsets). Serializes as a 2-array to
/// match mldoc's `{start_pos,end_pos}` after normalization.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Span(pub usize, pub usize);

/// The source bytes of a planning stamp ([`Inline::Timestamp`] of kind `Scheduled`,
/// `Deadline` or `Closed`): `keyword` is the keyword with its colon (`SCHEDULED:`),
/// `timestamp` the stamp with both brackets. The bytes between them are parser spaces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanningParts {
    pub keyword: Span,
    pub timestamp: Span,
}

/// The source bytes of an accepted delimited literal: fenced code, a `#+BEGIN_X` block
/// ([`Block::Src`], [`Block::Example`], [`Block::Export`], [`Block::CommentBlock`],
/// [`Block::Custom`], the `#+BEGIN_QUOTE` form of [`Block::Quote`]) or display math.
///
/// Between the parts lie only named gaps: the opener line's indentation before `opener`,
/// the opener line's terminator between `info` and `body`, and the closer line's terminator
/// plus the blank lines the node span folds after `closer`. Display math has no `info` and
/// its parts abut: `$$`, the body, `$$`. Every emitted delimited literal is closed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiteralParts {
    /// The opener token: the three fence bytes, `#+BEGIN_NAME`, or `$$`.
    pub opener: Span,
    /// The rest of the opener line through its text end (`None` for display math).
    pub info: Option<Span>,
    /// The body: for line-delimited forms every physical line between the opener's
    /// terminator and the closer line, breaks included; for math the bytes between `$$`s.
    pub body: Span,
    /// The closer: the whole closer line through its text end (indentation and any suffix
    /// the closer accepts included), or the closing `$$`.
    pub closer: Span,
}

/// The source bytes of the parts of an accepted heading or outline head
/// ([`Block::Heading`], [`Block::Bullet`]).
///
/// `heading_prefix` is the accepted ATX `#` run (also after a Markdown `-`) or the Org
/// headline `*` run; a plain Markdown `-` has none (its outline prefix is
/// [`crate::OutlineHeader::structural_prefix`]). `marker` is the task keyword, `priority`
/// the whole `[#X]` token. `title` is the text the title's inline parse read, Org
/// trailing `:tags:` included; it is empty (at the parser's title boundary) when the
/// title is empty or the rest of the line became another node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadParts {
    pub heading_prefix: Option<Span>,
    pub marker: Option<Span>,
    pub priority: Option<Span>,
    pub title: Span,
}

/// Delimiters of one `:PROPERTIES:` drawer inside a [`Block::Properties`] node.
///
/// `open` runs from the opener's first byte (the line start, or the byte right after a
/// preceding `:END:` on the same line) through its terminator. `close` runs from the closer
/// line's first byte (leading spaces included) through the `:END:` marker, plus the line
/// terminator when that terminator lies inside the node. Bytes after the marker that the
/// parser makes a node of, or folds as a further entry, are never part of `close`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawerSpan {
    pub open: Span,
    pub close: Span,
}

/// Which syntax an entry of a [`Block::Properties`] node was written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntrySyntax {
    /// `:key: value` inside a `:PROPERTIES:` drawer.
    Drawer,
    /// Markdown `key:: value`.
    Markdown,
    /// `#+key: value`.
    Directive,
}

/// The bytes one property entry occupies.
///
/// `line` runs from the entry's first byte (mid-line when it follows `:END:` on the same
/// line) through its terminator, never into the blank lines a `#+key:` entry folds after it.
/// `key` and `value` are exactly the bytes of the parsed key and value strings; an empty
/// value is an empty span where the value would begin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EntrySpan {
    pub line: Span,
    pub key: Span,
    pub value: Span,
    pub syntax: EntrySyntax,
}

/// Exact text-to-source byte mapping for transformed `plain` nodes.
/// Serializes as `[text_off, src_off, len]`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpanMapSegment(pub usize, pub usize, pub usize);

/// `serde` `skip_serializing_if` for `bool` fields that default to `false`.
fn is_false(b: &bool) -> bool {
    !*b
}

/// Per-column table alignment, parsed from the markdown separator row
/// (`:--`/`--:`/`:-:`). An lsdoc-only render enrichment: mldoc discards table
/// alignment, and the differential gate drops it like `span`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Parse a table separator row into per-column alignment. Splits on `|` (the
/// column delimiter for both markdown and org), reading a leading/trailing `:`
/// per cell: `:--`→Left, `--:`→Right, `:-:`→Center, `---`→`None` (unaligned).
/// A cell with no `-` (`:`, `::`) is NOT an alignment → `None` (mldoc/GitHub
/// require a `-` in a separator cell — fix D). Markdown-only now: org's
/// `build_table` no longer calls this (fix C).
#[allow(dead_code)]
pub(crate) fn parse_separator_aligns(sep: &str) -> Vec<Option<Align>> {
    let t = sep.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    t.split('|')
        .map(|c| {
            let c = c.trim();
            // Fix D: a separator cell must contain at least one `-` to be an alignment
            // (mldoc/GitHub require a `-`); a colon-only cell (`:`, `::`) is NOT an
            // alignment → `None`, not Center.
            if !c.contains('-') {
                return None;
            }
            match (c.starts_with(':'), c.ends_with(':')) {
                (true, true) => Some(Align::Center),
                (false, true) => Some(Align::Right),
                (true, false) => Some(Align::Left),
                (false, false) => None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        drop_blocks_stack_safe, parse_separator_aligns, projection_to_json, Align, Block,
        Projection, Refs,
    };

    #[test]
    fn separator_aligns_require_hyphen_per_cell() {
        assert_eq!(
            parse_separator_aligns("|:---|---:|:--:|---|"),
            vec![
                Some(Align::Left),
                Some(Align::Right),
                Some(Align::Center),
                None
            ]
        );
        assert_eq!(parse_separator_aligns("|:|::|"), vec![None, None]);
    }

    #[test]
    fn stack_safe_block_disposal_is_iterative() {
        std::thread::Builder::new()
            .stack_size(1024 * 1024)
            .spawn(|| {
                let mut blocks = Vec::new();
                for _ in 0..20_000 {
                    blocks = vec![Block::Quote {
                        children: blocks,
                        span: None,
                        children_exact_origin: false,
                        literal: None,
                    }];
                }
                drop_blocks_stack_safe(blocks);
            })
            .expect("spawn small-stack disposal thread")
            .join()
            .expect("block disposal recursed");
    }

    #[test]
    fn iterative_projection_json_matches_serde_contract() {
        let projection = crate::parse_format(
            "# H **bold [[Page]]**\n- item\n  * child\n| a | b |\n|---|---|\n| x | y |",
            "md",
        );
        let expected = serde_json::to_value(&projection).unwrap();
        let actual: serde_json::Value =
            serde_json::from_str(&projection_to_json(&projection).unwrap()).unwrap();
        assert_eq!(actual, expected);
    }

    #[test]
    fn iterative_projection_json_survives_adversarial_depth() {
        std::thread::Builder::new()
            .stack_size(1024 * 1024)
            .spawn(|| {
                let mut blocks = Vec::new();
                for _ in 0..20_000 {
                    blocks = vec![Block::Quote {
                        children: blocks,
                        span: None,
                        children_exact_origin: false,
                        literal: None,
                    }];
                }
                let projection = Projection {
                    blocks,
                    refs: Refs {
                        page: Vec::new(),
                        block: Vec::new(),
                    },
                };
                let json = projection_to_json(&projection).expect("serialize deep projection");
                assert!(json.starts_with("{\"blocks\":[{\"kind\":\"quote\""));
                assert!(json.ends_with("}],\"refs\":{\"page\":[],\"block\":[]}}"));
                drop_blocks_stack_safe(projection.blocks);
            })
            .expect("spawn small-stack serializer")
            .join()
            .expect("iterative serialization overflowed");
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind")]
pub enum Block {
    #[serde(rename = "paragraph")]
    Paragraph {
        inline: Vec<Inline>,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    #[serde(rename = "heading")]
    Heading {
        level: u32,
        size: Option<u32>,
        inline: Vec<Inline>,
        /// task marker (TODO/DOING/DONE/…), org `[#A]` priority, org `:tags:`.
        #[serde(skip_serializing_if = "Option::is_none")]
        marker: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        priority: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        htags: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
        /// Where the accepted head parts are in the source; `None` where unproven.
        #[serde(skip)]
        head: Option<HeadParts>,
    },
    /// Outline bullet (md `-`) / org headline (`*`) — mldoc `Heading{unordered:true}`.
    #[serde(rename = "bullet")]
    Bullet {
        level: u32,
        /// Heading level when the bullet body is an ATX heading (`- ## Title` → 2),
        /// the `#`-count (uncapped); `None` for a non-heading bullet. Mirrors
        /// `Heading.size` so a renderer can show a block-authored heading.
        #[serde(skip_serializing_if = "Option::is_none")]
        size: Option<u32>,
        inline: Vec<Inline>,
        #[serde(skip_serializing_if = "Option::is_none")]
        marker: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        priority: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        htags: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
        /// Where the accepted head parts are in the source; `None` where unproven.
        #[serde(skip)]
        head: Option<HeadParts>,
    },
    #[serde(rename = "list")]
    List {
        items: Vec<ListItem>,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    #[serde(rename = "src")]
    Src {
        lang: String,
        code: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
        /// The delimiter and body bytes; `None` where unproven. See [`LiteralParts`].
        #[serde(skip)]
        literal: Option<LiteralParts>,
    },
    #[serde(rename = "quote")]
    Quote {
        children: Vec<Block>,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
        /// Whether every span inside `children` (node spans, parts) is a byte range of the
        /// input given to the parser. False for a `>` quote, whose body the parser reads
        /// without its `>` prefixes, for a `#+BEGIN_QUOTE` body it de-indented or whose CRLF
        /// breaks it rewrote, and for every container inside such a body.
        #[serde(skip)]
        children_exact_origin: bool,
        /// The delimiter and body bytes; `None` where unproven. See [`LiteralParts`].
        #[serde(skip)]
        literal: Option<LiteralParts>,
    },
    /// Callout block `#+BEGIN_X … #+END_X` (X != QUOTE). mldoc emits `Custom`.
    #[serde(rename = "custom")]
    Custom {
        name: String,
        children: Vec<Block>,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
        /// As [`Block::Quote`]'s `children_exact_origin`.
        #[serde(skip)]
        children_exact_origin: bool,
        /// The delimiter and body bytes; `None` where unproven. See [`LiteralParts`].
        #[serde(skip)]
        literal: Option<LiteralParts>,
    },
    /// Org-mode export block `#+BEGIN_EXPORT … #+END_EXPORT` (mldoc `Export`).
    /// Renderers decide whether a backend name is visible; lsdoc's bundled HTML
    /// renderer follows mldoc's markdown exporter and emits nothing.
    #[serde(rename = "export")]
    Export {
        name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        options: Option<Vec<String>>,
        content: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
        /// The delimiter and body bytes; `None` where unproven. See [`LiteralParts`].
        #[serde(skip)]
        literal: Option<LiteralParts>,
    },
    /// Org-mode comment block `#+BEGIN_COMMENT … #+END_COMMENT`
    /// (mldoc `CommentBlock`). The content is opaque and not rendered.
    #[serde(rename = "comment_block")]
    CommentBlock {
        content: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
        /// The delimiter and body bytes; `None` where unproven. See [`LiteralParts`].
        #[serde(skip)]
        literal: Option<LiteralParts>,
    },
    #[serde(rename = "raw_html")]
    RawHtml {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Block-level `$$ … $$` (mldoc `Displayed_Math`). Inline `$$…$$` mixed with
    /// text is a `Latex` inline instead.
    #[serde(rename = "displayed_math")]
    DisplayedMath {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
        /// The delimiter and body bytes; `None` where unproven. See [`LiteralParts`].
        #[serde(skip)]
        literal: Option<LiteralParts>,
    },
    /// Org-style drawer `:NAME: … :END:` (e.g. `:LOGBOOK:`). Content is opaque —
    /// compared on `name` only (see DECISIONS.md).
    #[serde(rename = "drawer")]
    Drawer {
        name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
        /// Opener line `:NAME:` from its first byte through its terminator.
        #[serde(skip)]
        open: Option<Span>,
        /// Closer line from its first byte through the `:END:` marker and the trailing
        /// OCaml-trim bytes the closer accepts, plus its terminator when the node ends after it.
        #[serde(skip)]
        close: Option<Span>,
    },
    /// Org keyword line `#+KEY: value` (mldoc `Directive`).
    #[serde(rename = "directive")]
    Directive {
        name: String,
        value: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
        /// The directive's own bytes through its terminator; never the blank lines the
        /// node span folds after it.
        #[serde(skip)]
        line: Option<Span>,
        /// The bytes of `name`.
        #[serde(skip)]
        key: Option<Span>,
        /// The bytes of `value`.
        #[serde(skip)]
        value_span: Option<Span>,
    },
    /// Org comment line `# text` (mldoc `Comment`). `text` is the raw content after
    /// `#` + spaces (leading stripped, trailing kept); not inline-parsed, not rendered.
    #[serde(rename = "comment")]
    Comment {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Org `#+BEGIN_EXAMPLE … #+END_EXAMPLE` literal block (mldoc `Example`).
    #[serde(rename = "example")]
    Example {
        code: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
        /// The delimiter and body bytes; `None` where unproven. See [`LiteralParts`].
        #[serde(skip)]
        literal: Option<LiteralParts>,
    },
    /// LaTeX environment block `\begin{X} … \end{X}` (mldoc `Latex_Environment`).
    /// mldoc shape: `["Latex_Environment", name, null, content]` (name lowercased).
    #[serde(rename = "latex_env")]
    LatexEnv {
        name: String,
        content: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    #[serde(rename = "properties")]
    Properties {
        props: Vec<Property>,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
        /// Delimiters of every `:PROPERTIES:` drawer folded into this node, in source order.
        #[serde(skip)]
        drawers: Vec<DrawerSpan>,
        /// One per `props` element, same order: the bytes the parser took for that entry.
        #[serde(skip)]
        entries: Vec<EntrySpan>,
    },
    #[serde(rename = "hr")]
    Hr {
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    #[serde(rename = "table")]
    Table {
        header: Option<Vec<Vec<Inline>>>,
        rows: Vec<Vec<Vec<Inline>>>,
        /// Per-column alignment wire contract. Always serialized as a JSON array:
        /// one entry per dropped markdown separator cell, with `"left"`, `"center"`,
        /// `"right"`, or `null`; `[]` means no dropped separator row (including org
        /// tables and header+separator-only markdown tables). Consumers map column
        /// `i` to `aligns[i]`; a missing index is unaligned. This is excluded from
        /// the differential gate exactly like `span`.
        #[serde(default)]
        aligns: Vec<Option<Align>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    #[serde(rename = "footnote_def")]
    FootnoteDef {
        name: String,
        inline: Vec<Inline>,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Block-level Clojure-hiccup vector `[:tag …]` occupying a whole line (mldoc
    /// `Hiccup`). `v` is the RAW bracket text verbatim (mldoc does NOT parse the
    /// children); lsdoc's bundled renderer reads the vector into allowlisted,
    /// sanitized HTML while the wire AST remains unchanged. See `AST.md`.
    #[serde(rename = "hiccup")]
    Hiccup {
        v: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    #[serde(rename = "block:Results")]
    Results {
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ListItem {
    pub ordered: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
    pub indent: u32,
    pub content: Vec<Block>,
    /// Nested child items (mldoc nests a deeper-indented item into the preceding
    /// item's `items` sub-array). Built by `nest_items` from the flat line sequence.
    pub items: Vec<ListItem>,
    /// Markdown definition-list term (`term\n: def` → item `name`). Empty for all
    /// other list items (mldoc emits `name: []`, cleaned away on both sides).
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub name: Vec<Inline>,
    /// Task checkbox state: `[ ]`→`Some(false)`, `[x]`/`[X]`→`Some(true)`, none→`None`.
    /// mldoc records it on `*`/`+`/`N.` (md) and `-`/`+`/`N.` (org) list items; md `-`
    /// bullets are `Block::Bullet`, never list items, so never carry a checkbox.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub checkbox: Option<bool>,
    /// The bytes of the accepted checkbox token (`[ ]`, `[x]`, `[X]`); `None` without a
    /// checkbox or where unproven.
    #[serde(skip)]
    pub checkbox_span: Option<Span>,
}

/// Fold a flat, in-order sequence of list items (each carrying its `indent`, `items`
/// empty) into mldoc's nested tree. Rule, verified against mldoc over 40k random
/// md+org inputs: an item's children are the maximal following run whose indent is
/// **≥ the FIRST child's indent**; a shallower item unwinds the stack fully (it may
/// rejoin an ancestor's run or become a top-level sibling). E.g. `a(0) deep(4) mid(2)`
/// → `mid` is a top-level sibling of `a` (NOT a child), because `mid`'s indent (2) is
/// below `deep`'s child-run floor (4). Iterative (explicit stack), single-pass O(n),
/// no recursion — deep nesting can't overflow the stack.
pub fn nest_items(flat: Vec<ListItem>) -> Vec<ListItem> {
    struct Frame {
        item: ListItem,
        children: Vec<ListItem>,
        child_min_indent: u32,
    }
    let n = flat.len();
    let indents: Vec<u32> = flat.iter().map(|it| it.indent).collect();
    let mut roots: Vec<ListItem> = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();

    let push_done = |item: ListItem, stack: &mut Vec<Frame>, roots: &mut Vec<ListItem>| match stack
        .last_mut()
    {
        Some(parent) => parent.children.push(item),
        None => roots.push(item),
    };

    for (i, mut cur) in flat.into_iter().enumerate() {
        // Close frames whose child-run `cur` is too shallow to join.
        while stack
            .last()
            .is_some_and(|top| cur.indent < top.child_min_indent)
        {
            let f = stack.pop().unwrap();
            let mut done = f.item;
            done.items = f.children;
            push_done(done, &mut stack, &mut roots);
        }
        cur.items = Vec::new();
        if i + 1 < n && indents[i + 1] > cur.indent {
            // `cur` opens a child run floored at the next item's indent.
            stack.push(Frame {
                item: cur,
                children: Vec::new(),
                child_min_indent: indents[i + 1],
            });
        } else {
            push_done(cur, &mut stack, &mut roots);
        }
    }
    while let Some(f) = stack.pop() {
        let mut done = f.item;
        done.items = f.children;
        push_done(done, &mut stack, &mut roots);
    }
    roots
}

/// Fold list items like [`nest_items`], but do not let an item open a child run
/// across a consumed `two_eols` item boundary. The item after such a boundary still
/// flows through the existing ancestor child-run floors; only the immediately
/// preceding item is barred from becoming its parent.
pub(crate) fn nest_items_with_boundaries(
    flat: Vec<ListItem>,
    boundary_before: Vec<bool>,
) -> Vec<ListItem> {
    if !boundary_before.iter().any(|&b| b) {
        return nest_items(flat);
    }

    struct Frame {
        item: ListItem,
        children: Vec<ListItem>,
        child_min_indent: u32,
    }
    let n = flat.len();
    let indents: Vec<u32> = flat.iter().map(|it| it.indent).collect();
    let mut roots: Vec<ListItem> = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();

    let push_done = |item: ListItem, stack: &mut Vec<Frame>, roots: &mut Vec<ListItem>| match stack
        .last_mut()
    {
        Some(parent) => parent.children.push(item),
        None => roots.push(item),
    };

    for (i, mut cur) in flat.into_iter().enumerate() {
        while stack
            .last()
            .is_some_and(|top| cur.indent < top.child_min_indent)
        {
            let f = stack.pop().unwrap();
            let mut done = f.item;
            done.items = f.children;
            push_done(done, &mut stack, &mut roots);
        }
        cur.items = Vec::new();
        let blocked_by_blank = boundary_before.get(i + 1).copied().unwrap_or(false);
        if i + 1 < n && !blocked_by_blank && indents[i + 1] > cur.indent {
            stack.push(Frame {
                item: cur,
                children: Vec::new(),
                child_min_indent: indents[i + 1],
            });
        } else {
            push_done(cur, &mut stack, &mut roots);
        }
    }
    while let Some(f) = stack.pop() {
        let mut done = f.item;
        done.items = f.children;
        push_done(done, &mut stack, &mut roots);
    }
    roots
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "k")]
pub enum Inline {
    #[serde(rename = "plain")]
    Plain {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span_map: Option<Vec<SpanMapSegment>>,
    },
    #[serde(rename = "code")]
    Code {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    #[serde(rename = "verbatim")]
    Verbatim {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    #[serde(rename = "break")]
    Break {
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    #[serde(rename = "hardbreak")]
    HardBreak {
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    #[serde(rename = "emphasis")]
    Emphasis {
        emph: String,
        children: Vec<Inline>,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Org `_x_`/`_{x}` subscript and `^x`/`^{x}` superscript (mldoc Subscript/
    /// Superscript). Inline content, re-parsed for nested emphasis/links.
    #[serde(rename = "subscript")]
    Subscript {
        children: Vec<Inline>,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    #[serde(rename = "superscript")]
    Superscript {
        children: Vec<Inline>,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    #[serde(rename = "link")]
    Link {
        url: Url,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        label: Vec<Inline>,
        full: String,
        /// `![…](…)` markdown image. mldoc carries **no** native image flag; both
        /// sides derive it from the leading `!` of `full`. Omitted when false.
        #[serde(default, skip_serializing_if = "is_false")]
        image: bool,
        /// Logseq media metadata, the raw `{:width … :height …}` text (mldoc's
        /// `metadata`, braces included). Omitted when empty (the common case).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        metadata: String,
        /// CommonMark link title `[l](url "title")` — the raw inner text (no quotes,
        /// not unescaped, matching mldoc). Omitted when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    #[serde(rename = "nested_link")]
    NestedLink {
        content: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Org dedicated/radio target `<<name>>` (mldoc `Target`). The destination
    /// anchor for an internal org link; renders as its text.
    #[serde(rename = "target")]
    Target {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    #[serde(rename = "tag")]
    Tag {
        children: Vec<Inline>,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    #[serde(rename = "macro")]
    Macro {
        name: String,
        args: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Org/Markdown export snippet `@@name: content@@` (mldoc
    /// `Export_Snippet`). The parser keeps both fields; rendering decides whether
    /// the named backend is visible.
    #[serde(rename = "export_snippet")]
    ExportSnippet {
        name: String,
        content: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    #[serde(rename = "latex")]
    Latex {
        mode: String,
        body: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// `ts` ∈ {`Date`,`Range`,`Scheduled`,`Deadline`,`Closed`,`Clock`}; `date` is mldoc's
    /// raw date/range record, **declared opaque** for rendering (shape in `AST.md`).
    #[serde(rename = "timestamp")]
    Timestamp {
        ts: String,
        date: serde_json::Value,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
        /// For `Scheduled`, `Deadline` and `Closed`: where the keyword and the stamp are in
        /// the source; `None` for other kinds and where unproven.
        #[serde(skip)]
        planning: Option<PlanningParts>,
    },
    /// Org-mode statistics cookie, parsed from `[n/m]` or `[n%]` with mldoc's
    /// non-anchored Scanf semantics (`[1/2%]` still becomes `Absolute(1,2)`).
    #[serde(rename = "cookie")]
    Cookie {
        kind: String,
        value: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        total: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    #[serde(rename = "fnref")]
    Fnref {
        name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
        // Org inline-footnote definition (`[fn::…]` / `[fn:name:…]`) parsed inlines.
        // NOT serialized — mldoc projects Footnote_Reference down to its name, so this
        // must not affect block parity — but the definition subtree carries refs
        // (e.g. `[fn::id://uuid]`) that the ref walker must still see (audit4 F5).
        #[serde(skip)]
        definition: Vec<Inline>,
    },
    /// Inline raw HTML, e.g. `<span class="x">…</span>` (mldoc `Inline_Html`).
    #[serde(rename = "inline_html")]
    InlineHtml {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Email autolink `<a@b.com>` (mldoc `Email`); `text` is mldoc's raw address
    /// record, **declared opaque** for rendering (shape in `AST.md`).
    #[serde(rename = "email")]
    Email {
        text: serde_json::Value,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// LaTeX named entity `\Delta` / `\Delta{}` (mldoc `Entity`), resolved from the
    /// 339-entry table in `entities.rs`. Carries mldoc's full entity record.
    #[serde(rename = "entity")]
    Entity {
        name: String,
        latex: String,
        latex_mathp: bool,
        html: String,
        ascii: String,
        unicode: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Inline Clojure-hiccup vector `[:tag …]` mixed with text (mldoc `Inline_Hiccup`).
    /// `v` is the RAW bracket text verbatim (children unparsed in the wire AST);
    /// the bundled renderer interprets it through the same safe hiccup subset as
    /// block hiccup. See `AST.md`.
    #[serde(rename = "hiccup")]
    Hiccup {
        v: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
}

/// Set the span field on any `Inline` node. Used by resolvers after creation.
pub(crate) fn set_inline_span(n: &mut Inline, span: Option<Span>) {
    match n {
        Inline::Plain { span: s, .. }
        | Inline::Code { span: s, .. }
        | Inline::Verbatim { span: s, .. }
        | Inline::Break { span: s }
        | Inline::HardBreak { span: s }
        | Inline::Emphasis { span: s, .. }
        | Inline::Subscript { span: s, .. }
        | Inline::Superscript { span: s, .. }
        | Inline::Link { span: s, .. }
        | Inline::NestedLink { span: s, .. }
        | Inline::Target { span: s, .. }
        | Inline::Tag { span: s, .. }
        | Inline::Macro { span: s, .. }
        | Inline::ExportSnippet { span: s, .. }
        | Inline::Latex { span: s, .. }
        | Inline::Timestamp { span: s, .. }
        | Inline::Cookie { span: s, .. }
        | Inline::Fnref { span: s, .. }
        | Inline::InlineHtml { span: s, .. }
        | Inline::Email { span: s, .. }
        | Inline::Entity { span: s, .. }
        | Inline::Hiccup { span: s, .. } => {
            *s = span;
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type")]
pub enum Url {
    #[serde(rename = "page_ref")]
    PageRef { v: String },
    #[serde(rename = "block_ref")]
    BlockRef { v: String },
    #[serde(rename = "search")]
    Search { v: String },
    #[serde(rename = "file")]
    File { v: String },
    #[serde(rename = "embed_data")]
    EmbedData { v: String },
    #[serde(rename = "complex")]
    Complex {
        protocol: Option<String>,
        link: Option<String>,
    },
}

/// Dispose of an internal block tree without recursing through its owned
/// children. This is used when a parser sidecar needs the construction
/// decisions but not the render AST itself.
pub(crate) fn drop_blocks_stack_safe(blocks: Vec<Block>) {
    enum Pending {
        Block(Block),
        ListItem(ListItem),
        Inline(Inline),
    }

    let mut pending = blocks.into_iter().map(Pending::Block).collect::<Vec<_>>();
    while let Some(mut node) = pending.pop() {
        match &mut node {
            Pending::Block(
                Block::Paragraph { inline, .. }
                | Block::Heading { inline, .. }
                | Block::Bullet { inline, .. }
                | Block::FootnoteDef { inline, .. },
            ) => {
                pending.extend(std::mem::take(inline).into_iter().map(Pending::Inline));
            }
            Pending::Block(Block::List { items, .. }) => {
                pending.extend(std::mem::take(items).into_iter().map(Pending::ListItem));
            }
            Pending::Block(Block::Quote { children, .. } | Block::Custom { children, .. }) => {
                pending.extend(std::mem::take(children).into_iter().map(Pending::Block));
            }
            Pending::Block(Block::Table { header, rows, .. }) => {
                if let Some(header) = header.take() {
                    for cell in header {
                        pending.extend(cell.into_iter().map(Pending::Inline));
                    }
                }
                for row in std::mem::take(rows) {
                    for cell in row {
                        pending.extend(cell.into_iter().map(Pending::Inline));
                    }
                }
            }
            Pending::Block(_) => {}
            Pending::ListItem(item) => {
                pending.extend(
                    std::mem::take(&mut item.content)
                        .into_iter()
                        .map(Pending::Block),
                );
                pending.extend(
                    std::mem::take(&mut item.items)
                        .into_iter()
                        .map(Pending::ListItem),
                );
                pending.extend(
                    std::mem::take(&mut item.name)
                        .into_iter()
                        .map(Pending::Inline),
                );
            }
            Pending::Inline(
                Inline::Emphasis { children, .. }
                | Inline::Subscript { children, .. }
                | Inline::Superscript { children, .. }
                | Inline::Tag { children, .. },
            ) => {
                pending.extend(std::mem::take(children).into_iter().map(Pending::Inline));
            }
            Pending::Inline(Inline::Link { label, .. }) => {
                pending.extend(std::mem::take(label).into_iter().map(Pending::Inline));
            }
            Pending::Inline(Inline::Fnref { definition, .. }) => {
                pending.extend(std::mem::take(definition).into_iter().map(Pending::Inline));
            }
            Pending::Inline(_) => {}
        }
    }
}
