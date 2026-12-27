# Positioned boxes with a fit-content width stay in the window

**What an app saw.** A popover with a paragraph longer than the window was as
wide as the unwrapped paragraph. It started at the left edge and the rest ran
off the right side, out of reach. So did every positioned box with
`width: fit-content`, a non-modal `dialog`, a box with `justify-self: center`
between two insets, and a positioned table with an automatic width.

**Cause.** Positioned layout took the max-content width for `fit-content` and
for tables. The space between the insets was never part of it.

**Repair.**
- `crates/div-layout/src/out_of_flow.rs`: the width is now min(max-content,
  max(min-content, space)). The space is the containing block without the
  insets and margins, or the static position's interval if both insets are
  automatic (CSS Sizing 3 section 2.1, CSS Positioned Layout 3 section 4.1,
  CSS 2.2 section 10.3.7). `min-width` and `max-width: fit-content` use the
  same value. A `min-width` of a content keyword no longer switches a definite
  `max-width` off.
- A positioned table between a top and a bottom inset takes its height at its
  used width, so wrapped lines count.
- `crates/div-layout/src/flex/algorithm.rs`: `min-width` and
  `max-width: fit-content` of a flex container had the same fault, in the flow
  too.

**Test.** `cargo test -p div-engine --test positioned_fit_content`: a popover
with a long paragraph, and 23 boxes whose rectangles follow from the sections
above. There is no recording of these cases yet. Without the repair the popover
and 21 of the boxes fail; the other two hold content that fits.

**Left.**
- The cases should be recorded in Chrome and compared.
- A popover taller than the window still runs out of it at the bottom, as the
  block size of `fit-content` is the content's height (CSS Sizing 3
  section 5.2). It needs an author `max-height`.
- Floats directly inside a `display: table` box, without a cell, each get a
  cell of their own and don't wrap, in the flow too. A separate fault.
- In the flow, a grid container and a table still ignore
  `max-width: fit-content`, and the grid container also `min-width:
  fit-content`. An inline flex container, and one that is a grid item or an
  item of a column, still takes its max-content width for that maximum.
- A float with `width: fit-content` doesn't take its own margins off the
  space: 400 pixels instead of 350 beside a 50 pixel margin.
