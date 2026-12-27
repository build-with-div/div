# Markdown app (25 December 2026)

- **App** (`examples/rust/markdown`): a text on the left, its styled page on the right. Own parser (CommonMark, tables, task lists, strikethrough, bare links, footnotes, alerts), code colours, clickable task boxes and links, scroll sync, toolbar, keys, light and dark, open, save and HTML export.
- **Lists:** the numbers and marks come from the list markers already on `next`; this makes a changed `start`, `reversed` or `value` show, with the test `crates/divui/tests/list_markers.rs`.
- **Verify:** `cargo test -p markdown`; `cargo test -p divui --features testing --test list_markers`.
- **Measured before the merge with those markers:** the exported welcome page in pinned Chrome 147 on Linux and the same page in Div have their text rows at the same heights. Not pixel equal: nearly all text differs, and the cause was not looked into. No fixture was committed.
- **Named gaps:** remote pictures are not loaded.
- **Clean-up:** a task box click is not an undo step; the scroll sync guesses how the text area wraps.
- **Needs census:** no. The engine change only marks a document for layout when an attribute of an `ol` or `li` changes.
- **Sources:** Original work. The style sheets (`markdown.css`, `app.css`) were given their own colours and spacing on 25 December, replacing values that matched a public Markdown style.
