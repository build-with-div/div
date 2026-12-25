# Pages that looked worse than on main (25 December 2026)

- **Tables:** new column widths and row heights (CSS Tables 3) in `table_columns.rs` and `table_rows.rs`: lengths, percentages, `calc()`, limits, `<col>`s, spans and both layouts. Percentages don't widen flex and grid containers around a table. 354 captured trees, 2 named gaps.
- **Images:** one with a percentage width or maximum width shrinks with its container; a given width or height ignores the limits of the other. 397 captured trees, 1 named gap.
- **Controls:** which of them a percentage width compresses, and to what: 630 captured trees, no gap. A percentage maximum compresses no control, unlike an image.
- **Flexbox and grid:** containers in the other writing direction add up their items, columns are looked at again when a row decides a width, stretched and shrunk images keep their ratio.
- **Text and forms:** `white-space: pre` in textareas, line breaks before padded inline boxes, no height at font size 0, checkbox and radio lines at 1.5x, native buttons at other display scales.
- **Painting:** gradients with one alpha, border images and their area, images cut by their box.
- **The comparison tool** runs on a thread with a 64 MB stack: a page of 1,300 elements is one function whose frame alone took 9 MB.
- **Left:** `crashtests_firefox-bug-1906768`, the broken image sign (drawn as vectors on purpose), subgrid and baseline pages (grid work), `transform-019`, `svg-with-transform`, `multicol-span-all-block-sibling-003` and `line-clamp-auto-with-ruby-003` at 1.5x (one pixel row).
- **Verify:** `div.py cargo TASK test -p divui --features async,testing --test table_columns_oracle`, `-p div-engine --test worse_than_main`, and `subset.py TASK --base c6e6bdd --test '*' --scale 1 --scale 1.5`.
