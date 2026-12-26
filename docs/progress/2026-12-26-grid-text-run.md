# A run of text in a grid container is one item: 26 December 2026

- **What an app saw:** `<div style="display:grid; place-items:center">"Count: " {count}</div>` had the label in one row and
  the number in the next, each centred on its own. A `<br>` between two texts was an item too and added gaps, and a text
  node holding only a space between two others was dropped.
- **Cause:** the grid took every text node and every `<br>` as an item of its own. A view has one text node for each
  literal and each expression.
- **Repair** (`crates/div-layout/src/grid/text_run.rs`): text that no box interrupts is one anonymous item (CSS Grid 2,
  section 6). Its nodes are measured, shaped and broken into lines as one text. `<br>` and `<wbr>` belong to it,
  `display: contents` is looked through, and an element with `display: none` doesn't interrupt it. A positioned element
  does, as in a flex container. A text node on its own is measured and laid out as before.
- **Found beside it:** a text of only no-break spaces made no item. It is no collapsible white space, so it makes one.
- **Where the text is** (`crates/div-engine/src/text_range.rs`): the rectangles of a text's characters were looked for only
  in fragments of the text and its ancestors. The box of an anonymous item has the node of the run's first text, so the
  other texts would have had none, and no text cursor over them. That box is now looked into, in flex containers too.
- **Tests:** `crates/div-layout/tests/grid_text_run_tests.rs` (positions and sizes that follow from the standard with a
  font of square glyphs) and `crates/divui/tests/grid_text_run.rs` (a view paints a label and a value as it paints one
  text node with the same content, also after the value changed, and every text of the item has its rectangles).
- **Verified on Windows:** without the repair 13 of the 14 layout tests and the 3 view tests that compare pictures fail;
  with it all pass. Also passed: `grid_layout_oracle` (6), `grid_tracks_oracle` (8), `box_layout_oracle` (2),
  `oof_layout_oracle` (1), `button_layout_oracle` (1), four other grid test files of `div-layout` (11),
  `sp13r_multicol_tests` (116), `sp18_generated_text_tests` (4), two grid test files of `div-engine` (3), `div-layout
  --lib grid` (17), `editor_oracle` (2), `text_selection_oracle` (6) and `touch_and_caret_oracle` (11). Whole suites and a
  pixel comparison were not run.
- **Evidence:** the standard. A search of the recorded fixtures found none with text around a `<br>`, `<wbr>` or `<span>`
  directly in a grid container.
- **Left:**
  - A positioned element between two texts ends the item. That is not recorded in Chrome, and no test holds it.
  - A text item that isn't stretched is never wider than its area, so a word longer than its column starts at the
    column's edge instead of overflowing on both sides when it is centred. This was so for a single text node before.
  - The item takes its inherited style from its first text, not from the container. They differ only if that text is in an
    element with `display: contents` that has a style of its own.
  - `compute_text_run_intrinsic_sizes` and the flex container's measure of a run are to become one function.
  - Flex containers (`crates/div-layout/src/flex/algorithm.rs`) lose text: in `a<span style="display:none"></span>b` the
    `b`, and in `<br>b` everything.
- **Needs census:** yes, pages with several text nodes or a `<br>` directly in a grid container change.

## Sources

Original work.
