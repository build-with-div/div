# Blurred backdrops across raster tiles (26 December 2026)

Branch `fix/backdrop-seams`, on `next`. Subsystem: raster (`div-paint`).

## What an app saw

In a window larger than 512 px, a header, panel or dialog backdrop with `backdrop-filter: blur()` over a list or a
picture had straight jumps at x and y = 255, 509, 763 and so on. They stayed in place while the page scrolled.

## Cause

A large page is rastered in tiles of 256 px. Each tile replayed the whole recording on its own canvas, so the
backdrop of a filter held that tile's pixels only, and a blur near the tile's edge took nothing from beyond it. The
backdrop is all that is painted behind the element (Filter Effects 2, `backdrop-filter`).

## Repair

- The recording now keeps, for each filtered backdrop, where it shows and which pixels it reads (asked of the filter
  itself, so blurs and shadows count and colour filters don't), through transforms, clips, nested recordings and the
  filters of the groups around it.
- A backdrop that one tile holds with all it reads is left to that tile, byte for byte. For any other, one raster
  that holds everything the backdrop reads replaces the tiles' pixels where the backdrop shows, and only there
  (`crates/div-paint/src/backdrop_raster.rs`). This includes a pane that fits a tile but lies over a blurred header
  that doesn't.
- Tiles that such a raster replaces completely are not rastered. Pages with one are rastered in full each frame, as
  every page with a `backdrop-filter` already was.
- Windows of at most 512 px, whose pages are not tiled, are unchanged.

## Tests

- `div-paint` `tests/backdrop_tiles.rs`: a wide header, a tall panel at 1, 1.25, 1.5 and 2, a pane over a header, a
  pane in a blurred group, a transformed pane, frames that follow each other. Inside the backdrop the page equals the
  recording drawn on one canvas; outside it equals the page without it.
- `divui` `native_popups_draw`: a fixed header and a `::backdrop` over a pattern that repeats every 40 px; the result
  must repeat too.
- `divui` `native_popups_draw`, second test: the same for a fixed header over a scrolled page and a sticky header in a
  scrolled panel.
- An element's own `filter` (blur and shadow) is drawn again in each tile; a test shows that it has no seams.
- With the repair switched off, the six backdrop tests and the two `divui` ones fail: the pattern breaks near the first tile
  edge, x = 255.
- Unit tests in `backdrop_raster.rs` for what is left to a tile and what a raster holds.

Windows: `div-paint` (lib and all test targets) and the `div-compositor` lib pass, and so do the raster, damage and
everyday paint tests of `divui` and `div-engine`.

## Left

- No pixel comparison with the recorded pages was run on this branch.
- No Chrome recording has a blurred backdrop over a tile's edge. Inside the replaced area, the edge pixels of rounded
  shapes and a gradient's dither follow the extra raster's origin; Chrome's are not measured there.
- Frames with a filtered backdrop are still rastered in full; no partial raster for them.
- In a check with 300 random pages (nested panes, clips, group filters, scales 1, 1.25 and 1.5), 288 were within 2 of
  255 of the recording drawn on one canvas, against 100 without the repair. The other 12 have a pane rotated by an
  angle, and differ in 2 to 352 pixels. The check is not in the repository.

## Sources

Original work, from Filter Effects 2.
