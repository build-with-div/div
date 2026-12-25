# Rust API documentation — 25 December 2026

- Documented 386 previously undocumented public items and 402 generated style setters. Both `divui` and `div-components` now deny missing public docs.
- Added executable crate-level examples for compiling and mounting a styled component, and for mounting a themed button.
- Windows `doc --no-deps` for both packages with `RUSTDOCFLAGS=-Dwarnings` and the async, HTTP, testing, dialog and menu features passed. Dependencies still emit ordinary compiler warnings.
- With those features, doctests: `divui` 41 passed (8 pre-existing ignored); `div-components` 2 passed.
- `python -X utf8 tools/style/generate_properties.py --check`: 402 schema entries, no drift.
- Scope is comments, examples and lints, not changes to rendering or native operations.

## Sources

Original work.
