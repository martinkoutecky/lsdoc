//! Where the parts the parser recognised are in the source: one side table beside the tree.
//!
//! [`crate::parse_with_source_parts`] returns the blocks and a [`SourceParts`]. Every entry
//! is keyed by the span of exactly one node of the returned tree and holds byte ranges of
//! the **input given to the parser**. The parser publishes an entry only while the text it
//! is reading is a verbatim slice of that input ([`Origin`]); wherever it builds new text to
//! parse (a `>` peel, list-content re-bulleting, a CRLF rewrite, a de-indent, a reparse of a
//! body chunk) nothing inside is published. No entry is ever moved or withdrawn afterwards.

use crate::projection::Span;
use std::cell::RefCell;

/// The source bytes of a planning stamp (an `Inline::Timestamp` of kind `Scheduled`,
/// `Deadline` or `Closed`): `keyword` is the keyword with its colon (`SCHEDULED:`),
/// `timestamp` the stamp with both brackets. The bytes between them are parser spaces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanningParts {
    pub keyword: Span,
    pub timestamp: Span,
}

/// The source bytes of an accepted delimited literal: fenced code, a `#+BEGIN_X` block
/// (`Src`, `Example`, `Export`, `CommentBlock`, `Custom`, the `#+BEGIN_QUOTE` form of
/// `Quote`) or display math.
///
/// Between the parts lie only named gaps: the opener line's indentation before `opener`,
/// the opener line's terminator between `info` and `body`, and the closer line's terminator
/// plus the blank lines the node span folds after `closer`. Display math has no `info` and
/// its parts abut: `$$`, the body, `$$`. Every published delimited literal is closed.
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

/// The source bytes of the parts of an accepted heading or outline head (`Heading`,
/// `Bullet`).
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

/// One list item's checkbox token (`[ ]`, `[x]`, `[X]`). A list item has no span of its
/// own, so the key is its `List` block's span and the item's index in a pre-order walk of
/// that list's `items` (nested `items` included, item content excluded).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckboxPart {
    pub list: Span,
    pub item: usize,
    pub checkbox: Span,
}

/// The parts of one parse, each table in document order (sorted by key).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SourceParts {
    heads: Vec<(Span, HeadParts)>,
    checkboxes: Vec<CheckboxPart>,
    planning: Vec<(Span, PlanningParts)>,
    literals: Vec<(Span, LiteralParts)>,
    exact_containers: Vec<Span>,
}

fn key(span: Span) -> (usize, usize) {
    (span.0, span.1)
}

fn find<T>(table: &[(Span, T)], span: Span) -> Option<&T> {
    table
        .binary_search_by_key(&key(span), |(k, _)| key(*k))
        .ok()
        .map(|i| &table[i].1)
}

impl SourceParts {
    /// The head parts of the `Heading` or `Bullet` whose span is `span`.
    pub fn head(&self, span: Span) -> Option<&HeadParts> {
        find(&self.heads, span)
    }

    /// The checkbox of item `item` (pre-order index) of the `List` whose span is `list`.
    pub fn checkbox(&self, list: Span, item: usize) -> Option<Span> {
        self.checkboxes
            .binary_search_by_key(&(key(list), item), |c| (key(c.list), c.item))
            .ok()
            .map(|i| self.checkboxes[i].checkbox)
    }

    /// The planning parts of the `Timestamp` inline whose span is `span`.
    pub fn planning(&self, span: Span) -> Option<&PlanningParts> {
        find(&self.planning, span)
    }

    /// The literal parts of the delimited block whose span is `span`.
    pub fn literal(&self, span: Span) -> Option<&LiteralParts> {
        find(&self.literals, span)
    }

    /// Whether the parser read the body of the `Quote` or `Custom` whose span is `span` byte
    /// for byte: its children's spans are byte ranges of the input, and so is every entry
    /// keyed inside. Text the body parse rebuilds (list-item content, a `>` quote, a
    /// de-indented container) has no entries, and node spans inside it are not promised.
    pub fn children_exact(&self, span: Span) -> bool {
        self.exact_containers
            .binary_search_by_key(&key(span), |k| key(*k))
            .is_ok()
    }

    pub fn heads(&self) -> &[(Span, HeadParts)] {
        &self.heads
    }

    pub fn checkboxes(&self) -> &[CheckboxPart] {
        &self.checkboxes
    }

    pub fn plannings(&self) -> &[(Span, PlanningParts)] {
        &self.planning
    }

    pub fn literals(&self) -> &[(Span, LiteralParts)] {
        &self.literals
    }

    pub fn exact_containers(&self) -> &[Span] {
        &self.exact_containers
    }
}

/// The parse's table while it is filled. Speculative recognisers bracket their attempt in a
/// [`PartsTx`], so the table only ever holds entries of accepted nodes.
#[derive(Default)]
pub(crate) struct PartsSink {
    parts: RefCell<SourceParts>,
}

#[derive(Clone, Copy)]
pub(crate) struct Checkpoint([usize; 5]);

impl PartsSink {
    fn checkpoint(&self) -> Checkpoint {
        let p = self.parts.borrow();
        Checkpoint([
            p.heads.len(),
            p.checkboxes.len(),
            p.planning.len(),
            p.literals.len(),
            p.exact_containers.len(),
        ])
    }

    fn rollback(&self, cp: Checkpoint) {
        let mut p = self.parts.borrow_mut();
        let [h, c, pl, l, e] = cp.0;
        p.heads.truncate(h);
        p.checkboxes.truncate(c);
        p.planning.truncate(pl);
        p.literals.truncate(l);
        p.exact_containers.truncate(e);
    }

    pub(crate) fn finish(self) -> SourceParts {
        let parts = self.parts.into_inner();
        debug_assert!(parts.heads.is_sorted_by_key(|e| key(e.0)));
        debug_assert!(parts.checkboxes.is_sorted_by_key(|c| (key(c.list), c.item)));
        debug_assert!(parts.planning.is_sorted_by_key(|e| key(e.0)));
        debug_assert!(parts.literals.is_sorted_by_key(|e| key(e.0)));
        debug_assert!(parts.exact_containers.is_sorted_by_key(|k| key(*k)));
        parts
    }
}

fn shift(s: Span, d: usize) -> Span {
    Span(s.0 + d, s.1 + d)
}

/// The answer to "are the positions of the text being read input bytes": present exactly
/// when that text is a verbatim slice of the parser's input, with the input offset of the
/// text's position 0. `root` marks the document's own text, the only place a heading is
/// kept (a body parse turns its headings into paragraphs).
#[derive(Clone, Copy)]
pub(crate) struct Origin<'p> {
    sink: &'p PartsSink,
    base: usize,
    root: bool,
}

impl<'p> Origin<'p> {
    pub(crate) fn root(sink: &'p PartsSink, base: usize) -> Origin<'p> {
        Origin {
            sink,
            base,
            root: true,
        }
    }

    /// The origin of a verbatim body whose position 0 is this text's `at`.
    pub(crate) fn body_at(self, at: usize) -> Origin<'p> {
        Origin {
            sink: self.sink,
            base: self.base + at,
            root: false,
        }
    }

    pub(crate) fn is_root(self) -> bool {
        self.root
    }

    pub(crate) fn head(self, span: Span, parts: HeadParts) {
        let d = self.base;
        let parts = HeadParts {
            heading_prefix: parts.heading_prefix.map(|s| shift(s, d)),
            marker: parts.marker.map(|s| shift(s, d)),
            priority: parts.priority.map(|s| shift(s, d)),
            title: shift(parts.title, d),
        };
        self.sink.parts.borrow_mut().heads.push((shift(span, d), parts));
    }

    /// Checkboxes of one list, `(pre-order item index, local checkbox span)`.
    pub(crate) fn checkboxes(self, list: Span, items: &[(usize, Span)]) {
        let list = shift(list, self.base);
        self.sink
            .parts
            .borrow_mut()
            .checkboxes
            .extend(items.iter().map(|&(item, c)| CheckboxPart {
                list,
                item,
                checkbox: shift(c, self.base),
            }));
    }

    pub(crate) fn literal(self, span: Span, parts: LiteralParts) {
        let idx = self.reserve_literal();
        self.fill_literal(idx, span, parts);
    }

    /// A slot for a literal whose closer is not known yet, filled by [`Self::fill_literal`]:
    /// a container's entry precedes its children's.
    pub(crate) fn reserve_literal(self) -> usize {
        let mut p = self.sink.parts.borrow_mut();
        p.literals.push((Span(0, 0), placeholder_literal()));
        p.literals.len() - 1
    }

    pub(crate) fn fill_literal(self, idx: usize, span: Span, parts: LiteralParts) {
        let d = self.base;
        self.sink.parts.borrow_mut().literals[idx] = (
            shift(span, d),
            LiteralParts {
                opener: shift(parts.opener, d),
                info: parts.info.map(|s| shift(s, d)),
                body: shift(parts.body, d),
                closer: shift(parts.closer, d),
            },
        );
    }

    pub(crate) fn exact_container(self, span: Span) {
        let idx = self.reserve_exact_container();
        self.fill_exact_container(idx, span);
    }

    pub(crate) fn reserve_exact_container(self) -> usize {
        let mut p = self.sink.parts.borrow_mut();
        p.exact_containers.push(Span(0, 0));
        p.exact_containers.len() - 1
    }

    pub(crate) fn fill_exact_container(self, idx: usize, span: Span) {
        self.sink.parts.borrow_mut().exact_containers[idx] = shift(span, self.base);
    }

    /// The number of planning entries so far: where a paragraph that starts now puts its
    /// entries, though it is parsed after the block that ends it.
    pub(crate) fn planning_mark(self) -> usize {
        self.sink.parts.borrow().planning.len()
    }

    /// Insert planning entries (local spans) at `at`, a [`Self::planning_mark`]. Every entry
    /// after `at` belongs to the one accepted block that ended the paragraph.
    pub(crate) fn planning_at(self, at: usize, entries: &[(Span, PlanningParts)]) {
        if entries.is_empty() {
            return;
        }
        let d = self.base;
        let mut p = self.sink.parts.borrow_mut();
        let at = at.min(p.planning.len());
        crate::metrics::scan_work(p.planning.len() - at + entries.len());
        p.planning.splice(
            at..at,
            entries.iter().map(|&(span, parts)| {
                (
                    shift(span, d),
                    PlanningParts {
                        keyword: shift(parts.keyword, d),
                        timestamp: shift(parts.timestamp, d),
                    },
                )
            }),
        );
    }
}

fn placeholder_literal() -> LiteralParts {
    LiteralParts {
        opener: Span(0, 0),
        info: None,
        body: Span(0, 0),
        closer: Span(0, 0),
    }
}

/// A speculative attempt's entries: dropped unless committed.
pub(crate) struct PartsTx<'p> {
    rollback: Option<(&'p PartsSink, Checkpoint)>,
}

pub(crate) fn parts_tx(origin: Option<Origin<'_>>) -> PartsTx<'_> {
    PartsTx {
        rollback: origin.map(|o| (o.sink, o.sink.checkpoint())),
    }
}

impl PartsTx<'_> {
    pub(crate) fn commit(mut self) {
        self.rollback = None;
    }

    /// Drop the attempt's entries now and keep bracketing what follows.
    pub(crate) fn reset(&self) {
        if let Some((sink, cp)) = self.rollback {
            sink.rollback(cp);
        }
    }
}

impl Drop for PartsTx<'_> {
    fn drop(&mut self) {
        self.reset();
    }
}

/// Planning parts of the top-level `Timestamp` inlines of a verbatim text, in the
/// coordinates of `input` (the text the inlines' spans index). The keyword's width is its
/// kind's; the stamp starts after the parser spaces that follow it.
pub(crate) fn planning_entries(
    inlines: &[crate::projection::Inline],
    input: &str,
    out: &mut Vec<(Span, PlanningParts)>,
) {
    let b = input.as_bytes();
    for inline in inlines {
        crate::metrics::scan_work(1);
        let crate::projection::Inline::Timestamp {
            ts,
            span: Some(span),
            ..
        } = inline
        else {
            continue;
        };
        let width = match ts.as_str() {
            "Scheduled" => "SCHEDULED:".len(),
            "Deadline" => "DEADLINE:".len(),
            "Closed" => "CLOSED:".len(),
            _ => continue,
        };
        let keyword_end = span.0 + width;
        let mut stamp = keyword_end;
        while stamp < span.1 && crate::inline::is_mldoc_timestamp_space(b[stamp]) {
            stamp += 1;
        }
        crate::metrics::scan_work(stamp - keyword_end);
        out.push((
            *span,
            PlanningParts {
                keyword: Span(span.0, keyword_end),
                timestamp: Span(stamp, span.1),
            },
        ));
    }
}
