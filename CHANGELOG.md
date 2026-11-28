# Changelog

Releases before 0.5.12 are described in their release commits and in `DIVERGENCES.md`.

## [Unreleased]

### Added
- Delimiter spans on property and drawer blocks, all `#[serde(skip)]` so the JSON projection is
  unchanged by them: `Block::Properties` carries `drawers` (`DrawerSpan { open, close }` per
  folded `:PROPERTIES:` drawer) and `entries` (`EntrySpan { line, key, value, syntax }` per
  property, `syntax` one of `Drawer`, `Markdown`, `Directive`); `Block::Directive` carries
  `line`, `key` and `value_span`; `Block::Drawer` carries `open` and `close`. Lines end at LF,
  CRLF or a bare CR. `open` and an entry `line` include their terminator; `close` covers the
  closer's leading spaces, `:END:` and its terminator when the drawer took it, and never a
  same-line tail (mldoc gives every tail its own paragraph). A folded blank line belongs to no
  part. Spans of blocks nested in list items are item-local, like the block span. Every fold
  path records parts only for what it accepts, checked by a debug assertion and by
  `tests/drawer_spans.rs` over every harness input.
- Harness: `drawer-spans-probe.json` (from `drawer-spans-probe.gen.mjs`), 484 property-drawer
  delimiter inputs (82 shapes × md/org × LF/CRLF/CR), appended to the block and Org corpora.

### Fixed
The fold of property drawers now follows mldoc's `many1 (parse1 <|> parse2)`: after `:END:` the
next item may start on the same line, a drawer takes its line end only when `:END:` ends the
line, and the first byte no item accepts ends the node. Changed projections (each in md and
org, LF and CRLF, unless noted; the bare-CR variants were already right):
- `:END::PROPERTIES:` and `:END:  :PROPERTIES:` (Org; Markdown was right): the two drawers, and
  a third after a second shared line, fold into one node instead of one node each.
- `:END:` followed by a tail (` rest`, a blank, a tab) before a later directive, Markdown row
  or drawer, with or without a blank line between: the node ends at `:END:`, the tail is a
  paragraph (or a heading, `:END: # h` / `:END:* h`, which the outline now reports) and the
  later construct is its own block. The node no longer absorbs it.
- A clean `:END:` line followed by a later drawer that closes with a tail, with `:END:` and a
  bare CR, or with `:END:#+x: y` / `:END:k:: v`: the later drawer folds into the first node
  instead of standing alone.
- A clean `:END:` line followed by a later drawer whose body holds a non-property line (Org):
  the first node keeps only its own properties; the later drawer stays a generic drawer and no
  longer leaks its properties into the first node.
- Markdown `k:: v` followed by a drawer that closes with a tail, a blank or a bare CR: the row
  and the drawer form one node.
- `:END:#+a b: c` (a directive name with a space): a separate directive, not a folded property.
- The same families after a heading, and in Org list items and `#+BEGIN_QUOTE` bodies, where
  mldoc has no drawer parser: consecutive `:` lines, a closer's tail and an adjacent drawer
  included, form one fixed-width example instead of examples split around the tail.
- Span only: a shared `:END::PROPERTIES:` whose second drawer is rejected now starts the generic
  drawer at the second `:PROPERTIES:`, not at the start of the line.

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
