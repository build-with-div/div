# Website track progress

## 30 December 2026 — Native desktop UI and demo apps

The [landing page](../../../site/src/pages/index.astro) introduces Div as a
native Rust framework and describes matching Chromium as a rendering goal.
The [inline highlights](../../../site/src/styles/home.css) follow line breaks.
The [gallery](../../../site/src/pages/demos.astro) shows eleven apps and
links to their Rust projects and seventeen smaller examples. The dashboard
and Markdown editor also appear on the landing page.

On Windows, from `site/`, `npm test` passed 28 tests, `npm run check-assets`
and `npm run check-reference` passed, `node scripts/check-guide-examples.mjs`
checked 42 examples and `npm run build` built 78 pages. Local Chrome checks
covered the highlights, gallery controls, keyboard dismissal, reduced motion
and responsive layout. The [capture and test record](../2026-12-30-demo-gallery.md)
describes the assets, Windows and Linux runs and remaining limits. These
checks do not measure rendering parity or standards coverage.
