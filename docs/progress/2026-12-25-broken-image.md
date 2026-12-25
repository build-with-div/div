# 2026-12-25 — Div's broken-image sign

The fallback's existing 16×16 CSS px slot, placement, host border, clipping and alt text are unchanged. The artwork is a charcoal frame with a mountain line and a diagonal break on a pale inset, drawn as vectors and snapped to the device grid for axis-aligned painting. Both fallback paths use it. Canvas does not draw this sign for an unusable image source.

## Evidence and named gaps

- The pinned Chromium 147 Linux image oracle hides just the sign in place before capturing. The captures were byte-identical across two runs. Capture input SHA-256: `capture_image_element_oracle.py` `085ab95a89199c046ad5c25a040893f6678612b187fd1e201ec24686c67c2db1`; `capture_offset_metrics_oracle.py` `32a4c132e1eb44c775810f37c3022ff8ad6eaa09bcdbe149704f0942f6e1aa22`; Ahem `b719ecb31c5b21fc573c03f6421c74ac63c271a5a3ff841e34f9705fb94b8448`. The loading image is byte-identical to the existing reference.
- **own drawing of the broken image sign** — Against the sign-hidden reference at 1×, the exact in-slot pixel differences are broken **9,854**, empty **8,342**, absent **5,654**, loading **0**. These are not counts against Chrome's artwork. No pixel outside the recorded slots is exempt except the existing rounded-edge gap: 12 exact RGB pairs and locations in each of absent/loading.

## WPT pages for the next census

Static inventory from the ported test builders (no pixel census run). These pages exercise a failed or absent source with a fallback sign:

- `wpt/css_break/block-max-height-004` and `wpt/css_break/block-max-height-004-ref` (empty `src`)
- `wpt/css_break/flexbox_image-in-fragmented-flexbox-001-crash` (`somelink`)
- `wpt/css_multicol/img-alt-as-multicol-crash` (no source, nonempty alt)
- `wpt/css_multicol/multicol-on-broken-image-alt-text` (`invalid.jpg`)
- `wpt/css_overflow/overflow-img-scroll-non-replaced` and `wpt/css_overflow/overflow-img-scroll-non-replaced-ref` (`about:invalid`)

Also check port-only fallbacks: builders with ordinary image URLs but no registered image for `wpt/css_backgrounds/border-radius-content-edge-001`, `wpt/css_display/display-none-inline-img-ref`, and `wpt/css_sizing/{aspect-ratio_grid-aspect-ratio-003,aspect-ratio_grid-aspect-ratio-004,aspect-ratio_grid-aspect-ratio-005,aspect-ratio_grid-aspect-ratio-006,aspect-ratio_replaced-element-025,contain-intrinsic-size_contain-intrinsic-size-012,contain-intrinsic-size_contain-intrinsic-size-017,contain-intrinsic-size_contain-intrinsic-size-020,contain-intrinsic-size_contain-intrinsic-size-027,grid-item-image-percentage-min-height-computes-as-0}`. Visibility for these was not verified.

## Sources

Original work. F0011 (existing fallback geometry and behavior).
