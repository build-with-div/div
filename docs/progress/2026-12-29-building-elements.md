# Building elements before they are attached, 29 December 2026

## What was slow

A table of 1,000 rows from the styled components, with a button in each
row, took 5.9 s to build and show in a release build and more than a
minute in a debug build. There were two causes.

Every edit of an element resolved its whole style at once, also while
the element was outside the document. A table cell sets 14 properties and
an attribute before it has a place, so it was resolved more than 15 times.

Table, row, cell and list elements never shared a style. The engine shares
the resolved base of elements with equal inputs, except those with
presentational attributes such as `bgcolor`. The check asked whether the
element's kind can have such attributes, not whether it has any.

## What changed

`Engine::build` runs an edit that reads no style afterwards. If the edited
tree is outside the document, its restyle is only noted
(`unplaced_styles.rs` in `div-engine`). `Document` resolves what it noted,
each tree once, before the next call that could read a style. These edits
can wait: creating elements and text, attributes, inline declarations, text
data, and appending inside a tree that is outside the document. Setting or
removing `transform` does not wait, since the engine compares it with the
previous value. Questions about the tree alone, such as a node's parent, no
longer resolve anything. A document over an engine that others hold too (the
C ABI) resolves at every edit as before.

Values are still checked at the call, so a wrong one is an error there.

`html_hints` answers `None` for an element without presentational
attributes, so it can share its style.

## Verification

`crates/divui/tests/unplaced_styles.rs` makes 60 sequences of 60 pseudo-random
edits in two documents. One reads every style after every edit, which resolves
them step by step. The other reads nothing until the end. All computed styles
and boxes have to be equal, and each edit has to be allowed or refused in both.
The sheet has custom properties, `:has()`, sibling, `:empty` and `:last-child`
rules. The test fails when only edits of a tree's topmost element are noted.

## Measurements

Windows, headless, 1,000 rows, one run each, in ms. The machine had other work.

| Release build | Before | After |
| --- | ---: | ---: |
| Table with a button in each row: build | 5,434 | 243 |
| the same: attach | 281 | 49 |
| the same: style and layout | 145 | 139 |
| Table without buttons: build | 4,014 | 118 |
| the same: attach | 279 | 43 |
| Plain rows with a button: build | 872 | 126 |

In a debug build the table with buttons takes 3.2 s to build, attach and lay
out.
