# Flex items with a minimum height, and text directly in a flex container (26 December 2026)

Branch `fix/flex-min-text`. Subsystem: layout (`div-layout`, `flex` and `intrinsic_sizing`).

## What an app saw

1. In a row of automatic height, an item with `min-height` was only that high, however tall its content was. With
   `min-height: 0` the row had no height. The next content was drawn over it.
2. A sentence directly in a column container with `align-items: center`, `flex-start` or `flex-end` stayed on one line
   and ran out of the container.
3. Text made of several nodes (`"You have " {count} " messages"`), or one text and the empty marker that a region ends
   with, could not shrink below one line in a row container.

Found next to them: a run of several text nodes was measured without the spaces at the node boundaries, so a
shrink-to-fit container (`inline-flex`, `width: max-content`) was too narrow for its own text and wrapped it; a
centred column took the height of such a run from its first node; a `display: none` element between two texts made the
second one disappear; an `inline-flex` box with a `<br>` directly inside it ignored the boxes beside the text.

## Cause and repair

- The hypothetical cross size of an item with a fixed `min-height` was that minimum, without a layout. The shortcut is
  gone: the item is laid out, then the caller clamps (CSS Flexbox 1, section 9.4, step 7).
- Each place measured a run of text in its own way, some with max-content as the minimum. `flex/text_run.rs` now splits
  the children into items and measures a run as the one anonymous block that section 4 describes, with the collected
  and shaped items that its layout uses. The flex base size, the automatic minimum, the cross size and the
  container's own min- and max-content sizes all take it from there. A single text node is measured as before.
- `inline-flex` on a line had its own way to measure text with a `<br>`, which that replaces.

## Verification

- `crates/div-layout/tests/flex_text_run_tests.rs`, 14 tests. The reference is the same text inside an unstyled block
  element, which section 4 makes equivalent. Without the repair 13 of them fail. The other one compares vertical text
  with horizontal text and passed before too.
- `pass_cache::tests::a_minimum_height_adds_no_layouts_to_nested_rows`: nested rows with a minimum height need exactly
  the layouts of rows without one, and the count grows linearly with depth.

- A one-time check, not in the repository: about 6,000 generated runs of text (`<br>`, spaces, empty nodes, five
  `white-space` values, rows and columns, `inline-flex`, min- and max-content widths) were laid out directly in a flex
  container and inside a block element, none starting with `<br>` (see below). All had the same text rectangles; before
  the repair 2,372 differed. Of 3,000
  generated items with a minimum height, two were wrong (see below); before, 1,308 were.

No new Chrome recording was made, and no pixel comparison was run.

## Left

- A run that starts with `<br>` is still left out of the container; a block element around it is two lines high.
- A `<wbr>` between two texts still splits the run into three items.
- In a vertical block (no flex container) that is sized by its content, several text nodes are still measured one by
  one, without the spaces between them.
- `text-indent` is not part of the measured width of text, in a flex container or in a block, so an indented line can
  wrap in a box that is sized by it.
- An item with `box-sizing: border-box` and a `max-height` smaller than its own padding and borders is as high as those,
  but its line is only as high as `max-height`. This is older than the repair.
