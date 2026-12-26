# RFC 0011: Layout in device pixels at scales other than 1

Status: approved by the user on 16 November 2026, sequenced as filler
after Tier 0. Stage 1 is an engine filler from then on. Stage 2 is
scheduled once its size is measured (see Migration). It is outside the
alpha.1 critical path: alpha.1 needs only the published real-zoom baseline
with no regressions. Owner: the engine track. Consumers:
the framework track (every geometry value `divui` reads from the engine),
the components track, the canvas and SVG tracks, the fidelity track and the
samples.

**Amended 24 December 2026: the root zoom is chosen, and it comes first.**
The section [Decision and new order](#decision-and-new-order-24-december-2026)
replaces the stage order and the decision point below. The measurements and
the model in Proposal still hold.

Context: RFC 0010 moved every oracle at a scale other than 1 to real zoom
(`--force-device-scale-factor`), on the user's decision of 16 November
2026 ("Switch to real zoom"). This RFC is the engine work that closes the
difference that switch exposed.

## Problem

At a device scale other than 1, Chromium implements the scale as zoom
(zoom for DSF). The scale multiplies every computed length, so layout and
paint work in device pixels. It then divides geometry by the zoom where
script reads it. Div lays out in CSS px with `LayoutUnit` at 1/64 CSS px.
It snaps paint in CSS px and replays the recorded paint under a scale
transform. A few device-aware exceptions exist, such as fragmentainer clips
(`RasterSnapping`) and native scrollbar frames.

The two models give the same frames under CDP emulation. They differ under
real zoom.

**The census at real zoom.** The first real-zoom census is in
`archive/docs/progress/evidence/real-zoom-baseline-2026-11-16/` in
build-with-div/div-fidelity-data at
[c82502d](https://github.com/build-with-div/div-fidelity-data/tree/c82502def3b921d2d46a6b2b4b2ca60ebaa6f843/archive/docs/progress/evidence/real-zoom-baseline-2026-11-16).
Div's frames are byte-identical between the two runs, so every change is
the oracle.

| Profile | Exact, emulated oracle | Exact, real zoom |
| --- | --- | --- |
| 1x | 5,888 | 5,888 |
| 2x | 5,767 | 5,153 |
| 1.25x | 5,344 | 2,183 |
| 1.5x | 5,540 | 3,063 |
| All of 23,728 | 22,539 | 16,287 |

CSS Grid coverage fell from 2,227 to 1,459 exact.

**What the new differences are.** Of the census rows that were exact under
emulation, 6,277 differ at real zoom. A classifier read each row's Div and
Chromium frames and sorted every differing pixel two ways:
- **Geometry or edge.** A pixel is geometry when its 3×3 neighbourhood is
  one colour in both frames. Otherwise it is an edge pixel.
- **Which engine blends.** At each edge pixel, the classifier checks which
  frame paints an endpoint colour and which paints an anti-aliased one.

The script, the per-row results and the sample crops are in
`archive/docs/progress/evidence/rfc-0011-real-zoom-classes-2026-11-16/`
in build-with-div/div-fidelity-data at
[ae10ca8](https://github.com/build-with-div/div-fidelity-data/tree/ae10ca8c52e117394d3760ed5ef7f84638b2a409/archive/docs/progress/evidence/rfc-0011-real-zoom-classes-2026-11-16).

| Profile | Edge only | Some geometry | Div blends where Chromium is crisp |
| --- | --- | --- | --- |
| 1.25x | 2,938 | 233 | 2,765 |
| 1.5x | 2,165 | 322 | 1,642 |
| 2x | 529 | 90 | 21 |
| Census total | 5,632 (90%) | 645 (10%) | 4,428 |
| CSS Grid coverage (771 rows) | 654 (85%) | 117 (15%) | 532 |

- **Edge-only rows.** These differ only within about one device pixel of an
  edge. Device-pixel snapping would give this, and so would a layout or
  glyph change smaller than a device pixel.
- **Rows with geometry pixels.** An area moved or changed size by more than
  a device pixel. Snapping cannot do that; lengths resolved in device
  pixels can. So **paint snapping explains at most 90% of the rows (5,632),
  and at least 10% (645) need layout or text in device pixels.**

The samples show all three mechanisms:

1. **Snapping position.** At 1.25x, a box edge falls at a fractional
   device position. Chromium paints it crisp on a device pixel; Div blends
   it. Example: `css/CSS2/floats/crashtests/float-rewind-parallel-flow-2-crash`.
2. **Snapping granularity.** At 2x both engines are crisp, but edges are
   one device pixel (0.5 CSS px) apart. Div snaps to CSS pixels, which at
   2x is every other device pixel. Example: `floats-wrap-bfc-outside-001`.
3. **Lengths in device pixels.** In the same crash test at 2x, a border
   line is 3 device px in Chromium and 6 in Div. The border is `medium`
   under two nested `zoom: 0.1`, so 0.03 CSS px. Chromium raises it to one
   device pixel. Div raises it to one CSS pixel, two device pixels.

**Other measurements agree.**
- **ResizeObserver.** The framework track's root fixture
  (`tests/fidelity/fixtures/resize-observer-root-v1/chromium-windows.json`,
  #57) records Chromium at 1.25x:
  - a 1px border is 0.8 CSS px, so the border box is 31.59375 tall, not 32;
  - the scrollbar is 15.2 CSS px (19 device px), so the scroll case is
    184.796875 wide, not 185.
- **Scroll metrics.** The framework track's real-zoom recapture of
  `scroll_metrics.c` (build-with-div/div#66) found 25 values that differ
  at 1.25x and 1.5x. It pins them as named gaps:
  - `device-scale-border-width`: borders floored to whole device pixels,
    `ConvertBorderWidth` above;
  - `device-scale-scrollbar-thickness`: the scrollbar is round(15 × scale)
    device px, so a `clientWidth` is 85, not 86;
  - `device-scale-scroll-offset`: scroll offsets snap to device pixels.
    For example, a 50px scroll ends at 150.4 at 1.25x, which the wheel
    work (build-with-div/div#63) also pins.
  Stage 2 is expected to close all three, and the tests pinning them
  change with it.
- **Web fonts.** In the real-zoom recapture of the web-font fixtures
  (build-with-div/div#62), 11 of 14 non-exact rows have identical glyph
  rasters, and the baseline is one device pixel off. Blink rounds
  baselines in device pixels.

**Why the CSS-px model cannot get there.** Div's `LayoutUnit` is 1/64 CSS
px. At 1.25x, one device pixel is 0.8 CSS px, or 51.2 units, so a
device-pixel length is not representable. Blink's lengths are whole
1/64-device-pixel units. The rounding Chromium applies (borders, scrollbar
thickness, snapped sizes, baselines) happens in a space Div does not lay
out in. Patching each case with a device-scale branch would add code Blink
does not have, and would still round in the wrong unit.

Blink's rules, read in BSD-licensed sources at 147 (headers checked
first):
- `ConvertBorderWidth` (`core/css/resolver/style_builder_converter.cc`):
  a width in (0, 1) becomes 1; anything larger is floored. Both happen
  after zoom, so the result is whole device pixels.
- `ConvertOutlineOffset`: the same rule.
- `SnapSizeToPixel` (`platform/geometry/layout_unit.h`) and
  `ToPixelSnappedRect` (`core/layout/geometry/physical_rect.h`): these
  snap in whatever space the `LayoutUnit`s are in. Under zoom for DSF,
  that is device pixels.

## Proposal

**Adopt Blink's model: the device scale is a zoom.** Layout and paint run
in device pixels, and the engine's public geometry stays in CSS px.

- **Style.**
  - Implement CSS `zoom`: the effective zoom is inherited and multiplied,
    and computed absolute lengths are multiplied by it.
  - Each property follows Blink's rounding: border widths and outline
    offsets in whole pixels at least 1, and font size zoomed.
  - The document's root effective zoom is the device scale. Div has no
    `zoom` today: `css/css-viewport/zoom` and tests such as the crash test
    above use it.
- **Layout** is unchanged code. It runs on zoomed styles, so its
  `LayoutUnit`s are 1/64 device px. Native scrollbar thickness comes from
  the scrollbar metrics at the scale: 19 device px at 1.25x.
- **Paint.**
  - The existing Blink-shaped snapping (`SnapSizeToPixel`,
    `pixel_snapped_rect` and the border contour snapping) now snaps device
    pixels.
  - Recorded paint replays at scale 1.
  - The device-scale special cases (`RasterSnapping`,
    `snapped_native_scrollbar_frame`, `native_following_inline_origin`)
    are removed where the general path covers them. Each removal is
    checked against the census.
- **Text.** Fonts are shaped at the zoomed size, and line boxes and
  baselines are rounded in device pixels. This should close the #62 rows
  and the Inter 400 line-box item. That item stays clean-room: Blink's
  `font_description` sources are not read.
- **API boundary.** Everything the engine exposes in CSS px is divided by
  the effective zoom: client, offset and scroll geometry, bounding and
  client rects, ResizeObserver boxes, hit-test and event coordinates, and
  `divui` layout reads. Inputs (pointer positions, scroll offsets and
  deltas) are multiplied by it, as in Blink. `devicePixelRatio` and
  ResizeObserver's `device-pixel-content-box` keep their device values.
  The framework track sees no API change: values it reads at scale 1 are
  unchanged, and values at other scales become Chromium's.
- **Replaced content.**
  - An image's natural size is in CSS px: a density-1 image's pixels, or
    its `srcset` density. It is multiplied by the effective zoom, as Blink
    does for replaced elements, so the intrinsic size is in device px.
  - `object-fit` and `object-position` resolve in the zoomed content box.
  - The decoded image is drawn once into its device-pixel destination
    rectangle, so `image-rendering` chooses the filter for that single
    resample. No second scale follows.
  - SVG images and the `<svg>` root rasterize at their device size.
- **Canvas.**
  - A canvas bitmap's size is its `width` and `height`. Apps that want
    sharp output, and the canvas track's own sizing, multiply them by
    `devicePixelRatio`.
  - The bitmap is drawn once, into the canvas's device-pixel content box,
    as a replaced image. With paint replayed at scale 1, nothing applies
    the device scale a second time. A bitmap sized by DPR maps one to one
    onto device pixels.
  - Canvas drawing commands stay in bitmap pixels and are not zoomed.
- **Scale changes at run time.** A window can move between monitors with
  different scales. That changes the root zoom, so every computed length
  changes, which means a full restyle, relayout and repaint, as in
  Chromium. Two later designs must key their caches on the effective zoom,
  so a cached box or raster from another scale is never reused:
  - the per-box layout cost and shaping cache (0.6);
  - damage tracking and partial raster (0.7).
- **Layout range.** With `LayoutUnit` at 1/64 device px, the largest layout
  extent in CSS px shrinks by the scale: by half at 2x. Blink has the same
  limit under zoom for DSF. It is accepted.
- **Scale 1.** The root zoom is 1, so no length, rounding or frame changes.
  The 1x census must stay byte-identical, except for tests that use the
  CSS `zoom` property in stage 1.

**Considered and not chosen: snapping paint in device pixels while layout
stays in CSS px.**
- Paint would scale each position to device space, then snap. That is
  cheaper, and it could reach at most the 5,632 edge-only census rows;
  4,428 is a closer estimate, the rows where Div blends and Chromium is
  crisp.
- It cannot reach the 645 rows that need device-pixel lengths.
- Its code would become dead once layout moves to device pixels.
- It is the fallback if stage 2's measured size (Migration, step 3) favors it.

## Stages and their expected rows

| Stage | Change | Census rows it targets (of the 6,277) | Measured by |
| --- | --- | --- | --- |
| 1 | CSS `zoom` in style, per-property rounding after zoom. No device scale change | None at 1.25x, 1.5x or 2x. At 1x, census and coverage rows that use `zoom` | the 1x census, `css/css-viewport/zoom` tests |
| 2 | Device scale as root zoom: layout and paint in device px, replay at scale 1, the API boundary | The 5,632 edge-only rows (snapping comes with the change) and the part of the 645 that are lengths: borders, outline offsets, scrollbars, scroll offsets, `LayoutUnit` rounding | the full census and coverage at the real-zoom oracle, against the c82502d baseline |
| 3 | Text in device px: shaping at the zoomed size, rounded line metrics | What stage 2 leaves among the text rows, #62's 11 baseline rows, the Inter 400 line-box item | the census, the #62 web-font fixtures |

The split of the 645 rows between stages 2 and 3 is not measured yet.
Stage 2's census measures it.

## Affected tracks

- **Framework.** No API change. Its fixtures at scales other than 1 move
  from Div's current values to Chromium's. Stage 2 is expected to close the
  named gaps the framework pins, and it updates their tests:
  - ResizeObserver's `device-scale-edges` (#57);
  - `device-scale-border-width`, `device-scale-scrollbar-thickness` and
    `device-scale-scroll-offset` (#63, #66).
- **Components.**
  - No API change.
  - Its real-zoom reference evidence is re-measured after stages 2 and 3.
- **Canvas and SVG tracks.** Paint replays at scale 1 inside a zoomed
  layout. A canvas bitmap is drawn once into its device-pixel box, as
  Proposal, Canvas describes, and SVG gets a zoomed root transform. Both
  tracks review the stage 2 design before it is implemented. Each track's
  oracles at scales other than 1 are rerun after stage 2.
- **Fidelity track.** None: the oracle is already real zoom. Census
  receipts follow RFC 0010.
- **Samples.** None beyond re-measuring.

## Migration

1. **This RFC, docs only.** Its measurements are already in the data
   repository (commit ae10ca8); the next `fidelity-data.lock` bump pins
   them. The parked 205-row
   layout-at-DSF experiment (emulated oracle) stays closed; this RFC
   replaces it.
2. **Stage 1**, one engine PR: CSS `zoom`, with its WPT tests, the 1x
   census and coverage. D4 is measured against the real-zoom baseline.
3. **Decision point before stage 2.** After stage 1 lands, the engine
   track measures stage 2's size and reports it before starting: the crates
   and call sites that cross the API boundary, and those whose device-scale
   special cases it removes. With those numbers, the user chooses the root
   zoom or the paint-only fallback.
4. **Stage 2**, one engine PR, or two if the API boundary splits cleanly
   from layout:
   - the full census and coverage at all four profiles, under the census
     lock;
   - every row lost at any scale is reported and fixed before merge (D4);
   - the 1x frames are byte-identical apart from stage 1's rows.
5. **Stage 3**, one engine PR for text.

Every comparison stays exact; no tolerance is added. `main` stays green
because each stage is a complete model change measured by the full census.
No stage needs a feature flag or a second code path.

## Decision and new order, 24 December 2026

**Decision.** The device scale is the document's root zoom. The paint-only
fallback is not built. Migration's step 3 asked for stage 2's size first. A
design pass measured it:

- The boundary between CSS pixels and device pixels is the engine crate's
  public functions, about 40 call sites in 20 files. `divui`, the C API and
  the platform crates need no change.
- About 120 places in the painter branch on the device scale. With the
  recording at scale 1 they all take their scale-1 path, so none has to
  change for the zoom to work. They can be deleted afterwards, area by area.

**What changed in the order.** Stage 1 was per-element CSS `zoom`. The root
zoom does not need it: only the document has a zoom, so no property has to
inherit one. Text is not a later stage either. Once font sizes are zoomed,
shaping, line boxes and baselines are in device pixels with no further work.
So stages 2 and 3 are one step, and it goes first.

**The model as built.**

- A node holds its used style, whose lengths are multiplied by the root zoom
  (`ComputedStyle::zoomed`, the only place that multiplies them). The
  computed style in CSS pixels is kept beside it when the zoom is not 1. The
  cascade, inheritance, animations and public style reads use that one.
- A border, outline or column-rule width follows CSS Values 4, "snap a
  length as a border width": whole device pixels, rounded down, at least one.
- Layout, hit testing and paint read the used style in a viewport of device
  pixels, and paint is replayed at scale 1.
- Sizes no style holds are multiplied where they are read: an image's natural
  size, the default 300 by 150 object, a native control's own parts. A
  scrollbar is 15 or 10 CSS pixels times the zoom, rounded.
- Scroll offsets are whole device pixels.
- The raster configuration carries the display's scale, because hinting and
  optical sizing depend on it and not only on the font's size.
- At a zoom of 1 nothing is multiplied and no second style is kept.

**What follows.** Each item is a pull request of its own, and they can run in
parallel:

| Item | Change |
| --- | --- |
| A | Delete the scale special cases for scrolling, clips, columns and tables |
| B | Delete them for backgrounds, borders, shadows and outlines |
| C | Delete them for images |
| D | Delete them for text and glyph rasters |
| E | Native controls and scrollbars, from new real-zoom captures |
| F | Keep fractional authored border and outline widths until the zoom |
| G | Recapture the oracles that still use emulated scales (RFC 0010) |
| H | Per-element CSS `zoom`, the former stage 1 |
| I | SVG and canvas elements under the zoom |

The scale parameters in the painter go last, once A to E are in. Every row
lost at any scale is still reported and fixed before the merge (D4), and the
1x frames stay byte-identical.
