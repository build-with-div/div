# Markdown app and list numbers (25 December 2026)

- **App** (`examples/rust/markdown`): a text on the left, its styled page on the right. Own parser (CommonMark, tables, task lists, strikethrough, bare links, footnotes, alerts), code colours, clickable task boxes and links, scroll sync, toolbar, keys, light and dark, open, save and HTML export.
- **Engine:** `list-style-type` takes `circle`, `square` and the decimal, alpha and roman styles. An `ol` counts with `start`, `reversed` and `value` (HTML, "The li element"). C values 4 to 11.
- **Verify:** `cargo test -p markdown`; `cargo test -p divui --features testing --test list_markers`.
- **Measured:** the exported welcome page in pinned Chrome 147 on Linux and the same page in Div have their text rows at the same heights. Not pixel equal: nearly all text differs, and the cause was not looked into. No fixture was committed.
- **Named gaps:** remote pictures are not loaded; string and other `list-style-type` values; the text of an `inside` number overlaps the item; `tabular-nums` of `::marker`; the browser style preset has no list rules, so an `ol` needs `list-style-type: decimal`; disc, circle and square sizes come from the font size, and Chrome's follow the font's ascent.
- **Clean-up:** a task box click is not an undo step; the scroll sync guesses how the text area wraps; numbering a list costs the square of its length; an attribute change on `ol` or `li` lays the page out again.
- **Needs census:** yes, `list-style-type` values that were dropped now apply.
- **Sources:** Original work.
