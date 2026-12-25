# backdrop-pixels-v1

The colour pinned Chromium draws for a modal dialog's `::backdrop` over a plain
page, read at (150, 150) of a 200x200 page: the default backdrop, and a
half-transparent blue one. `crates/divui/tests/top_layer_paint.rs` and
`crates/divui/tests/backdrop_stylesheet.rs` compare with it.

Recorded by `tools/qualification/capture_backdrop_pixels_oracle.py` with the
pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
`0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
scale 1, in a loopback-only network namespace. The script takes two runs and
fails if they differ.
