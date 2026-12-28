# Div fuzz targets

This isolated `cargo-fuzz` workspace feeds random input to the parts of Div
that read text or files, or that keep state between calls. It is excluded from
the release workspace so `libfuzzer-sys` never enters a Div runtime artifact.

| Target | What it drives |
|---|---|
| `ffi_style_values`, `ffi_calls` | the C interface: raw style values; calls in a random order that keep its contract |
| `tree_mutations`, `dom_layout`, `svg_tree` | the tree: changes on the engine; changes, styles, layout, input and paint on a document, where a kept frame must equal a fresh one; the same for inline SVG, with references that form circles |
| `event_sequences`, `text_editing` | pointer events; fields and editing hosts under keys, input method events and calls |
| `resources`, `image_files`, `svg_files`, `font_files` | registered bytes; PNG, JPEG and GIF files, still and animated; SVG files; font files |
| `animation_sampling` | animation timing |
| `stylesheets`, `selectors`, `css_values`, `colors_and_gradients` | the CSS parsers, then styling a page with what they read |
| `html_elements` | elements, attributes and text from markup, and serialization (Div has no HTML parser; the target reads the markup itself) |
| `svg_path_data` | path data, transforms and the other attribute microsyntaxes, and path geometry |

`targets.txt` lists each target with its longest input, its dictionary and its
seed folders. The bodies of the newer targets are in `src/`; those of the
others are in `fuzz_targets/`.

Install `cargo-fuzz` and select the pinned nightly from the hardening workflow.
Then, from this directory:

```sh
TOOLCHAIN=+nightly-2026-09-01 ./run.sh 60 stylesheets selectors   # or no name, for all
```

Without libFuzzer, on every system and with the stable toolchain, one test
changes the seeds at random. It doesn't see which code an input reaches, so it
finds less:

```sh
DIV_FUZZ_SECONDS=60 DIV_FUZZ_TARGETS="stylesheets selectors" \
  cargo test --lib random_inputs -- --ignored --nocapture
```

A crash is written to `artifacts/<target>/`. Repair the defect, and add the
input, reduced with `cargo fuzz tmin`, to the target's folder in `seeds/`.
`cargo test --lib` replays every seed on the stable toolchain, without
libFuzzer, on every system.

A new target needs a `[[bin]]`, a line in `targets.txt`, seeds, and its name in
`src/lib.rs` and `src/seeds.rs`; the seed test checks that they agree.

The nested `Cargo.lock` pins `libfuzzer-sys` and all transitive dependencies.
Generated corpora and artifacts are local and ignored by Git.
