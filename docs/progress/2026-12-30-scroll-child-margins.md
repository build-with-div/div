# The margins at the end of a scroll box, 30 December 2026

A scroll box left out the margins after its last child: a list whose last row
had a `margin-bottom` could not be scrolled past the row. The recording
`scroll-child-margins-v1` holds what the pinned Chrome 147 does with 44 kinds
of content in 19 kinds of boxes, in four writing directions, with and without
padding: 6,688 cases.

- The margins that a block, a float or a flex item asks for count, also those
  of a block that is too wide for them.
- In a grid all tracks count, and the margins of the items don't.
- A box without an area adds nothing. Neither does one that lies wholly before
  the start of a box that scrolls. A box that does not scroll still counts how
  far it goes in the other direction.

The rules are in `crates/div-layout/src/scroll_child_margins.rs` and
`scroll_area.rs`.

## Verification

`cargo test -p divui --features testing --test scroll_child_margins`: 6,446 of
6,688 cases are equal to Chrome.

## Left

The other 242 cases are named in the test. Nearly all of them come from where
the layout puts the children or how large it makes them, not from their
margins:

- 48 in multi-column boxes, such as a tall scroll box inside a column;
- 194 in flex boxes: items that hold blocks of a vertical writing mode, and a
  few items of `column-reverse` and of `column` from right to left.
