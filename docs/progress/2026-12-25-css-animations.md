# CSS transitions and CSS animations

25 December 2026.

`transition`, `animation` and their longhands, `@keyframes` in `stylesheet!` and in run-time sheets
(`StyleSheet::push_keyframes`), and the eight transition and animation events (`Event::animation_info`).
The values are parsed in `crates/div-style/src/css_animations.rs`; `crates/div-engine/src/css_animations.rs` starts,
updates and cancels the effects at each `update()`, and they run in the engine behind `Element::animate`.

- Transitions follow CSS Transitions 1, section 3: before-change and after-change styles, reversing, retargeting,
  `transition-behavior`, no transition on a first style, cancel on `display: none`.
- Animations follow CSS Animations 1 and 2: matched by name, retimed in place, missing 0% and 100% keyframes, `var()`,
  `animation-composition`, order below transitions' and `!important` declarations.
- An effect that starts between two frames begins its time at the next frame. An app is asked for frames only while one runs.
- Buttons, badges, inputs, checkboxes, radio items, switches, tabs, table rows and progress bars have shadcn's transitions; Skeleton's
  pulse is an `@keyframes` rule.

Evidence: `tests/fidelity/fixtures/css-animations-v1`, captured from Chromium 147.0.7727.50 by
`tools/qualification/capture_css_animations_oracle.py` (two equal runs, offline).
Verify: `cargo test -p divui --features testing --test css_animations_oracle --test css_animations`
(three oracle tests: 22 pages of computed values, 6 of events, 38 declarations that are or are not valid).

Gaps:
- `::before`, `::after` and other pseudo-elements neither transition nor animate.
- A custom property (`--x`) in `transition-property` or a keyframe keeps its place but does not animate; Div has no `@property`.
- `@starting-style`, `animation-timeline`, `animation-range` and `calc()` in times are not read.
- `@keyframes` inside `css!` is an error; it belongs in `stylesheet!`.
- Stepped in Div although CSS interpolates them: grid tracks, `aspect-ratio`, `object-position`, background layers and
  gradients, `font-variation-settings`.
- An ancestor's running CSS animation is not taken into account when a descendant's after-change style is worked out.
- The select trigger and the dialog's close button have no transition yet: the vendored reference pages hold neither, so
  their classes must be read from the registry first. The popups' `animate-in` and `animate-out` are not built.

Clean-up: `transition: all` compares every property of a changed element; each element's animations are found by a linear
scan; the 22 value cases use one shared probe page.

## Sources

Original work, from CSS Transitions 1 and 2, CSS Animations 1 and 2, CSS Easing Functions 2 and the capture above.
