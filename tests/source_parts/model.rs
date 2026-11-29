//! What a present source part claims about the input: a claim is an enclosing extent and a
//! shape whose positions are relative to that extent, and `Claim::check` decides it on the
//! bytes alone. The lexical vocabulary (spaces, head layout, markers, priorities, planning
//! keywords and stamps, delimiter pairs) is a `Policy` the caller supplies from the node's
//! own values or from fixtures, never from the bytes a part points at.
//!
//! All ranges are half-open byte ranges; `bytes` clamps like a drop-then-take, so a check of
//! an out-of-bounds range is false rather than a panic.

use lsdoc::ast::Span;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HeadKind {
    Atx,
    Org,
    Bullet,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Planning {
    Scheduled,
    Deadline,
    Closed,
}

/// The kind of a line-delimited literal. `Src` is either form the parser reads as source:
/// a fence or a `#+BEGIN_SRC` block.
#[derive(Clone, Debug, PartialEq)]
pub enum LineKind {
    Src,
    Raw(String),
    Container(String),
}

pub struct Policy<'a> {
    pub space: fn(u8) -> bool,
    /// The bytes of the extent before its first field.
    pub head_lead: fn(HeadKind, &[u8]) -> bool,
    pub marker: fn(&[u8]) -> bool,
    pub priority: fn(&[u8]) -> bool,
    /// The keyword with its colon.
    pub keyword: fn(Planning, &[u8]) -> bool,
    /// The stamp with both brackets.
    pub stamp: &'a dyn Fn(Planning, &[u8]) -> bool,
    /// The opener token and the whole closer line.
    pub delimiters: fn(&LineKind, &[u8], &[u8]) -> bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// `marker` and `priority` carry the node's value; `heading` is the `#` / `*` run.
    /// `dropped`: the title is empty, directly after the priority, and the bytes after it
    /// up to the line break are text glued to the priority that the parser dropped (they
    /// start with a non-space byte and hold no break).
    Head {
        kind: HeadKind,
        heading: Option<Span>,
        marker: Option<(Span, Vec<u8>)>,
        priority: Option<(Span, Vec<u8>)>,
        title: Span,
        dropped: bool,
    },
    /// The enclosing extent is the token.
    Checkbox(bool),
    Planning {
        kind: Planning,
        keyword: Span,
        stamp: Span,
    },
    /// `text` is the node's math text.
    Math {
        opener: Span,
        body: Span,
        closer: Span,
        text: Vec<u8>,
    },
    Lines {
        kind: LineKind,
        opener: Span,
        info: Span,
        body: Span,
        closer: Span,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Claim {
    pub extent: Span,
    pub shape: Shape,
}

pub fn bytes(input: &[u8], s: Span) -> &[u8] {
    let start = s.0.min(input.len());
    let stop = (start + s.1.saturating_sub(s.0)).min(input.len());
    &input[start..stop]
}

fn fits(s: Span, n: usize) -> bool {
    s.0 <= s.1 && s.1 <= n
}

fn gap(input: &[u8], start: usize, stop: usize) -> &[u8] {
    bytes(input, Span(start, stop))
}

fn break_byte(b: &u8) -> bool {
    *b == b'\r' || *b == b'\n'
}

fn physical_break(b: &[u8]) -> bool {
    b == b"\n" || b == b"\r" || b == b"\r\n"
}

fn ordered_fields(n: usize, mut cursor: usize, fields: &[Span]) -> bool {
    for s in fields {
        if !(cursor <= s.0 && fits(*s, n)) {
            return false;
        }
        cursor = s.1;
    }
    true
}

fn head_gaps(space: fn(u8) -> bool, input: &[u8], mut cursor: usize, fields: &[Span]) -> bool {
    for s in fields {
        if !gap(input, cursor, s.0).iter().all(|&b| space(b)) {
            return false;
        }
        cursor = s.1;
    }
    true
}

fn head_prefix(kind: HeadKind, raw: &[u8]) -> bool {
    let ch = if kind == HeadKind::Org { b'*' } else { b'#' };
    !raw.is_empty() && raw.iter().all(|&b| b == ch)
}

fn stamp_brackets(raw: &[u8]) -> bool {
    matches!(
        (raw.first(), raw.last()),
        (Some(b'<'), Some(b'>')) | (Some(b'['), Some(b']'))
    )
}

impl Shape {
    pub fn fields(&self) -> Vec<Span> {
        match self {
            Shape::Head {
                heading,
                marker,
                priority,
                title,
                ..
            } => heading
                .iter()
                .copied()
                .chain(marker.iter().map(|(s, _)| *s))
                .chain(priority.iter().map(|(s, _)| *s))
                .chain([*title])
                .collect(),
            Shape::Checkbox(_) => Vec::new(),
            Shape::Planning { keyword, stamp, .. } => vec![*keyword, *stamp],
            Shape::Math {
                opener,
                body,
                closer,
                ..
            } => vec![*opener, *body, *closer],
            Shape::Lines {
                opener,
                info,
                body,
                closer,
                ..
            } => vec![*opener, *info, *body, *closer],
        }
    }

    /// `input` is the claim's extent.
    pub fn check(&self, p: &Policy<'_>, input: &[u8]) -> bool {
        let fields = self.fields();
        if !ordered_fields(input.len(), 0, &fields) {
            return false;
        }
        let space = |b: &u8| (p.space)(*b);
        match self {
            Shape::Head {
                kind,
                heading,
                marker,
                priority,
                title,
                dropped,
            } => {
                let first = fields[0];
                let tail = &input[title.1..];
                let glued = *dropped
                    && title.0 == title.1
                    && priority.as_ref().is_some_and(|(s, _)| s.1 == title.0)
                    && tail.first().is_some_and(|b| !space(b) && !break_byte(b));
                if *dropped && !glued {
                    return false;
                }
                let tail = if *dropped {
                    let n = tail.iter().take_while(|b| !break_byte(b)).count();
                    &tail[n..]
                } else if title.0 == title.1 {
                    let n = tail.iter().take_while(|b| space(b)).count();
                    &tail[n..]
                } else {
                    tail
                };
                (p.head_lead)(*kind, &input[..first.0])
                    && head_gaps(p.space, input, first.1, &fields[1..])
                    && tail.iter().all(break_byte)
                    && !bytes(input, *title).iter().any(break_byte)
                    && (heading.is_some() || *kind == HeadKind::Bullet)
                    && heading.is_none_or(|s| head_prefix(*kind, bytes(input, s)))
                    && marker.as_ref().is_none_or(|(s, value)| {
                        !value.is_empty() && (p.marker)(value) && bytes(input, *s) == &value[..]
                    })
                    && priority.as_ref().is_none_or(|(s, value)| {
                        let token = [b"[#", &value[..], b"]"].concat();
                        !value.is_empty() && (p.priority)(value) && bytes(input, *s) == &token[..]
                    })
            }
            Shape::Checkbox(checked) => {
                input == if *checked { b"[x]" } else { b"[ ]" } || (*checked && input == b"[X]")
            }
            Shape::Planning {
                kind,
                keyword,
                stamp,
            } => {
                let label = bytes(input, *keyword);
                let raw = bytes(input, *stamp);
                keyword.0 == 0
                    && stamp.1 == input.len()
                    && label.last() == Some(&b':')
                    && (p.keyword)(*kind, label)
                    && gap(input, keyword.1, stamp.0).iter().all(space)
                    && stamp_brackets(raw)
                    && (p.stamp)(*kind, raw)
            }
            Shape::Math {
                opener,
                body,
                closer,
                text,
            } => {
                input[..opener.0].iter().all(space)
                    && bytes(input, *opener) == b"$$"
                    && bytes(input, *body) == &text[..]
                    && bytes(input, *closer) == b"$$"
                    && opener.1 == body.0
                    && body.1 == closer.0
                    && input[closer.1..].iter().all(break_byte)
            }
            Shape::Lines {
                kind,
                opener,
                info,
                body,
                closer,
            } => {
                let ending = gap(input, info.1, body.0);
                let raw_body = bytes(input, *body);
                input[..opener.0].iter().all(space)
                    && opener.0 < opener.1
                    && closer.0 < closer.1
                    && (p.delimiters)(kind, bytes(input, *opener), bytes(input, *closer))
                    && opener.1 == info.0
                    && !bytes(input, *info).iter().any(break_byte)
                    && physical_break(ending)
                    && !(ending == b"\r" && raw_body.first() == Some(&b'\n'))
                    && body.1 == closer.0
                    && (raw_body.is_empty() || raw_body.last().is_some_and(break_byte))
                    && !bytes(input, *closer).iter().any(break_byte)
                    && input[closer.1..].iter().all(break_byte)
            }
        }
    }
}

impl Claim {
    pub fn check(&self, p: &Policy<'_>, input: &[u8]) -> bool {
        fits(self.extent, input.len()) && self.shape.check(p, bytes(input, self.extent))
    }
}
