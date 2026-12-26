# App developer guides — 25 December 2026

- Ten guides and twenty recipes show the exact Rust files compiled by `divui`'s `guides` integration test.
- Windows: `cargo test -p divui --features async,http,testing,dialog --test guides`: 28 passed, with no desktop windows opened.
- Evidence: HTML's form submission and dialog algorithms, CSS Cascade and Media Queries, SVG painting (`currentColor`), and HTML Canvas 2D. App-level values come from the example's own fixtures.
- Dialog open state is read from the HTML `open` attribute: `Element::is_open()` does not report that state for `<dialog>`.
- Native services compile; headless verification does not exercise the system clipboard, file picker, browser or a second native window. Packaging is not run by the Rust test.
- The site check ties MDX references to the test target and rejects an uncompiled example. Site build not run locally.

## Sources

Original work.

- Notes tutorial: Windows `cargo test -p divui --features async,http,testing,dialog,menu --test guides`: 29 passed. The tutorial verifies editing, explicit save and reopening; native menu dispatch and following the setup from an empty folder were not run.
