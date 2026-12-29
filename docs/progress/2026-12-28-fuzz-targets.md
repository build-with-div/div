# Fuzz targets for the parsers and for what keeps state

Owner: hardening (`fuzz/`).

**What there is.** Thirteen new targets beside the five old ones: style sheets, selectors, property values, colors and gradients, elements from markup, path data, SVG files, inline SVG trees, raster images, font files, the DOM with layout and paint, text editing, and C calls in a random order. `fuzz/targets.txt` gives each its longest input, dictionary and seeds, and `fuzz/run.sh` runs them with limits on time and memory. The weekly hardening job runs all of them for 30 seconds each and keeps the inputs that failed. The seeds also run as ordinary tests, and one ignored test changes them at random, both without libFuzzer and on every system.

Three targets paint every page twice, once from what the document keeps between frames and once from nothing, and the two pictures must be the same.

**Found and repaired.** The first three have tests in `crates/divui/tests/found_by_fuzzing.rs`, the others the test named with them.

- A blend mode beside a group with anonymous boxes panicked in paint.
- Collapsed tables with more columns than cells panicked or lost their borders (`table_columns_oracle`).
- A debug check for animated styles failed for elements outside the document.
- An element moved by `append_child` or `insert_before` during a transition kept the value of that frame, and `move_before` ended its effects (`moved_effects_oracle`).
- `stylesheet!` and the strict reader accepted a stray `;` between rules, a string broken off at its line's end and an unclosed bracket before a `{`, all of which make a browser drop a rule (`sheet_semicolons_oracle`).
- `outer_html` showed typed values, passwords among them, instead of the authored attributes, and a range's first `value` could lie beyond its limits (`crates/div-engine/tests/outer_html_controls.rs`). Where the value is the attribute (hidden, image, button, checkbox and radio inputs, buttons, progress bars and meters), the markup shows what an app set.

**Evidence.** The tables are compared with `tests/fidelity/fixtures/table-collapsed-columns-v1`, 112 tables recorded in Chrome 147.0.7727.50. `sheet-semicolons-v1` has 25 sheets and `moved-effects-v1` 12 moves from the same Chrome. On Windows all 18 targets ran with coverage feedback; after the last repair nine of them ran for 200 seconds each (1,867 to 327,578 inputs) without a failure. After the review, on 29 December, seven targets (values, the DOM, C calls, markup, style sheets, SVG trees, text editing) ran on random changes of their seeds for 75 seconds each on Windows, 2,805 to 41,438 inputs, without a failure; this run has no coverage feedback. On Linux the seeds replay without a failure.

**Gaps.**

- No run under AddressSanitizer yet: the first one is the hardening job's.
- Div has no HTML parser, so the target for markup reads it itself and builds the elements.
- 18 cases of `table-collapsed-columns-v1` differ from Chrome and are named in its test.
- `Element::attribute` and attribute selectors still see the live `value` of a control.
- The five old targets have no seeds and no replay as ordinary tests.
