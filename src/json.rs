//! The JSON wire form of the AST, written without following recursive block, list or
//! inline children on the native call stack. The bytes are the ones `serde` writes for
//! the same value (`tests/mapped_json.rs` holds them equal); every position goes through
//! a caller's map.

use crate::projection::{Block, Inline, ListItem, Projection, Span, SpanMapSegment};
use serde::Serialize;

/// Serialize a projection without following recursive block/list/inline children on
/// the native call stack. This is the JSON wire equivalent of `Serialize`, intended
/// for deep parser output and WASM/CLI boundaries.
pub fn projection_to_json(projection: &Projection) -> serde_json::Result<String> {
    let mut out = String::from("{\"blocks\":");
    write_json_tasks(
        &mut out,
        vec![JsonTask::Blocks(&projection.blocks)],
        &identity,
    )?;
    out.push_str(",\"refs\":");
    out.push_str(&serde_json::to_string(&projection.refs)?);
    out.push('}');
    Ok(out)
}

/// Stack-safe JSON serialization for the render-only block API: [`blocks_to_json_mapped`]
/// with every position written as parsed.
pub fn blocks_to_json(blocks: &[Block]) -> serde_json::Result<String> {
    blocks_to_json_mapped(blocks, &identity)
}

/// [`blocks_to_json`] with every position the JSON carries written as `map(position)`:
/// both ends of each `span`, and the source offset (the middle number) of each `span_map`
/// segment; a segment's text offset and length are lengths, not positions, and are
/// written as parsed. Nothing else changes: the JSON has the same shape and key order.
/// `map` is called once per position written.
pub fn blocks_to_json_mapped(
    blocks: &[Block],
    map: &dyn Fn(usize) -> usize,
) -> serde_json::Result<String> {
    let mut out = String::new();
    write_json_tasks(&mut out, vec![JsonTask::Blocks(blocks)], map)?;
    Ok(out)
}

fn identity(position: usize) -> usize {
    position
}

type PositionMap<'m> = &'m dyn Fn(usize) -> usize;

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

/// `,"key":value`, the value as `serde` writes it.
fn push_field<T: Serialize + ?Sized>(
    out: &mut String,
    key: &str,
    value: &T,
) -> serde_json::Result<()> {
    out.push_str(",\"");
    out.push_str(key);
    out.push_str("\":");
    out.push_str(&json(value)?);
    Ok(())
}

fn push_usize(out: &mut String, n: usize) {
    use std::fmt::Write;
    let _ = write!(out, "{n}");
}

/// A node's `span`, both ends through the map.
fn push_span(out: &mut String, span: &Option<Span>, map: PositionMap) {
    if let Some(Span(start, end)) = span {
        out.push_str(",\"span\":[");
        push_usize(out, map(*start));
        out.push(',');
        push_usize(out, map(*end));
        out.push(']');
    }
}

/// A plain node's `span_map`, each segment's source offset through the map.
fn push_span_map(out: &mut String, span_map: &Option<Vec<SpanMapSegment>>, map: PositionMap) {
    if let Some(segments) = span_map {
        out.push_str(",\"span_map\":[");
        for (index, SpanMapSegment(text_offset, source_offset, len)) in segments.iter().enumerate()
        {
            if index != 0 {
                out.push(',');
            }
            out.push('[');
            push_usize(out, *text_offset);
            out.push(',');
            push_usize(out, map(*source_offset));
            out.push(',');
            push_usize(out, *len);
            out.push(']');
        }
        out.push(']');
    }
}

/// The span and the closing brace of a node with no children.
fn close_leaf(out: &mut String, span: &Option<Span>, map: PositionMap) {
    push_span(out, span, map);
    out.push('}');
}

/// The span and the closing brace of a node, written after its children.
fn push_tail<'a>(
    tasks: &mut Vec<JsonTask<'a>>,
    mut tail: String,
    span: &Option<Span>,
    map: PositionMap,
) {
    push_span(&mut tail, span, map);
    tail.push('}');
    tasks.push(JsonTask::Owned(tail));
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

fn write_json_tasks<'a>(
    out: &mut String,
    mut tasks: Vec<JsonTask<'a>>,
    map: PositionMap,
) -> serde_json::Result<()> {
    while let Some(task) = tasks.pop() {
        match task {
            JsonTask::Raw(raw) => out.push_str(raw),
            JsonTask::Owned(raw) => out.push_str(&raw),
            JsonTask::Blocks(blocks) => {
                push_array_tasks(&mut tasks, blocks, JsonTask::Block);
            }
            JsonTask::ListItems(items) => {
                push_array_tasks(&mut tasks, items, JsonTask::ListItem);
            }
            JsonTask::Inlines(inlines) => {
                push_array_tasks(&mut tasks, inlines, JsonTask::Inline);
            }
            JsonTask::Cells(cells) => {
                push_array_tasks(&mut tasks, cells, |cell| JsonTask::Inlines(cell));
            }
            JsonTask::Rows(rows) => {
                push_array_tasks(&mut tasks, rows, |row| JsonTask::Cells(row));
            }
            JsonTask::Block(block) => write_block_json(out, &mut tasks, block, map)?,
            JsonTask::ListItem(item) => write_list_item_json(out, &mut tasks, item),
            JsonTask::Inline(inline) => write_inline_json(out, &mut tasks, inline, map)?,
        }
    }
    Ok(())
}

// Every variant and every field is named (no `..`, no catch-all arm), so a field or
// variant added later does not compile until it is written here, its positions through
// `push_span` / `push_span_map`. Fields `serde` skips are bound to `_`.
fn write_block_json<'a>(
    out: &mut String,
    tasks: &mut Vec<JsonTask<'a>>,
    block: &'a Block,
    map: PositionMap,
) -> serde_json::Result<()> {
    match block {
        Block::Paragraph { inline, span } => {
            out.push_str("{\"kind\":\"paragraph\",\"inline\":");
            push_tail(tasks, String::new(), span, map);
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
            head: _,
        }
        | Block::Bullet {
            level,
            size,
            inline,
            marker,
            priority,
            htags,
            span,
            head: _,
        } => {
            let heading = matches!(block, Block::Heading { .. });
            out.push_str(if heading {
                "{\"kind\":\"heading\",\"level\":"
            } else {
                "{\"kind\":\"bullet\",\"level\":"
            });
            out.push_str(&level.to_string());
            if heading || size.is_some() {
                out.push_str(",\"size\":");
                out.push_str(&json(size)?);
            }
            out.push_str(",\"inline\":");
            let mut tail = String::new();
            if let Some(marker) = marker {
                push_field(&mut tail, "marker", marker)?;
            }
            if let Some(priority) = priority {
                push_field(&mut tail, "priority", priority)?;
            }
            if !htags.is_empty() {
                push_field(&mut tail, "htags", htags)?;
            }
            push_tail(tasks, tail, span, map);
            tasks.push(JsonTask::Inlines(inline));
        }
        Block::List { items, span } => {
            out.push_str("{\"kind\":\"list\",\"items\":");
            push_tail(tasks, String::new(), span, map);
            tasks.push(JsonTask::ListItems(items));
        }
        Block::Quote {
            children,
            span,
            literal: _,
        } => {
            out.push_str("{\"kind\":\"quote\",\"children\":");
            push_tail(tasks, String::new(), span, map);
            tasks.push(JsonTask::Blocks(children));
        }
        Block::Custom {
            name,
            children,
            span,
            literal: _,
        } => {
            out.push_str("{\"kind\":\"custom\"");
            push_field(out, "name", name)?;
            out.push_str(",\"children\":");
            push_tail(tasks, String::new(), span, map);
            tasks.push(JsonTask::Blocks(children));
        }
        Block::Table {
            header,
            rows,
            aligns,
            span,
        } => {
            out.push_str("{\"kind\":\"table\",\"header\":");
            let mut tail = String::new();
            push_field(&mut tail, "aligns", aligns)?;
            push_tail(tasks, tail, span, map);
            tasks.push(JsonTask::Rows(rows));
            tasks.push(JsonTask::Raw(",\"rows\":"));
            match header {
                Some(header) => tasks.push(JsonTask::Cells(header)),
                None => tasks.push(JsonTask::Raw("null")),
            }
        }
        Block::FootnoteDef { name, inline, span } => {
            out.push_str("{\"kind\":\"footnote_def\"");
            push_field(out, "name", name)?;
            out.push_str(",\"inline\":");
            push_tail(tasks, String::new(), span, map);
            tasks.push(JsonTask::Inlines(inline));
        }
        Block::Src {
            lang,
            code,
            span,
            literal: _,
        } => {
            out.push_str("{\"kind\":\"src\"");
            push_field(out, "lang", lang)?;
            push_field(out, "code", code)?;
            close_leaf(out, span, map);
        }
        Block::Export {
            name,
            options,
            content,
            span,
            literal: _,
        } => {
            out.push_str("{\"kind\":\"export\"");
            push_field(out, "name", name)?;
            if let Some(options) = options {
                push_field(out, "options", options)?;
            }
            push_field(out, "content", content)?;
            close_leaf(out, span, map);
        }
        Block::CommentBlock {
            content,
            span,
            literal: _,
        } => {
            out.push_str("{\"kind\":\"comment_block\"");
            push_field(out, "content", content)?;
            close_leaf(out, span, map);
        }
        Block::RawHtml { text, span } => {
            out.push_str("{\"kind\":\"raw_html\"");
            push_field(out, "text", text)?;
            close_leaf(out, span, map);
        }
        Block::DisplayedMath {
            text,
            span,
            literal: _,
        } => {
            out.push_str("{\"kind\":\"displayed_math\"");
            push_field(out, "text", text)?;
            close_leaf(out, span, map);
        }
        Block::Drawer {
            name,
            span,
            open: _,
            close: _,
        } => {
            out.push_str("{\"kind\":\"drawer\"");
            push_field(out, "name", name)?;
            close_leaf(out, span, map);
        }
        Block::Directive {
            name,
            value,
            span,
            line: _,
            key: _,
            value_span: _,
        } => {
            out.push_str("{\"kind\":\"directive\"");
            push_field(out, "name", name)?;
            push_field(out, "value", value)?;
            close_leaf(out, span, map);
        }
        Block::Comment { text, span } => {
            out.push_str("{\"kind\":\"comment\"");
            push_field(out, "text", text)?;
            close_leaf(out, span, map);
        }
        Block::Example {
            code,
            span,
            literal: _,
        } => {
            out.push_str("{\"kind\":\"example\"");
            push_field(out, "code", code)?;
            close_leaf(out, span, map);
        }
        Block::LatexEnv {
            name,
            content,
            span,
        } => {
            out.push_str("{\"kind\":\"latex_env\"");
            push_field(out, "name", name)?;
            push_field(out, "content", content)?;
            close_leaf(out, span, map);
        }
        Block::Properties {
            props,
            span,
            drawers: _,
            entries: _,
        } => {
            out.push_str("{\"kind\":\"properties\"");
            push_field(out, "props", props)?;
            close_leaf(out, span, map);
        }
        Block::Hr { span } => {
            out.push_str("{\"kind\":\"hr\"");
            close_leaf(out, span, map);
        }
        Block::Hiccup { v, span } => {
            out.push_str("{\"kind\":\"hiccup\"");
            push_field(out, "v", v)?;
            close_leaf(out, span, map);
        }
        Block::Results { span } => {
            out.push_str("{\"kind\":\"block:Results\"");
            close_leaf(out, span, map);
        }
    }
    Ok(())
}

fn write_list_item_json<'a>(out: &mut String, tasks: &mut Vec<JsonTask<'a>>, item: &'a ListItem) {
    let ListItem {
        ordered,
        number,
        indent,
        content,
        items,
        name,
        checkbox,
        checkbox_span: _,
    } = item;
    out.push_str("{\"ordered\":");
    out.push_str(if *ordered { "true" } else { "false" });
    if let Some(number) = number {
        out.push_str(",\"number\":");
        out.push_str(&number.to_string());
    }
    out.push_str(",\"indent\":");
    out.push_str(&indent.to_string());
    out.push_str(",\"content\":");
    tasks.push(JsonTask::Raw("}"));
    if let Some(checkbox) = checkbox {
        tasks.push(JsonTask::Raw(if *checkbox {
            ",\"checkbox\":true"
        } else {
            ",\"checkbox\":false"
        }));
    }
    if !name.is_empty() {
        tasks.push(JsonTask::Inlines(name));
        tasks.push(JsonTask::Raw(",\"name\":"));
    }
    tasks.push(JsonTask::ListItems(items));
    tasks.push(JsonTask::Raw(",\"items\":"));
    tasks.push(JsonTask::Blocks(content));
}

fn write_inline_json<'a>(
    out: &mut String,
    tasks: &mut Vec<JsonTask<'a>>,
    inline: &'a Inline,
    map: PositionMap,
) -> serde_json::Result<()> {
    match inline {
        Inline::Emphasis {
            emph,
            children,
            span,
        } => {
            out.push_str("{\"k\":\"emphasis\"");
            push_field(out, "emph", emph)?;
            out.push_str(",\"children\":");
            push_tail(tasks, String::new(), span, map);
            tasks.push(JsonTask::Inlines(children));
        }
        Inline::Subscript { children, span }
        | Inline::Superscript { children, span }
        | Inline::Tag { children, span } => {
            out.push_str(match inline {
                Inline::Subscript { .. } => "{\"k\":\"subscript\",\"children\":",
                Inline::Superscript { .. } => "{\"k\":\"superscript\",\"children\":",
                _ => "{\"k\":\"tag\",\"children\":",
            });
            push_tail(tasks, String::new(), span, map);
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
            out.push_str("{\"k\":\"link\"");
            push_field(out, "url", url)?;
            let mut tail = String::new();
            push_field(&mut tail, "full", full)?;
            if *image {
                tail.push_str(",\"image\":true");
            }
            if !metadata.is_empty() {
                push_field(&mut tail, "metadata", metadata)?;
            }
            if let Some(title) = title {
                push_field(&mut tail, "title", title)?;
            }
            if label.is_empty() {
                out.push_str(&tail);
                close_leaf(out, span, map);
            } else {
                out.push_str(",\"label\":");
                push_tail(tasks, tail, span, map);
                tasks.push(JsonTask::Inlines(label));
            }
        }
        Inline::Plain {
            text,
            span,
            span_map,
        } => {
            out.push_str("{\"k\":\"plain\"");
            push_field(out, "text", text)?;
            push_span(out, span, map);
            push_span_map(out, span_map, map);
            out.push('}');
        }
        Inline::Code { text, span } => {
            out.push_str("{\"k\":\"code\"");
            push_field(out, "text", text)?;
            close_leaf(out, span, map);
        }
        Inline::Verbatim { text, span } => {
            out.push_str("{\"k\":\"verbatim\"");
            push_field(out, "text", text)?;
            close_leaf(out, span, map);
        }
        Inline::Break { span } => {
            out.push_str("{\"k\":\"break\"");
            close_leaf(out, span, map);
        }
        Inline::HardBreak { span } => {
            out.push_str("{\"k\":\"hardbreak\"");
            close_leaf(out, span, map);
        }
        Inline::NestedLink { content, span } => {
            out.push_str("{\"k\":\"nested_link\"");
            push_field(out, "content", content)?;
            close_leaf(out, span, map);
        }
        Inline::Target { text, span } => {
            out.push_str("{\"k\":\"target\"");
            push_field(out, "text", text)?;
            close_leaf(out, span, map);
        }
        Inline::Macro { name, args, span } => {
            out.push_str("{\"k\":\"macro\"");
            push_field(out, "name", name)?;
            push_field(out, "args", args)?;
            close_leaf(out, span, map);
        }
        Inline::ExportSnippet {
            name,
            content,
            span,
        } => {
            out.push_str("{\"k\":\"export_snippet\"");
            push_field(out, "name", name)?;
            push_field(out, "content", content)?;
            close_leaf(out, span, map);
        }
        Inline::Latex { mode, body, span } => {
            out.push_str("{\"k\":\"latex\"");
            push_field(out, "mode", mode)?;
            push_field(out, "body", body)?;
            close_leaf(out, span, map);
        }
        Inline::Timestamp {
            ts,
            date,
            span,
            planning: _,
        } => {
            out.push_str("{\"k\":\"timestamp\"");
            push_field(out, "ts", ts)?;
            push_field(out, "date", date)?;
            close_leaf(out, span, map);
        }
        Inline::Cookie {
            kind,
            value,
            total,
            span,
        } => {
            out.push_str("{\"k\":\"cookie\"");
            push_field(out, "kind", kind)?;
            push_field(out, "value", value)?;
            if let Some(total) = total {
                push_field(out, "total", total)?;
            }
            close_leaf(out, span, map);
        }
        Inline::Fnref {
            name,
            span,
            definition: _,
        } => {
            out.push_str("{\"k\":\"fnref\"");
            push_field(out, "name", name)?;
            close_leaf(out, span, map);
        }
        Inline::InlineHtml { text, span } => {
            out.push_str("{\"k\":\"inline_html\"");
            push_field(out, "text", text)?;
            close_leaf(out, span, map);
        }
        Inline::Email { text, span } => {
            out.push_str("{\"k\":\"email\"");
            push_field(out, "text", text)?;
            close_leaf(out, span, map);
        }
        Inline::Entity {
            name,
            latex,
            latex_mathp,
            html,
            ascii,
            unicode,
            span,
        } => {
            out.push_str("{\"k\":\"entity\"");
            push_field(out, "name", name)?;
            push_field(out, "latex", latex)?;
            push_field(out, "latex_mathp", latex_mathp)?;
            push_field(out, "html", html)?;
            push_field(out, "ascii", ascii)?;
            push_field(out, "unicode", unicode)?;
            close_leaf(out, span, map);
        }
        Inline::Hiccup { v, span } => {
            out.push_str("{\"k\":\"hiccup\"");
            push_field(out, "v", v)?;
            close_leaf(out, span, map);
        }
    }
    Ok(())
}
