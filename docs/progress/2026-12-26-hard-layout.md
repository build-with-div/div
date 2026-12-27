# Layout: opacity groups, preserved line breaks, table cells and long texts

Owner: engine layout (`div-layout`). Faults found by reading the code.

- **A translucent box placed the absolutely positioned boxes in it.** `opacity`
  below 1 makes a stacking context, not a containing block, so an overlay with
  `inset: 0` in a wrapper that fades took the wrapper's size. The real
  containing block now lays the box out, and its fragment then moves into the
  translucent box's, which draws both as one group (`opacity_groups.rs`). Flex
  and grid wrappers already placed such a box right, but drew it outside the
  group, at full opacity; they use the same step. A step of a transition or an
  animation that takes the opacity below 1, or back to it, lays such a page
  out again; without that the overlay kept its full strength until the end of
  a fade.
- **`pre-wrap` and `pre-line` text stopped wrapping after a word wider than the
  box**, up to the next newline. Only that word overflows now.
- **A `pre-wrap` line wrapped one word early** when only the space after the
  word didn't fit. Preserved spaces at the end of a line hang (CSS Text 3,
  section 4.1.3); those of `break-spaces` still count. A box that scrolls
  doesn't scroll to them (`padded-line-scroll-v1`).
- **A soft or automatic hyphen in a text with preserved newlines divided a
  word without a hyphen.** Text before a newline wraps the same way as other
  text now.
- **Line breaking took time quadratic in the length of a text.** Its search for
  soft wraps in steps is in `2026-12-26-shaping-speed.md`; text before a
  preserved newline uses it too, and character offsets come from one map.
- **Children of a table that are no table parts got a cell each**, side by
  side. A run of them shares one anonymous cell (CSS 2.2, section 17.2.1), in
  the table, beside rows, and beside the cells of a row
  (`anonymous_cells.rs`). Tables inside each other keep the results of their
  layout, so the depth costs linear work.
- **A `colspan` larger than the table made room for columns that nothing is
  in**, one border spacing each. Without a cell that starts in it and a `<col>`
  with a width, a column of an automatic table now gets neither width nor
  spacing (`unused_columns.rs`).
- **A shrink-to-fit flex container was as wide as all lines of its text
  together** when a `<br>` divides it. The flex text runs (`flex/text_run.rs`)
  repaired that; a test for a container of several lines is added here.
- **Scroll extents compared every line of a block with every other.** The
  question whether there are blocks among the lines is asked once for a box,
  and only for one that scrolls.

Evidence: the recordings `oof-layout-v1`, whose four listed gaps close,
`editor-v1` (box `pre-wrap`: all caret positions, and all but 11 of the ranges)
and `padded-line-scroll-v1`; `table-columns-v1`, whose spacing gap closes, and
the new `table-empty-columns-v1`, all 81 cases of which match;
`multicol-sizes-v1`, where two vertical tables match now; and the named
specification sections. The tests of the two quadratic paths count the work,
not the time.

Verify: `cargo test -p div-layout` and
`cargo test -p divui --test layout_groups_and_runs --test oof_layout_oracle --test editor_oracle --test padded_line_scroll --test table_columns_oracle`.

Named gaps:

- Inside a multi-column container a translucent box still places the
  positioned boxes in it; columns split the two together.
- A translucent inline box (`display: inline`) draws a positioned box in it
  outside its group, and so does any translucent box for a fixed one.
- A translucent box that clips or scrolls, and one that does so between it and
  the containing block, also clips and scrolls a positioned box in the group,
  and counts it in its scroll extents; in Chromium it doesn't. A box placed
  outside such a wrapper is therefore not drawn while the wrapper is
  translucent.
- An absolutely positioned box that is the only improper child in its place in
  a table still counts as a cell in the flow; with another one beside it, it
  is placed by its insets.
- A `<textarea>` still scrolls sideways to the spaces that hang at the end of
  a line; its lines come from the text control's own layout.
- Chromium gives the hanging spaces of a `pre-wrap` line a rectangle of their
  own in `Range.getClientRects()`; Div gives one for the text and the spaces.
