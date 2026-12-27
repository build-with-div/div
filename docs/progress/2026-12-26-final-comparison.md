# Comparison with Chrome for alpha.1 (26 December 2026)

Whole pages against Chrome for Testing 147.0.7727.50, pixel by pixel, no
tolerance. Above scale 1 Chrome runs at real zoom
([RFC 0010](../alpha/rfcs/0010-real-zoom-oracle.md)). Every page gave a
picture on both sides (0 errors).

| Set | 1x | 1.25x | 1.5x | 2x | Together | `main` at `d9afde67` |
| --- | --- | --- | --- | --- | --- | --- |
| Main set, 5,932 pages | 5,867 | 5,567 | 5,676 | 5,750 | 22,860 of 23,728 | 16,300 |
| CSS grid, 1,051 pages | 929 | 899 | 917 | 926 | 3,671 of 4,204 | 1,492 |

- **Commit:** `a29554cf`. The measured build differs from it in one file and
  one line of the comparison tool: the page list is version 35 instead of 36.
  A stored Chrome picture is found by a key that contains the list, so the new
  list would have meant recording all 23,728 pictures again. No shipped code
  differs.
- **After it** came changes to editing in `contenteditable`, to popup windows
  and to where the font search for one cluster lives. They are not measured.
- **Components at rest** against shadcn/ui, 84 pages at four scales: 251 of
  336 exact at `245909e0` (63, 63, 61 and 64). Open menus and dialogs are not
  in this set.

## Exact on `main` and not here

95 pictures on 35 pages of the main set. Most show Div's own sign for a broken
image (242 px at 1x) or an inline SVG.

| Page | Scale (pixels that differ) |
| --- | --- |
| `css2_floats/crashtests_firefox-bug-1906768` | 1x (3,840 px) |
| `css2_floats/floats-zero-height-wrap-002` | 1x (3,600 px), 1.5x (8,100 px), 2x (10,800 px) |
| `css_backgrounds/border-radius-content-edge-001` | 1x (149 px) |
| `css_break/block-max-height-004` | 1x (80 px), 2x (320 px) |
| `css_break/block-max-height-004-ref` | 1x (80 px), 2x (320 px) |
| `css_break/flexbox_image-in-fragmented-flexbox-001-crash` | 1x (242 px), 2x (963 px) |
| `css_break/rounded-clipped-border-ref` | 2x (37 px) |
| `css_display/display-contents-svg-elements` | 1x (2,528 px), 1.25x (3,960 px), 2x (10,112 px) |
| `css_display/display-none-inline-img-ref` | 1x (242 px), 2x (963 px) |
| `css_flexbox/aspect-ratio-intrinsic-size-007-ref` | 1x (288,800 px), 1.25x (1,201,250 px), 1.5x (3,976,200 px) |
| `css_flexbox/svg-root-as-flex-item-004` | 1x (10,000 px), 1.25x (15,625 px), 1.5x (22,500 px), 2x (40,000 px) |
| `css_flexbox/svg-root-as-flex-item-005` | 1x (10,000 px), 1.25x (15,625 px), 1.5x (22,500 px), 2x (40,000 px) |
| `css_multicol/img-alt-as-multicol-crash` | 1x (242 px), 1.25x (387 px), 2x (963 px) |
| `css_overflow/line-clamp_line-clamp-027` | 1.25x (1,550 px) |
| `css_overflow/overflow-clip-margin-svg` | 1x (2,100 px), 1.5x (4,725 px), 2x (8,400 px) |
| `css_overflow/overflow-clip-x-visible-y-svg` | 1x (5,000 px), 1.25x (7,875 px), 1.5x (11,250 px), 2x (20,000 px) |
| `css_overflow/overflow-clip-y-visible-x-svg` | 1x (5,000 px), 1.25x (7,875 px), 1.5x (11,250 px), 2x (20,000 px) |
| `css_overflow/overflow-img-scroll-non-replaced` | 1x (242 px), 2x (963 px) |
| `css_overflow/overflow-img-scroll-non-replaced-ref` | 1x (242 px), 2x (963 px) |
| `css_overflow/paint-containment-svg` | 1x (10,400 px), 1.25x (16,300 px), 1.5x (23,400 px), 2x (41,600 px) |
| `css_overflow/rounded-overflow-clip-visible` | 1x (10,000 px), 1.25x (15,500 px), 2x (40,000 px) |
| `css_overflow/rounded-overflow-visible-clip` | 1x (10,000 px), 2x (40,000 px) |
| `css_sizing/aspect-ratio_grid-aspect-ratio-003` | 1x (242 px), 2x (963 px) |
| `css_sizing/aspect-ratio_grid-aspect-ratio-004` | 1x (242 px), 2x (963 px) |
| `css_sizing/aspect-ratio_grid-aspect-ratio-005` | 1x (242 px), 2x (963 px) |
| `css_sizing/aspect-ratio_grid-aspect-ratio-006` | 1x (242 px), 2x (963 px) |
| `css_sizing/aspect-ratio_replaced-element-025` | 1x (242 px), 2x (963 px) |
| `css_sizing/contain-intrinsic-size_contain-intrinsic-size-012` | 1x (242 px), 1.25x (387 px), 1.5x (556 px), 2x (963 px) |
| `css_sizing/contain-intrinsic-size_contain-intrinsic-size-017` | 1x (242 px), 1.25x (387 px), 1.5x (556 px), 2x (963 px) |
| `css_sizing/contain-intrinsic-size_contain-intrinsic-size-020` | 1x (242 px), 1.25x (387 px), 1.5x (556 px), 2x (963 px) |
| `css_sizing/contain-intrinsic-size_contain-intrinsic-size-027` | 1x (242 px), 1.25x (387 px), 1.5x (556 px), 2x (963 px) |
| `css_sizing/grid-item-image-percentage-min-height-computes-as-0` | 1x (242 px), 1.25x (387 px), 1.5x (556 px), 2x (963 px) |
| `css_sizing/intrinsic-ratio-replaced-box-sizing` | 1x (7,288 px) |
| `css_sizing/nested-flexbox-image-percentage-max-height-computes-as-none` | 1x (3,600 px), 1.25x (5,625 px), 1.5x (8,100 px), 2x (14,400 px) |
| `css_sizing/svg-intrinsic-size-007.tentative` | 1x (10,000 px), 1.25x (15,625 px), 1.5x (22,500 px), 2x (40,000 px) |
