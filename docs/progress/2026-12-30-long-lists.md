# Long lists, 30 December 2026

`VirtualFor` in `crates/divui/src/virtual_list.rs` shows a list of any length
and gives elements only to the rows in sight and a few around them.

- Rows can have any height. A row is measured when it is laid out, and the
  scroll offset is corrected in the same frame, before it is drawn.
- What is in sight stays in place when rows above it come, go or change their
  height.
- `scroll_to_row` and `scroll_to_end`, also with `scroll-behavior: smooth`;
  `stay_at_end` for chats and logs; the signals `rows_in_sight` and
  `is_at_end`.
- The row with the focus keeps its elements when it goes out of sight. Each row
  says which of how many it is with `aria-posinset` and `aria-setsize`.

The Tab key did not scroll to what it focused before, which a list needs.
Now it scrolls as far as the pinned Chrome 147 does, and so does
`Element::focus`: all 882 recorded steps of `tab-reveal-v1` are equal.

## Verification

- `cargo test -p divui --features testing --test virtual_list`: 12 passed.
- `cargo test -p divui --features testing --test tab_reveal`: 882 of 882 steps.
- `cargo test -p divui --features testing,async,http,dialog --test guides`: the
  guide's example runs.

## Left

- Selecting and finding text reaches only the rows that have elements.
- Positions are exact to the pixel up to about 16.7 million CSS pixels, as far
  as a 32-bit float holds every whole number.
- The log viewer keeps its own list, for rows that all have one height.
