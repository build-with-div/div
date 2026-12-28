# Scroll timelines, starting styles, `clip`, and more values that move

26 to 28 December 2026.

## What works

- **Values that move.** `translate`, `rotate`, `scale`, `filter`, `backdrop-filter`, `clip-path` shapes, `clip`,
  background, mask and object positions and sizes, `perspective`, `perspective-origin`, grid tracks, `aspect-ratio`,
  `caret-color`, `accent-color` and the axes of a variable font interpolate in transitions and keyframes
  (`crates/div-style/src/interpolate_effects.rs`). Widths of borders and outlines are cut to whole pixels.
- **What is drawn follows.** Values that are joined from several properties (`translate` with `transform`, the layers
  of a background or a mask) are joined again on each frame. Before, an animated `translate`, `rotate` or `scale` was
  drawn at its end. `transform` reads as it was written, without the other three. A frame of these needs no layout.
- **Flow-relative names** (`margin-inline`, `inset-inline-start`) start transitions and move in keyframes.
- **`display`** stays until its transition ends, and a transition of it starts again; the list of longhands had left
  the property out.
- **`@starting-style`**, nested or around rules, also for `::backdrop`: the style an element's first transitions
  start from. `overlay` in `transition-property` keeps a closing dialog or popover in the top layer until its
  transition ends, and lets the pointer through meanwhile (`crates/div-engine/src/starting_style.rs`). So does any
  element on its way to `display: none`. `::before` and `::after` take starting styles too. The backdrop stays with
  its dialog and goes on fading when something else opens.
- **Scroll timelines**: `animation-timeline` (`auto`, `none`, `scroll()`, `view()`, names), `animation-range`,
  `scroll-timeline`, `view-timeline` and `timeline-scope` with their longhands
  (`crates/div-style/src/scroll_timelines.rs`, `crates/div-engine/src/css_timelines.rs`). They run on the timelines
  that `animate_on_scroll` and `animate_on_view` already had. The `animation` shorthand resets the timeline and range.
- **`clip: rect()`** cuts an absolutely positioned or fixed element, drawing and pointer
  (`crates/div-style/src/clip_rect.rs`). `clip-path` reads `rect()` and `xywh()` as the `inset()` with the same edges.

## Evidence

`tests/fidelity/fixtures/visual-effects-v1`: `cases.json` is ours, `chromium-linux.json` is what headless Chromium
147.0.7727.50 gives for it. It holds the validity of 102 values, 110 values in motion at three times each, 12 pairs of
track lists, 43 scroll timelines, 8 starting styles, 9 popovers, and 16 clips as pictures and under the pointer. Two
runs were identical. Record it again on Linux with `tools/qualification/capture_visual_effects_oracle.py`.

Tests: `visual_effects_oracle`, `composed_values_in_motion`, `starting_style`, `scroll_driven_styles`,
`clip_property`, `typed_style_constructors` (all `divui`), `interpolate_effects` (`div-style`).

On Windows, 28 December: 463 tests in 64 files of `divui`, `div-engine` and `div-style`, 138 unit tests of `div-style`,
`div-engine`, `div-macros` and `div-ffi`, and 32 tests in 5 files of `div-components` passed. On Linux, 27 December, before
the last changes: 92 `divui` tests in 16 files. They were chosen by name; the whole suites and the comparison of all pages
were not run.

## Differences that remain

- An animation on a timeline name that nobody declares has no effect. Chromium holds it at its start, or at its end when
  it has no duration and fills. Chromium also goes on holding an animation whose timeline changes from `none` back to
  `scroll()`; here it follows the scrolling again. The three cases are listed as `GAPS` in `visual_effects_oracle`, which
  fails when one of them starts to match.
- An element with a `clip` that applies is a stacking context. In Chromium it is none, so a `z-index` inside it
  still counts outside.
- A fixed box inside an element with `clip-path` is not cut; CSS Masking 1 cuts it. The same holds for `clip`, where
  Chromium was not recorded.
- A transition of `overlay` sends no events; Chromium sends `transitionrun`, `transitionstart` and `transitionend` for it.
- `path()` shapes with the same commands interpolate by CSS Shapes 1, and pictures fade into each other by CSS Images 4.
  Here both change in one step.
- `add` and `accumulate` act like `replace` for the values in the first point above.
- `clip` with `em` works in a style sheet, not as a Rust literal.
- `caret-color` and `accent-color` step to and from `currentcolor`.
- `clip-path` shapes are measured from the border box, whichever box is named.
- Missing: view transitions, `image-set()`, `shape()`, `ray()`, motion paths, the `border-image` longhands and
  luminance masks.
