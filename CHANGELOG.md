# Changelog

Releases before 0.5.12 are described in their release commits and in `DIVERGENCES.md`.

## [Unreleased]

### Changed
- Raw HTML at the start of a line (also a heading or bullet title, after a TODO marker and a
  priority) is inline HTML unless the line holds nothing else, so `- <mark>x</mark> rest` reads
  like `- a <mark>x</mark> rest`. A line of only HTML, and multi-line HTML, stay a raw-HTML block.
  HTML after another block on the same line (`$$x$$ <b>a</b> rest`) keeps mldoc's split. Both
  formats. An intentional divergence from mldoc
  ([logseq/mldoc#100](https://github.com/logseq/mldoc/issues/100)): D52 in `DIVERGENCES.md`.
- Harness: the `line-start-inline-html` intentional-divergence classifier proves each D52 hit.

### Fixed
- An empty declaration `<!>` no longer hides a later `<!…>` declaration in the same document:
  `<!>` followed by a line `<!DOCTYPE html>` reads that line as a raw-HTML block, as mldoc does.

## [0.5.12]

### Added
- `property_references(value, format)`: mldoc's `Property.property_references` (Logseq's
  `getReferences`), the whole-value inline parse with macros disabled that decides a property
  value's references. Spans index the value. A value without `{{` reads exactly as `inline`.
- `parse_format_without_property_page_refs(input, format)`: `parse_format` whose `refs.page`
  leaves out property-value page references (block references stay), for a consumer that reads
  property values with `property_references` itself.
- Harness: `propgate.mjs`, a property-reference gate against mldoc `getReferences`, one oracle
  process per value, over `corpus.property.json` (165 values × md, org); part of `run.mjs`.

### Unchanged
- Every existing entry point returns what it did in 0.5.11. The gate's three known
  differences are D51 in `DIVERGENCES.md`.
