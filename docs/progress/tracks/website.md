# Website track progress

## 1 January 2027 — Direct links to the tested Skia archives

The [download page](../2027-01-01-registry-assets.md) accepts only the five
matching assets on one Div GitHub release. Pages no longer copies native
binaries. The empty manifest and the coming-soon cover stay in place.

## 1 January 2027 — Rust API and alpha instructions

The [full preview](../2027-01-01-alpha-guides.md) includes the generated
framework, component and macro references. The guides explain the Cargo
installation plan, optional native downloads and current testing status.
The [browser measurements](../2027-01-01-chrome-comparison.md) feed both
the feature page and the per-property tables. The public cover is unchanged.

## 31 December 2026 — Install the CLI with Cargo

The [install page and checks](../2026-12-31-registry-downloads.md) use
`cargo install` for the CLI. Only the five optional Skia archives are
staged for download on div.build. The guide uses registry dependencies.
The site still publishes the cover. No alpha
artifacts or hashes are approved yet.

## 31 December 2026 — Windows and Linux ARM64

The [ARM64 guide checks](../2026-12-31-arm64-guide.md) cover native
Cargo selection, installation, demo archives and XWayland. The Windows
troubleshooting example gives users a processor option for one launch.
Both app builders now compile with that example in the website tests.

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
