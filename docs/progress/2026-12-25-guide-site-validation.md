# Guide site and recipe validation — 25 December 2026

- Quoted guide titles and restored the property reference's frontmatter and imports. Parsed 25 guide/reference page headers with the installed YAML parser. Full Astro build not run.
- Packaging now shows a standalone Rust entry point. The headless test checks the declared application ID and mounts its root without launching a window.
- The clipboard recipe runs against the private headless clipboard. The snapshot recipe compares a frame against a spec-derived 8×8 opaque sRGB swatch, not against a second Div frame.
- Windows: `cargo test -p divui --features async,http,testing,dialog,menu --test guides`: 30 passed. The site/source check found 32 shared files. Strict rustdoc passed with default features for both crates.

## Sources

Original work. Snapshot swatch: CSS Color 4, RGB hex notation; CSS Backgrounds and Borders 3, background painting area.
