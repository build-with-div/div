# SVG text in the document — 25 December 2026

The inline SVG walk hands `text` to `div-paint/src/svg/text.rs`, which collects
styled DOM text from `tspan` and `textPath`, positions and shapes it, then uses
tracked Skia text blobs and the SVG paint servers. Text length can adjust
spacing or stretch the glyphs, and nested span opacity composites as a group. The old SVG text module is
not part of this seam. SVG image documents also retain their text nodes.

`divui --features testing --test inline_svg_text` passed on Windows and Linux.
`inline_svg`, `inline_svg_oracle` and `inline_svg_corpus` passed on Windows.
The text tests use SVG 2 positioning with WPT's bundled Ahem font. The WPT
subset selection `wpt/svg/*text*` returned no matching tests (exit 2); no
text-corpus or chart pixel-parity claim.
Needs census: yes; text now paints where none was drawn before. Text selection,
hits, nested span clipping/filtering, vertical and mixed-direction layout,
and some path placement and raster details need further work.

## Sources

Original work. SVG 2 chapters 8, 11 and 13, and CSS Inline Layout Level 3.
