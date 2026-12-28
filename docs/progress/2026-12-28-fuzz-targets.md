# Fuzz targets for the parsers and for what keeps state

Owner: hardening (`fuzz/`).

**What there is.** Thirteen new targets beside the five old ones: style sheets, selectors, property values, colors and gradients, elements from markup, path data, SVG files, inline SVG trees, raster images, font files, the DOM with layout and paint, text editing, and C calls in a random order. `fuzz/targets.txt` gives each its longest input, dictionary and seeds, and `fuzz/run.sh` runs them with limits on time and memory. The weekly hardening job runs all of them for 30 seconds each and keeps the inputs that failed. The seeds also run as ordinary tests, and one ignored test changes them at random, both without libFuzzer and on every system.

Three targets paint every page twice, once from what the document keeps between frames and once from nothing, and the two pictures must be the same.

**Found and repaired.** Each has a test in `crates/divui/tests/found_by_fuzzing.rs`.
FOUND

**Evidence.** The tables are compared with `tests/fidelity/fixtures/table-collapsed-columns-v1`, 112 tables recorded in Chrome 147.0.7727.50. NUMBERS

**Gaps.**
GAPS
