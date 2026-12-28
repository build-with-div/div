# 35 pages that were exact before #233

Owner: engine layout (`div-layout`), SVG painting (`div-paint`) and computed
display (`div-engine`). The [comparison for
alpha.1](2026-12-26-final-comparison.md) lists 95 pictures on 35 pages that
equalled Chromium's on `main` before #233 and did not at `a29554cf`. This
record gives the cause of each group, what was repaired and what is left.

## Causes and repairs

1. **A float without height did not shorten the line around it.**
   Pinned Chromium shortens a line when such a float lies inside it, below its
   top and above its bottom, and leaves a line alone that only touches it. A
   box with `overflow: hidden` moves beside it too. CSS 2.2, section 9.5, says
   that a float without height shortens no line; Div follows Chromium.
   Page: `floats-zero-height-wrap-002`. Evidence: `float-lines-v1`.
   A box with `flow-root` that is laid out again beside a float below its top
   got its top margin twice, or lost its bottom margin when it moved down. Such
   a float without height would have brought that to more pages; it starts
   where the first layout did now.
2. **An `svg` with a `viewBox` and no size was 0 wide or 300 wide.** It has a
   ratio and no natural size: it fills the width of its container (CSS 2.2,
   section 10.3.2) and gives no width to a container that shrinks to fit. Div
   did so for blocks alone. Flex rows and columns, grid areas, lines and
   vertical text do too now, a `width` or `height` of zero counts as a size,
   and size containment replaces the natural sizes everywhere.
   Beside other flex items it enters the row with the container's whole width
   and shrinks from there; its limits in the row's direction count only when
   the room is shared.
   Pages: `svg-root-as-flex-item-004` and `-005`,
   `aspect-ratio-intrinsic-size-007-ref`, `svg-intrinsic-size-007.tentative`,
   `nested-flexbox-image-percentage-max-height-computes-as-none`. Evidence: `inline-svg-sizes-v1`,
   1,199 of 1,200 boxes, and `inline-svg-siblings-v1`, 316 of 322.
   The same `svg` was 0 wide, so not there at all, as a float, out of flow
   without both a left and a right inset, and with automatic margins across a
   flex container. It takes the room it has there now. Evidence:
   `inline-svg-places-v1`, 514 of 525 boxes.
   An `img` of such a file with a `flex-basis` was as small as that basis; its
   automatic minimum is the size it has in its container. Out of flow in a
   positioned table cell it made the cell as high as itself, as every image and
   every box with lines did: what floats or is out of flow gives no baseline
   any more. Evidence: `ratio-images-v1`, 52 of 53 trees.
3. **An outer `svg` was clipped in both axes or in none.** `overflow-x` and
   `overflow-y` clip one axis each; with both, `overflow-clip-margin` and the
   rounded corners count, measured from the content box by default;
   `contain: paint` clips both. A pointer hits what is left.
   Pages: `overflow-clip-margin-svg`, `overflow-clip-x-visible-y-svg`,
   `overflow-clip-y-visible-x-svg`, `paint-containment-svg`,
   `rounded-overflow-clip-visible`, `rounded-overflow-visible-clip`.
   Evidence: `svg-viewport-v1`.
4. **`display: contents` inside an `svg`.** It takes the box of a `g`, `use`,
   nested `svg` or `tspan` away, with its transform, place and opacity, and
   computes to `none` on every other SVG element, on an outer `svg` and on
   replaced HTML elements (CSS Display 3, appendix B).
   Page: `display-contents-svg-elements`. Evidence: `display-contents-v1`,
   119 elements, and `svg-viewport-v1`.
5. **A clamp after a line with an annotation under it was a pixel too high**
   where the annotation ended on a whole pixel: the end was rounded down and a
   pixel added, instead of rounded up. Page: `line-clamp-027` at 1.25x. Test:
   `crates/divui/tests/ruby_clamp.rs`.
6. **A comparison page didn't say what its HTML says.** The converted page of
   `intrinsic-ratio-replaced-box-sizing` gave its `img` of an SVG file
   `display: block`, which stood in for sizes from a ratio alone before Div had
   them. The container then lost its baseline. The page's HTML has no such
   rule: the stand-in is gone from the converter (`tools/wpt/port_wpt.py`) and
   from the ten images on nine pages of the main set that had it, and from one
   page of the CSS grid set, `reference_replaced-element-015-ref`.
   A second converted page, `replaced-element-034`, left out that its SVG file
   is 50px wide; Div now uses natural sizes there, so the page says it.

Found on the way: **`marquee` was an inline element.** It is an inline block as
wide as its container that clips. `width: stretch` on an inline block and on
an inline flex container had no effect and has it now. Evidence:
`marquee-box-v1` and `stretch-boxes-v1`, 55 of 57 trees.

## Only Div's sign for a broken image

18 of the 35 pages: `border-radius-content-edge-001`, `block-max-height-004`
and its `-ref`, `flexbox_image-in-fragmented-flexbox-001-crash`,
`display-none-inline-img-ref`, `img-alt-as-multicol-crash`,
`overflow-img-scroll-non-replaced` and its `-ref`, `grid-aspect-ratio-003` to
`-006`, `replaced-element-025`, `contain-intrinsic-size-012`, `-017`, `-020`
and `-027`, and `grid-item-image-percentage-min-height-computes-as-0`.

No picture loads there in Chromium either: the comparison gives neither side a
file for these addresses, or the address is empty or invalid by intention.
Chromium's stored picture shows its own sign. Every pixel that differs lies in
the 16px square of the sign, and Div's sign is its own drawing on purpose
([broken images](2026-12-25-broken-image.md)). They stay as they are.

## Numbers

Of the 95 pictures, 47 on 15 pages are exact again. 46 on 18 pages differ in
the sign alone. Two are left: `crashtests_firefox-bug-1906768` at 1x and
`rounded-clipped-border-ref` at 2x.

Subset checks against the stored pictures (list version 35), not a census:

| Pages | Pictures | Exact before | Exact after | Lost |
| --- | --- | --- | --- | --- |
| Main set: floats, display and overflow whole; elsewhere the pages with an SVG, an image, a float, ruby or `stretch` (1,926) | 7,704 | 7,291 | 7,345 | 0 |
| CSS grid: the pages with a replaced item, a ratio or a float (316) | 1,264 | 1,000 | 1,000 | 0 |

54 pictures became exact. `replaced-element-034` is counted from the second
check: in the first it was lost at all four scales, until its converted page
gave the image's width. The other pages of both sets were not measured.

After the review, merged with the rest of the work at `15d2461d` and compared with
it: 2,165 pages (flexbox and floats whole; elsewhere the pages with a replaced
box, and those with a float or a box out of flow beside a formatting context or
in a table cell) at 1x and 1.5x, 4,330 pictures. 12 became exact, none was lost
and no other one changed. Both sides used list version 35, which the stored
pictures belong to.

## Named gaps

- `crashtests_firefox-bug-1906768` at 1x: `html` and `body` both have `columns:
  66 0px`. The columns are as high as the highest line that can't break, which
  holds an inline block. Div makes them 80px, five lines of text, where
  Chromium makes them a fraction of a pixel lower and four lines fit. The
  same page with a bare inline block 57px high gives columns of 77px in
  Chromium and 13px in Div. Owner: nested column balancing
  (`crates/div-layout/src/multicol`).
- `rounded-clipped-border-ref` at 2x: 37 pixels in the anti-aliased corners
  differ by one level. The cause is not known.
- An `svg` with only a ratio that a flex container stretches to a definite
  size (six boxes, `SIBLING_GAPS` in `crates/divui/tests/inline_svg_oracle.rs`;
  the same before this change): `contain: size` doesn't take its ratio away,
  and a minimum in the cross axis counts instead of the stretched size.
- An `svg` with only a ratio, the same before this change except where noted:
  `width: fit-content`, `min-content`, `max-content` or `stretch` on it;
  percentage paddings in a flex container; stretched in a wrapping row of a
  definite height, where Chromium takes the width and not the line's height;
  a `max-width` in percent above 300px in a column as wide as the page;
  with vertical lines in a horizontal container (other wrong sizes than
  before in some) and out of flow (`PLACE_GAPS` in `inline_svg_oracle.rs`).
- A line of text alone is as wide as the room at its top: a float that begins
  lower in the line, with or without a height, doesn't shorten it. The repair
  above holds for lines with an inline block. The same before this change.
  Owner: line breaking (`crates/div-layout/src/inline/algorithm.rs`).
- A `flow-root` box beside a float: a `width` in percent counts from the room
  beside the float and not from the container, `margin-right` is left out where
  no float is on that side, and a `min-width` that has no room doesn't move the
  box down. The same before this change, for floats with a height.
- A clamp after an annotation is right where the annotation ends on a whole
  pixel. Chromium rounds the ascent and the descent of the annotation, Div
  doesn't: with `-webkit-line-clamp` 11 to 16 of 40 pairs of a font size and a
  line height are up to a pixel higher or lower at each scale, and 15 to 18
  were before. With a bottom padding the block is up to 8 pixels too low in
  height, as before: Div lets the annotation lie in the padding.
- A table cell with a height and nothing in flow has its baseline at its
  bottom (`RATIO_GAPS` in `table_columns_oracle.rs`).
- A box with `overflow: hidden` and an `aspect-ratio` beside a float without
  height moves below it; Chromium makes it narrower, and lower with it. It
  overlapped the float before.
- A block-level grid container with `width: stretch` and edges is wider than
  its container by the edges.
- Outer `svg`: the edges of a clip under a rotation (at most 32 levels) and of
  a rounded clip between device pixels; HTML boxes and SVG roots don't round
  their corners for hits. `PIXEL_GAPS` and `HIT_GAPS` in
  `crates/divui/tests/svg_viewport.rs`.
- `marquee`: its contents stand still, and its attributes style nothing.
- Columns break three lines of inline blocks one by one, not two and one.
- An annotation under a line takes no room from the next line: five lines with
  one are 80px high in Div and 88px in Chromium.
- `display: contents` on a `dialog` computes as in Chromium, but Div reports a
  box for it.

## How to check

```sh
cargo test -p divui --features async,http,testing --test inline_svg_oracle \
  --test svg_viewport --test display_contents --test table_columns_oracle \
  --test ruby_clamp
```

## Sources

- CSS 2.2, sections 9.5 and 10.3.2: <https://www.w3.org/TR/CSS22/>.
- CSS Overflow 3, section 3.2 (`overflow-clip-margin`):
  <https://www.w3.org/TR/css-overflow-3/>.
- CSS Display 3, appendix B: <https://www.w3.org/TR/css-display-3/>.
- CSS Sizing 4, section 6.1 (`stretch`): <https://www.w3.org/TR/css-sizing-4/>.
- HTML Standard, section 15 (`marquee`):
  <https://html.spec.whatwg.org/multipage/rendering.html>.
- Pinned Chrome for Testing 147.0.7727.50 as a black box: the READMEs in
  `tests/fidelity/fixtures/`. No browser source was read.
