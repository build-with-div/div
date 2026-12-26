# Layout: opacity groups, preserved line breaks, table cells and long texts

Owner: engine layout (`div-layout`). Seven faults found by reading the code.

- **A translucent box placed the absolutely positioned boxes in it.** `opacity`
  below 1 makes a stacking context, not a containing block, so an overlay with
  `inset: 0` in a wrapper that fades took the wrapper's size. The real
  containing block now lays the box out, and its fragment then moves into the
  translucent box's, which draws both as one group (`opacity_groups.rs`). Flex
  and grid wrappers already placed such a box right, but drew it outside the
  group, at full opacity; they use the same step.
- **`pre-wrap` and `pre-line` text stopped wrapping after a word wider than the
  box**, up to the next newline. Only that word overflows now.
- **A `pre-wrap` line wrapped one word early** when only the space after the
  word didn't fit. Preserved spaces at the end of a line hang (CSS Text 3,
  section 4.1.3); those of `break-spaces` still count.
- **Line breaking took time quadratic in the length of a text.** A line now
  looks for soft wraps in a piece of the text that grows only while everything
  in it fits (`break_window.rs`), and character offsets come from one map.
- **Children of a table that are no table parts got a cell each**, side by
  side. A run of them shares one anonymous cell (CSS 2.2, section 17.2.1), in
  the table, beside rows, and beside the cells of a row
  (`anonymous_cells.rs`).
- **A shrink-to-fit flex container was as wide as all lines of its text
  together** when a `<br>` divides it. It is as wide as the longest line, and
  its min-content width is the widest piece without a wrap.
- **Scroll extents compared every line of a block with every other.** The
  question whether there are blocks among the lines is asked once for a box,
  and only for one that scrolls.

Evidence: the recordings `oof-layout-v1`, whose four listed gaps close, and
`editor-v1` (box `pre-wrap`), and the named specification sections. The tests
of the two quadratic paths count the work, not the time.

Verify: `cargo test -p div-layout` and
`cargo test -p divui --test layout_groups_and_runs --test oof_layout_oracle --test editor_oracle`.

Named gaps:

- Inside a multi-column container a translucent box still places the
  positioned boxes in it; columns split the two together.
- A translucent inline box (`display: inline`) draws a positioned box in it
  outside its group, and so does any translucent box for a fixed one.
- A box between the translucent one and the containing block that clips or
  scrolls, also clips and scrolls a positioned box in the group; in Chromium
  it doesn't.
- An absolutely positioned box that is the only improper child in its place in
  a table still counts as a cell in the flow; with another one beside it, it
  is placed by its insets.
- A `colspan` larger than the table still reserves border spacing for the
  columns that no cell starts in. A recording with spacing above 0 has to show
  how many gaps Chromium keeps.
- Chromium gives the hanging spaces of a `pre-wrap` line a rectangle of their
  own in `Range.getClientRects()`; Div gives one for the text and the spaces.
