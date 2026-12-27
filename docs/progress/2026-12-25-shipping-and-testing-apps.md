# Shipping and testing apps, 25 December 2026

- `div build` writes `THIRD-PARTY-NOTICES.txt` into the `dist` folder: the packages Cargo compiled for this build (normal dependencies only), the static libraries found in Skia's build, and the Rust standard library, each with the licence texts found on the building machine. Same texts are written once. A missing text is a warning and is named in the file; a Skia library without an entry in `notices.rs` is an error.
- `TestApp`: `by_role`, `find_role`, `find_by_role`, `all_by_role`, `by_label`, `find_label`, `find_by_label` over the accessibility tree; `scale`; `answer_file_dialog`, `cancel_file_dialog`, `take_file_dialogs`. While a thread has a `HeadlessApp` no native file dialog opens.
- Fix: `<input type="file">` with the `dialog` feature dropped the task that waits for the system's dialog, so a choice never reached the page (`file_chooser.rs`; `test_app_dialogs.rs` fails without it).
- `div-components` builds from its own copies of the fonts and carries the licences of what it bundles; `assets_manifest.rs` compares them with the originals.
- `tools/ffi/divui.h.in` has the two legacy box displays that `include/divui.h` and `value.rs` already had, so the generator writes the header as it is.
- Evidence: roles and names against `accessibility-tree-v1`, scales against `device-pixel-boxes-v1` (Chromium 147.0.7727.50).
- Verify: `cargo test -p div-cli`; `cargo test -p divui --features async,http,testing,dialog --test test_app_queries --test test_app_scale --test test_app_dialogs --test guides`; `cargo test -p div-components --test assets_manifest`; `tools/framework/check_cli_template.py`.
- Gaps: a prebuilt Skia without its sources has no texts for its libraries (warning); a role query finds no `generic` as Chromium counts them; the `summary` of `details_more` differs, as in `accessibility_tree_oracle.rs`; a click on an element without size does nothing in a test.
