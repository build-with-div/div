# Rows without wrappers — 25 December 2026

- `For`, `Show`, `DynChild`, `ErrorBoundary`, `PresenceFor` and `PresenceShow` put what they show straight into the parent. There is no `display: contents` box and no `span` any more: `ul > li`,
  `:first-child`, `:nth-child()`, `li + li` and `ul:empty` match as on the web. One empty text node behind the content keeps its place; it has no box and no selector counts it.
- A row that moves keeps focus, scroll offsets, a text control's selection and running animations. Only the rows that must move do, because a page selection inside a moved row collapses, as in Chrome.
- The page selection follows the DOM's live ranges: rows and text can come, go, move and change around it (`page_selection.rs`).
- A listener written on a component whose root is `Show` or `For` goes to each top-level element it shows, now and later. Text there has no element, so it does not get one.
- Several edits of a parent's children restyle once. Without sibling rules only the new rows are restyled. A cascade pass finds each element's place among its siblings once (`sibling_index.rs`), so
  `:nth-child()` on a long list is no longer quadratic. `:empty` follows inserted, removed and changed text.
- Empty text no longer adds a `gap` to the width of a shrink-to-fit flex container.

## Evidence

`tools/qualification/capture_list_rows_oracle.py` recorded `tests/fidelity/fixtures/list-rows-v1` from Chrome 147.0.7727.50 on Linux: selectors, boxes and selection, two equal runs.
Tests: `list_rows_oracle`, `list_rows`, and the changed `view_children`, `dom_nodes_oracle`, `text_selection_oracle`.

## Times

`cargo run --release -p divui --example list_rows_timing`, Windows, milliseconds for the change itself (signal write, DOM edits, restyle); a row is a `li` with a `span` and a `button`. Other builds ran on the
machine. After: median of 3 runs. Before: median of 5 for 1,000 rows without a sheet, else one run.

| | Before, no sheet | After, no sheet | Before, sheet | After, sheet | After, sheet with `:nth-child()`, `+`, `:last-child` |
| --- | --- | --- | --- | --- | --- |
| 1,000 rows: mount | 1,044 | 748 | 98,459 | 1,548 | 1,746 |
| append one | 1.1 | 1.5 | 170 | 1.6 | 172 |
| move last to front | 0.8 | 1.2 | 156 | 1.1 | 173 |
| reverse | 76 | 11 | 207,714 | 11 | 167 |
| clear | 32 | 34 | 116,101 | 33 | 36 |
| 5,000 rows: mount | 12,539 | 9,116 | not run | 6,577 | 10,036 |
| append one | 5.7 | 5.2 | not run | 7.9 | 944 |
| move last to front | 3.8 | 6.7 | not run | 5.7 | 897 |
| reverse | 297 | 57 | not run | 46 | 880 |
| clear | 142 | 165 | not run | 161 | 182 |

Before, 1,000 rows with sibling rules did not finish mounting and changing in the time left of eight minutes, so there is no number. The style and layout update of the next frame is not part of these
numbers: after a change it takes about 85 ms for 1,000 and 400 ms for 5,000 rows with the sheet, before and after alike at 1,000. Without a sheet the rows are one paragraph of inline boxes, and that
frame takes 6 to 9 s for 5,000 rows, before too. Both belong to layout.

## Named gaps

- When a row is inserted before an end of the selection that stands between rows, Chrome's `toString()` and highlight keep the old index while `anchorOffset` moves. Div's selection follows the
  standard in both (`STALE_AFTER_INSERTION` in `list_rows_oracle.rs`).
- While a text control has the focus, Chrome's `Selection` is a caret in the control's parent; Div reports none.
- `ref=` on a component that returns `Show` or `For` panics, as it returns no single element. Before, it named the wrapper.
- An `inline-flex` box whose items have no text has another baseline than in Chrome (the line around it was 20px high, Chrome's 25px). Found while capturing, not caused here.

## Sources

Original work. DOM Standard §4.2.3 (insert, remove, move), §4.10 (replace data), §5.5 (live ranges); CSS Flexbox 1 §4; Selectors 4 §13.
