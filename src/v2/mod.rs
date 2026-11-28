//! Source-transcribed parser used by the public lsdoc entry points.
//!
//! The first invariant is zero behavior drift against the public contract: the normal
//! parser, `LSDOC_ENGINE=v2`, and the strict/report harness paths must produce the same
//! projection for every input v2 owns. The legacy parser remains only as an explicit
//! harness engine.

pub(crate) mod block;
pub(crate) mod source;

use crate::projection::Projection;
use crate::{ast, org_resolver, outline::OutlineHeader, refs, resolver};

pub(crate) fn try_parse_format(input: &str, format: &str) -> Option<Projection> {
    try_parse_format_with(input, format, true)
}

fn try_parse_format_with(input: &str, format: &str, property_pages: bool) -> Option<Projection> {
    let blocks = try_parse_blocks(input, format)?;
    let format = if format == "org" { "org" } else { "md" };
    let refs = refs::extract_refs_with(&blocks, format, property_pages);
    Some(Projection { blocks, refs })
}

pub(crate) fn parse_format(input: &str, format: &str) -> Projection {
    parse_format_with(input, format, true)
}

pub(crate) fn parse_format_with(input: &str, format: &str, property_pages: bool) -> Projection {
    try_parse_format_with(input, format, property_pages)
        .unwrap_or_else(|| panic!("lsdoc v2 parser does not yet own {format:?} input"))
}

pub(crate) fn parse_blocks(input: &str, format: &str) -> Vec<ast::Block> {
    try_parse_blocks(input, format)
        .unwrap_or_else(|| panic!("lsdoc v2 parser does not yet own {format:?} input"))
}

pub(crate) fn parse_blocks_with_parts(input: &str, format: &str) -> Vec<ast::Block> {
    block::try_parse_with_parts(input, format)
        .unwrap_or_else(|| panic!("lsdoc v2 parser does not yet own {format:?} input"))
}

// Keep every public AST path on the same code-generated entry. Without this
// boundary, release LTO can place `parse` and `parse_format` on materially
// different wrapper paths even though both invoke the same parser machine.
#[inline(never)]
fn try_parse_blocks(input: &str, format: &str) -> Option<Vec<ast::Block>> {
    block::try_parse(input, format)
}

pub(crate) fn try_parse_outline(input: &str, format: &str) -> Option<Vec<OutlineHeader>> {
    block::try_parse_outline(input, format)
}

/// Run one parse under `options`; the previous options are back when it returns or unwinds.
pub(crate) fn with_options<T>(options: crate::ReadOptions, parse: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            block::LEADING_CODE_IS_NOT_PROPERTY.with(|o| o.set(self.0));
        }
    }
    let _restore = Restore(
        block::LEADING_CODE_IS_NOT_PROPERTY
            .with(|o| o.replace(options.leading_code_is_not_property)),
    );
    parse()
}

pub(crate) fn inline(input: &str, format: &str) -> Vec<ast::Inline> {
    inline_at(input, format, 0)
}

pub(crate) fn inline_at(input: &str, format: &str, base: usize) -> Vec<ast::Inline> {
    inline_with_parts(input, format, base, None)
}

/// [`inline_at`]; with `origin` (the text is read at the top level of the input) planning
/// stamps carry their parts.
pub(crate) fn inline_with_parts(
    input: &str,
    format: &str,
    base: usize,
    origin: Option<crate::source_parts::Origin>,
) -> Vec<ast::Inline> {
    let parts = origin.map(|o| o.base);
    if format == "org" {
        org_resolver::parse_inline_org_with_parts(input, base, parts)
    } else {
        resolver::parse_inline_with_parts(input, base, parts)
    }
}

#[cfg(test)]
mod tests {
    use crate::ReadOptions;

    /// A call that unwinds under the option leaves the next parse on its thread unaffected.
    #[test]
    fn the_option_does_not_outlive_an_unwinding_call() {
        let on = ReadOptions {
            leading_code_is_not_property: true,
        };
        let input = "`a:: b` tail\n";
        let plain = crate::parse_with_source_parts(input, "md");
        let unwound = std::panic::catch_unwind(|| {
            super::with_options(on, || {
                let read = crate::parse_with_source_parts(input, "md");
                assert_ne!(read, plain, "the option is on inside the call");
                panic!("unwind out of the option-enabled call");
            })
        });
        assert!(unwound.is_err());
        assert_eq!(crate::parse_with_source_parts(input, "md"), plain);
    }
}
