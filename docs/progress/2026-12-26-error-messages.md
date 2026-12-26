# Error messages, 26 December 2026

What a developer reads when something is wrong now says what is wrong, where, and what to write instead.

- **`view!`**: `crates/div-macros/src/view_mistakes.rs` holds the messages for wrong tags, children, attributes and names. Its test table lists each
  mistake with its message and the token it points at.
- **CSS**: `crates/div-style/src/advice.rs` adds the property or value that was meant. A suggested value is one the parser accepted for that property. An error in a
  braced `style!`, `css!` or `stylesheet!` underlines the declaration (`crates/div-macros/src/css_place.rs`); one in a CSS file names its line and column.
- **Components**: a prop the component does not have is named, with the component. A prop name with a dash was a crash of the macro.
- **Run time**: `div::Error` prints its message where `main` returns it, not only the variant. A missing document, feature, display, OpenGL driver or
  font says what to install or call. A window that falls back to software drawing says so, with the reason, on standard error.

Verify: `cargo test -p div-macros -p div-style --lib` and `cargo test -p divui --test compile_messages`. The second gives the files of
`crates/divui/tests/compile_messages/` to `rustc` and compares every error with the `//~ ERROR` comment on its line. Set `DIV_PRINT_MESSAGES` to see them.

Newly refused by `view!`: `className`, `htmlFor`, `onclick` and the like, and an attribute given twice, which compiled and did not do what they say; an SVG
element inside an HTML element and a name one or two letters from an HTML element's, which became plain inline elements; and the elements
`Element::create` refuses, which panicked when the view was built. An element of an app's own whose name is that near to one of HTML's (`<group>` to
`<hgroup>`) now needs `Element::create`.

Gaps: `on:clik` cannot be told from an event of the app's own. CSS that Rust cannot read as tokens (`#12e`, `'Inter'`) fails in the compiler before a macro
runs; the string form reads it. A library that the program links and the system lacks is reported by the system's loader.

## Sources

Original work. The element names are those of the HTML Standard, sections 4 and 16.2.
