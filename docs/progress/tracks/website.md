# Website

## 30 December 2026 — Demo apps

The [gallery](../../../site/src/pages/demos.astro) shows eleven apps, links
to their Rust projects and lists seventeen smaller examples. The landing page
features the dashboard and Markdown editor. The [capture and test record](../2026-12-30-demo-gallery.md)
describes the assets, Windows and Linux runs and browser checks.

## 30 December 2026 — Inline highlights

The [hero copy](../../../site/src/pages/index.astro) wraps between words.
The [highlight styles](../../../site/src/styles/home.css) paint the sweep
and measurement line as one inline background across line breaks.

On Windows, `npm test` in `site/` passed 26 tests and `npm run build` built 77
pages. Chrome showed no horizontal overflow at 13 widths from 320 to 1440
pixels. At 1024 pixels both phrases spanned two lines. At 1440 pixels the
highlight positions stayed fixed throughout the animation. Reduced motion
and forced colors disabled the animation. Other browsers were not tested.

## 30 December 2026 — Highlight the two supporting claims

The [hero](../../../site/src/pages/index.astro) uses the [same animation](../../../site/src/styles/home.css)
for “native”, the Chromium goal and the absence of a webview and JavaScript
runtime. The three highlights start in reading order.

On Windows, `npm test` in `site/` passed 26 tests and `npm run build` built
77 pages. Both highlighted phrases fit on one line each at 13 widths from
320 to 1440 pixels in Chrome. Reduced motion and forced colors disabled the
animations in Chrome. Other browsers were not tested.

## 30 December 2026 — Chromium rendering goal

The [hero paragraph](../../../site/src/pages/index.astro) connects Div’s
goal of matching Chromium pixel for pixel to reusing layouts and CSS.
On Windows, `npm test` in `site/` passed 26 tests and `npm run build` built 77
pages. Chrome showed no page overflow at 13 widths from 320 to 1440 pixels.
This copy change adds no new rendering measurements.

## 30 December 2026 — Highlight “native” in the headline

The [headline](../../../site/src/pages/index.astro) and
[home page styles](../../../site/src/styles/home.css) highlight “native” and
draw a dimension line beneath it once on load. Reduced motion shows the
finished highlight immediately. Forced colors use a plain underline.

On Windows, `npm test` in `site/` passed 26 tests and `npm run build` built
77 pages. In Chrome the heading kept its accessible name, the word stayed in
place throughout the sweep, and 13 widths from 320 to 1440 pixels showed no
page overflow. Chrome’s reduced motion and forced colors emulations both
disabled the effect’s animation. Other browsers were not tested.

## 30 December 2026 — Native HTML and CSS in Rust

The [landing page](../../../site/src/pages/index.astro) pairs “HTML and CSS
have never been so native.” with a description of Div as a native desktop UI
framework written in Rust. It connects the syntax to the code, component gallery
and Chrome comparison. The [capability list](../../../site/src/data/home.mjs)
describes native rendering and the C ABI. The layout and examples are unchanged.

On Windows, from `site/`, `npm test` passed 26 tests, `npm run check-assets`
and `npm run check-reference` passed, and `npm run build` built 77 pages.
The local Chrome preview had no page overflow at 13 widths from 320 to 1440
pixels. Both themes, the command button with a test clipboard, and the
comparison slider worked. These checks measure neither rendering parity nor
standards coverage.
