# Gap `root-block-size` closed (after S6c, #200), 24 December 2026

The gap named on 16 November in the framework track's record: observing
the document's root gave the viewport's block size, less a horizontal
scrollbar, where Chromium's `<html>` is as tall as its content (border box
100, 85 and 100 against 32, 32 and 512). #200 gave `divui` documents real
`<html>` and `<body>` elements and moved
`the_native_root_matches_chromium_for_the_root_element` to observe
`Document::document_element`. Every 1x size of
`tests/fidelity/fixtures/resize-observer-root-v1/chromium-windows.json`,
the block sizes included, now matches exactly, and the test checks it, so
the gap is closed. `device-scale-edges` (engine-wide) remains.

Only a document over a shared engine (the C API's) still has the viewport
as its root, `body()` and `document_element()`, and so the viewport's
block size. That is gap `c-api-document-root` (fidelity track); the C API
has no `ResizeObserver`.

Changes, records only: RFC 0007 section 3 and the rustdoc of
`ResizeObserver::observe` (`crates/divui/src/resize_observer.rs`), which
still described the native root. The log entries of 16 and 18 November
in `docs/progress/tracks/framework.md` are left as written.

Verification (Windows, MSVC, through the swarm build kit; this branch on
main with #200 to #204 ahead of it, in queue order):

- `cargo test -p divui --features testing --test resize_observer`: 11
  passed, `the_native_root_matches_chromium_for_the_root_element`
  included.
- `cargo doc -p divui --no-deps --features testing` with
  `-D rustdoc::broken_intra_doc_links`: builds; the new link to
  `Document::document_element` resolves.
