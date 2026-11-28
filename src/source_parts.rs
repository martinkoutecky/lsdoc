//! Where the parts the parser recognised are in the source.
//!
//! [`crate::parse_with_source_parts`] returns the blocks of [`crate::parse`] with one more
//! field filled on the nodes that have parts: `head` on `Heading` / `Bullet`,
//! `checkbox_span` on `ListItem`, `planning` on planning `Timestamp`s, `literal` on the
//! delimited literals and `container` on `#+BEGIN_X` containers. Each holds byte ranges of
//! the **input given to the parser**, and the recogniser sets it as it accepts the node,
//! only while the text it reads is a verbatim slice of that input ([`Origin`]). Wherever
//! the parser builds new text to parse (a `>` peel, list-content re-bulleting, a CRLF
//! rewrite, a de-indent, a reparse of a body chunk) no node inside has parts.

use crate::projection::Span;

/// The source bytes of a planning stamp (an `Inline::Timestamp` of kind `Scheduled`,
/// `Deadline` or `Closed`): `keyword` is the keyword with its colon (`SCHEDULED:`),
/// `timestamp` the stamp with both brackets. The bytes between them are parser spaces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanningParts {
    pub keyword: Span,
    pub timestamp: Span,
}

/// The source bytes of an accepted delimited literal: fenced code, a `#+BEGIN_X` block
/// (`Src`, `Example`, `Export`, `CommentBlock`, and through [`ContainerParts`] `Custom` and
/// the `#+BEGIN_QUOTE` form of `Quote`) or display math.
///
/// Between the parts lie only named gaps: the opener line's indentation before `opener`,
/// the opener line's terminator between `info` and `body`, and the closer line's terminator
/// plus the blank lines the node span folds after `closer`. Display math has no `info` and
/// its parts abut: `$$`, the body, `$$`. Every delimited literal with parts is closed.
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

/// The parts of a `#+BEGIN_X` container (`Custom`, the `#+BEGIN_QUOTE` form of `Quote`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContainerParts {
    pub literal: LiteralParts,
    /// Whether the parser read the body byte for byte: the children's spans are byte ranges
    /// of the input and the children carry parts. False for a body it de-indented or whose
    /// CRLF breaks it rewrote; an empty body is read byte for byte.
    pub children_exact: bool,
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

/// The answer to "are the positions of the text being read input bytes": present exactly
/// when that text is a verbatim slice of the parser's input, with the input offset of the
/// text's position 0. `root` marks the document's own text, the only place a heading is
/// kept (a body parse turns its headings into paragraphs).
#[derive(Clone, Copy)]
pub(crate) struct Origin {
    pub(crate) base: usize,
    root: bool,
}

impl Origin {
    pub(crate) fn root(base: usize) -> Origin {
        Origin { base, root: true }
    }

    /// The origin of a verbatim body whose position 0 is this text's `at`.
    pub(crate) fn body_at(self, at: usize) -> Origin {
        Origin {
            base: self.base + at,
            root: false,
        }
    }

    pub(crate) fn is_root(self) -> bool {
        self.root
    }

    /// A span of the text being read, in input coordinates.
    pub(crate) fn span(self, s: Span) -> Span {
        Span(s.0 + self.base, s.1 + self.base)
    }

    fn literal_parts(self, parts: LiteralParts) -> LiteralParts {
        LiteralParts {
            opener: self.span(parts.opener),
            info: parts.info.map(|s| self.span(s)),
            body: self.span(parts.body),
            closer: self.span(parts.closer),
        }
    }

    pub(crate) fn literal(self, parts: LiteralParts) -> Box<LiteralParts> {
        Box::new(self.literal_parts(parts))
    }

    pub(crate) fn container(self, parts: LiteralParts, children_exact: bool) -> Box<ContainerParts> {
        Box::new(ContainerParts {
            literal: self.literal_parts(parts),
            children_exact,
        })
    }

    pub(crate) fn head(self, parts: HeadParts) -> Box<HeadParts> {
        Box::new(HeadParts {
            heading_prefix: parts.heading_prefix.map(|s| self.span(s)),
            marker: parts.marker.map(|s| self.span(s)),
            priority: parts.priority.map(|s| self.span(s)),
            title: self.span(parts.title),
        })
    }
}
