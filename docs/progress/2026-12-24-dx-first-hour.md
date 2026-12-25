# DX: the first hour, 24 December 2026

- Windows debug builds overflowed the 1 MiB main-thread stack. Templates, examples and `site/showcase` reserve 8 MiB from `build.rs`; `site/showcase/tests/debug_scene.rs` draws the `app` scene and fails with exit 0xc00000fd without it.
- `div new --template shadcn`: shadcn components, Geist, light and dark, five UI tests (run on Windows: all pass; the debug executable renders).
- `div doctor` checks Linux development packages (not run on Linux), clang against the MSVC library, long paths, stack reserve and disk; `div <command> --help`; `div dev`/`build` rewrite an unedited `.cargo/config.toml` from another system.
- Docs: tutorial (its code ran as written in a generated app), getting started, events, views, styling, selectors, dialog, components.
- Support page: `tools/site/support_matrix.py` (test beside it) from the census and grid coverage runs of commit 0302d842, 10 December; `--table` writes the per-area Markdown table.
- Verify: `cargo test -p div-cli`; `python tools/site/test_support_matrix.py`; `cargo test --manifest-path site/showcase/Cargo.toml --test debug_scene`.
- Gaps: the site and `cli-template` CI job were not run; component fonts are still included from `tests/fidelity/components/assets`; `repeat()` in grid literals is a compile error.
