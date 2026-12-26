# Pages that `next` broke since main: tables, a multicolumn cell and buttons

Branch `fidelity/table-cell-regressions`, from `next` at e24f9d9e. Owner:
engine layout (`div-layout`). The census of `next` at 299a3eb0
(`next-final-1`) found pages that were exact on `main` and are not on
`next`. A subset bisection names c44766f5 (the merge of the editor and
markdown samples), and inside it commit 49813861 ("table parts in a block
get an anonymous table; an inline block sits on its last line"). That
commit is right in what it does. It exposed two older faults in table
layout and added one fault in inline layout.

## Causes and repairs

1. **A cell with columns was aligned twice.** The multicolumn layout of a
   box with `display: table-cell` placed its columns by `vertical-align`
   itself; a table then placed the cell's contents again from their bottom
   edge. A cell 400px high with 180px of lines and `vertical-align: middle`
   put its first line at 165px instead of 110px. Before 49813861 a lone
   cell in a block was no table, so only the first placement happened; with
   the anonymous table both do, and a `display: table` parent had the fault
   all along. Repair: `ConstraintSpace::table_cell` names the cell that a
   table lays out (and is part of the pass cache's key); the multicolumn
   layout leaves that cell's contents at its content edge.
   Page: `css_multicol/table_multicol-table-cell-vertical-align-001`.
2. **Each non-cell child of a row was its own cell.** CSS 2.2, section
   17.2.1, wraps consecutive children of a row that are no cells in one
   anonymous cell. Div gave each child its own cell, side by side. Repair:
   when all of a row's children are no table parts, the row carries their
   one anonymous cell, as a row group already did. A row that mixes cells
   and other children still gives each other child its own cell (named
   gap). Page: `css_break/table_repeated-section_fixedpos-in-footer-forced-break-print`.
3. **A button sat on its first line.** 49813861 made inline blocks outside
   the deterministic text profile sit on their last line and exempted every
   form control. Pinned Chrome puts a button on its last line too (two lines
   of 20px Ahem: baseline 36px from its top), and an empty button on the end
   of its content box. Repair: a `<button>` element sits on its last line,
   and without lines on its content box's end; other controls keep a
   baseline of their own. Pages: `css_multicol/multicol-span-all-button-001`
   and its `-ref`.

   The first version of this repair (5d4bbd86) applied to every control
   with the button role, so an `<input type=submit>` sat on its content
   box's end too; `div-components` `preset_oracle` showed it 7px too high
   under shadcn/ui's style sheet. Pinned Chrome puts such an input on its
   own text's baseline (16px down in 20px Ahem, 36px in a 60px high input,
   23px with 2px border and 5px padding above), and the same for
   `type=button` and `type=reset`. A `<button>` with `display: inline-flex`
   or `inline-grid` sits on its first line in Chrome; that is the flex and
   grid baseline, not this rule. The repair now names the `<button>`
   element instead of the role.

New tests, each failing on e24f9d9e and passing with the repair:
`crates/divui/tests/table_cell_contents.rs`
(`a_table_places_a_cell_with_columns_once`,
`a_rows_children_that_are_no_cells_share_one_cell`) and
`crates/divui/tests/button_baseline.rs` (`a_button_sits_on_its_last_line`,
and `a_button_input_sits_on_its_text`, which fails with 5d4bbd86).
Their numbers come from pinned Chromium 147.0.7727.50, recorded offline at
1x and 1.25x on 26 December 2026 (experiment scripts `chrome_table_fixes2.py`,
`chrome_button_baseline.py` and `chrome_submit_baseline.py`, which are not
part of the repository). The table tests use inline blocks of fixed sizes,
not text: on Linux, Div makes 16px and 20px Ahem text 1/64px wider than
Chrome does (112.03125 against 112 for seven glyphs), a text gap of its own
that these tests are not about.

## Not repaired here

- `css_grid/alignment_grid-align-baseline-table-002` (coverage) got worse
  with 49813861 too, but not from an engine fault: the ported page puts the
  second `<caption>` inside the `<tbody>`, in an anonymous row and cell. An
  HTML parser closes the `tbody` there and makes the caption a child of the
  table. Div now lays that misplaced caption out in an anonymous table, as
  CSS asks for that tree. Owner: the WPT porter.
- `css_grid/abspos_grid-abspos-staticpos-justify-self-img-001` (exact on
  `main` at 1x and 2x) is a broken-image page: its image does not load in
  the recording either, so Chrome draws its own broken-image icon. Since
  bedc8b2f (`fix/broken-image`, found by bisection) Div draws its own sign
  there. It stays with the other broken-image pages.
- Three smaller pages, left because no cheap repair showed:
  `css2_floats/crashtests_firefox-bug-1906768` (every element a 66-column
  multicol container, a `marquee` with an `input`; worse at 1x and 1.5x,
  now exact at 2x), `css_overflow/line-clamp_line-clamp-027` (one device
  pixel of the clamped box's height at 1.25x; better at 1.5x) and
  `css_break/rounded-clipped-border-ref` (37 pixels at 2x, while 1.25x and
  1.5x went from 15,803 and 23,736 to 15 and 36).

## Verification

- Subset check against b823d0ee, all four scales: the two table pages are
  exact again, and `multicol-span-all-button-001` and its `-ref` went from
  28 to 5 mismatched pixels at 1.25x (exact at 1x, 1.5x and 2x as before).
  This is a subset check, not a census result.
- Wider subset check against e24f9d9e: all of `css_multicol` and every id
  with `table`, `button`, `caption`, `baseline`, `inline-block` or
  `vertical-align`, 5,688 comparisons in four profiles: 8 rows newly exact,
  4 better, none worse.
- The new tests on Windows and Linux; the table, button, baseline,
  multicolumn, caption, cell and control tests of divui, div-engine,
  div-layout (and its library tests), div-components and div-paint, the
  tests that the editor and markdown merge added (`anonymous_table_rects`,
  `editing_host_focus`, `line_break_rects`, `number_line_height`,
  `padded_line_scroll`, `child_edit_restyle`, `editor_oracle`) and
  `div-canvas` `multi_run_width`.
