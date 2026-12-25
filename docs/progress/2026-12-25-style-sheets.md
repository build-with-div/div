# Style sheets: conditions, layers, `@property` and run-time sheets (25 December 2026)

- Works in `stylesheet!` and at run time, also nested in style rules: `@media`, `@supports`, `@container` (size and `style()` queries), `@layer` with sublayers, dotted and anonymous layers and layers under `@media`; and `@property`.
- New at run time: `StyleSheet::from_css(text)` reads a sheet as a browser does and returns a `DropReport`; `StyleSheet::parse(text)` refuses a sheet with anything wrong. At build time `stylesheet!(browser, name, "file.css")` does the former and lists what it left out in `name::DROPPED`. An item says whether it is a mistake or CSS that Div lacks.
- New selectors: `:nth-last-child()`, `:nth-of-type()`, `:nth-last-of-type()`, `:first-of-type`, `:last-of-type`, `:only-of-type`, `:link`, `:any-link`, `:visited`, `:scope`, `:lang()`, `:valid`, `:invalid`, `:optional`.
- How `@container` works: before styles are final, an update lays the document out, asks each container again and restyles below those whose answers changed (`crates/div-engine/src/container_queries.rs`). Documents without `@container` do none of this.
- Evidence: CSS Conditional 3 to 5, CSS Cascade 5 section 6.4, CSS Properties and Values API 1, CSS Syntax 3 sections 5 and 9, Selectors 4, and HTML for validity. No Chrome capture was made for this work.
- Verify: `cargo test -p divui --test style_sheets`, `-p div-style --features constructor-tokens --lib`, `-p div-engine --test rule_cascade --test form_state_pseudo_classes`.
- Rule: a property that Div parses counts as supported in `@supports`, also where a gap is named for it.
- Named gaps: `@import`, `@scope`, `@starting-style`, `@namespace` and the other at-rules are reported as not supported; `cqw` and the other container units; `scroll-state()` queries; a run-time sheet can't load `@font-face` files by `url()`; transitions of registered properties; a cycle between `font-size` and a registered length is not detected; `:dir()`, `:target`, `:default`, `:in-range`, `:user-invalid` and more.
- Clean-up: a layout-dirty frame of a document with size queries lays out one extra time; each container's box is searched from the root.
- Sources: Original work.
