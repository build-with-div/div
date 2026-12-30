# Long lists, 30 December 2026

`VirtualFor` in `crates/divui/src/virtual_list.rs` shows a list of any length
and gives elements only to the rows in sight and a few around them.

- Rows can have any height. A row is measured when it is laid out, and the
  scroll offset is corrected in the same frame, before it is drawn.
- What is in sight stays in place when rows above it come, go or change their
  height.
- `scroll_to_row` and `scroll_to_end`, also with `scroll-behavior: smooth`;
  `stay_at_end` for chats and logs, which `set_stay_at_end` pauses; the signals
  `rows_in_sight` and `is_at_end`.
- The row with the focus keeps its elements when it goes out of sight. Each row
  says which of how many it is with `aria-posinset` and `aria-setsize`.

The Tab key did not scroll to what it focused before, which a list needs.
Now it scrolls as far as the pinned Chrome 147 does, and so does
`Element::focus`: all 882 recorded steps of `tab-reveal-v1` are equal.

Empty boxes stand for the rows without elements. When only the scroll offset
changed, the rows that come into sight are built before the frame's layout, so
the frame has one layout and one recording.

The log viewer uses it, in place of a list of its own for rows of one height.
Medians of one run each on Windows, release build, 100,000 lines, in ms:

| One frame | Its own list | `VirtualFor` |
| --- | --- | --- |
| scroll by a row | 1.15 | 1.28 |
| scroll by ten rows | 2.30 | 2.51 |
| scroll by a page | 7.37 | 5.99 |
| three new lines, following | 4.49 | 5.83 |
| a filter that changes every row | 5.60 | 6.31 |

## Verification

- `cargo test -p divui --features testing --test virtual_list`: 13 passed.
- `cargo test --release -p log-viewer -- --ignored --nocapture`: the table.
- `cargo test -p divui --features testing --test tab_reveal`: 882 of 882 steps.
- `cargo test -p divui --features testing,async,http,dialog --test guides`: the
  guide's example runs.

## Left

- Selecting and finding text reaches only the rows that have elements.
- Positions are exact to the pixel up to about 16.7 million CSS pixels, as far
  as a 32-bit float holds every whole number.
- New lines at the end of a list that follows them cost a second layout.
