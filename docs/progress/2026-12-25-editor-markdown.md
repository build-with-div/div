# 25 December 2026 — What a code editor and a README page needed

- An editing host takes focus from script, a click and Tab, and shows the focus ring after a click. Typing into it is still missing.
- A `<br>` has a rectangle and uses its parent's font. A text range's rectangles use the rounded font box.
- Rows, row groups and cells in a block get one anonymous table, so `table { display: block }` keeps its columns, borders and spacing. Missing: runs inside a `display: contents` child, in a multi-column box or in an inline box.
- An inline block sits on its last line, never on a table in it. Before, only one font family had that; all others used the first line.
- A unitless `line-height` multiplies the font size in 1/64 px. A scroll container's padding follows the end of its lines, and a line that is too long starts at its start whatever its alignment.
- A new or removed child restyles the document only where a selector can see it. 100 insertions at the top took 570 to 740 ms before and 33 to 51 ms after (Windows, debug).
- Changed expectation: `text_align_right_overflow_*` said a long right-aligned line runs out to the left. Chrome starts it at the left edge (padded-line-scroll-v1).
- Gaps named in the tests: a line of only inline blocks no higher than its line height is 16px, Chrome 21px; 1/64 px in two `<br>` boxes; a negative indent, a float without room beside it, and text hidden by an ellipsis, in `scrollWidth`; a click beside an input in an editing host.
- No full suite and no census. Needs census: yes. Line heights, inline-block baselines and scroll widths change on ordinary pages.

## Sources

Original work. Evidence: captures of Chrome 147.0.7727.50 in `editing-host-focus-v1`, `line-break-rects-v1`, `anonymous-table-rects-v1`, `number-line-height-v1` and `padded-line-scroll-v1`; CSS Tables 3 section 2.2, CSS 2.2 section 10.8.1, CSS Overflow 3 section 2.2.

## Heights of a break with its own font (26 December)

`semantic_break_sequences_use_the_break_strut_without_a_phantom_line` in `crates/div-layout/tests/sp17_auto_height_flex_basis_tests.rs` expected a `<br>` with a line height of 40px to make its line 40px high. That was never measured. In Chrome 147.0.7727.50 the line keeps the parent's height: the recording has four more boxes, `tall-*`, and its other values are unchanged. The test now expects 10, 10, 20 and 20px and is called `semantic_break_sequences_use_the_parents_strut_without_a_phantom_line`.
