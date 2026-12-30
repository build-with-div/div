# Website

## 30 December 2026 — Native UI for Rust

The [landing page](../../../site/src/pages/index.astro) now leads with native
Rust and relates familiar HTML and CSS to the existing code, component gallery
and Chrome comparison. The [capability list](../../../site/src/data/home.mjs)
describes native rendering and the C ABI. The layout and examples are unchanged.

On Windows, from `site/`, `npm test` passed 26 tests, `npm run check-assets`
and `npm run check-reference` passed, and `npm run build` built 77 pages.
The local Chrome preview had no page overflow at 13 widths from 320 to 1440
pixels. Both themes, the command button with a test clipboard, and the
comparison slider worked. These checks measure neither rendering parity nor
standards coverage.
