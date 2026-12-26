# Error messages, 26 December 2026

What a developer reads when something is wrong now says what is wrong, where, and what to write instead.

- **`view!`**: `crates/div-macros/src/view_mistakes.rs` holds the messages for wrong tags, children, attributes and names. Its test table lists each
  mistake with its message and the token it points at.
- **CSS**: `crates/div-style/src/advice.rs` adds the property or value that was meant. A suggested value is one the parser accepted. An error in a
  braced `style!`, `css!` or `stylesheet!` underlines the declaration (`crates/div-macros/src/css_place.rs`); one in a CSS file names its line and column.
- **Components**: a prop the component does not have is named, with the component. A prop name with a dash was a crash of the macro.
- **Run time**: `div::Error` prints its message where `main` returns it, not only the variant. A missing document, feature, display, OpenGL driver or
  font says what to install or call.

Verify: `cargo test -p div-macros -p div-style --lib` and `cargo test -p divui --test compile_messages`. The second gives the files of
`crates/divui/tests/compile_messages/` to `rustc` and compares every error with the `//~ ERROR` comment on its line. Set `DIV_PRINT_MESSAGES` to see them.

Newly refused by `view!`, all accepted without effect or a run-time panic before: `className`, `htmlFor`, `onclick` and the like, an attribute given twice,
an SVG element outside an `<svg>`, a misspelt HTML element name, and the elements `Element::create` refuses.

Gaps: `on:clik` cannot be told from an event of the app's own. CSS that Rust cannot read as tokens (`#12e`, `'Inter'`) fails in the compiler before a macro
runs; the string form reads it. A library that the program links and the system lacks is reported by the system's loader.

## Sources

Original work. The element names are those of the HTML Standard, sections 4 and 16.2.
