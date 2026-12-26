# Scroll timelines, starting styles, `clip`, `rect()` and `xywh()`

26 December 2026.

- `clip: rect()` cuts an absolutely positioned or fixed element, drawing and pointer, as in the usual visually
  hidden label (`crates/div-style/src/clip_rect.rs`). `clip-path` reads `rect()` and `xywh()` as the `inset()`
  with the same edges.
- `@starting-style`, nested or around rules, also for `::backdrop`: the style an element's first transitions start
  from (CSS Transitions 2, section 2.3). `overlay` in `transition-property` keeps a closing dialog or popover in the
  top layer until its transition ends (`crates/div-engine/src/starting_style.rs`).
- `animation-timeline` (`auto`, `none`, `scroll()`, `view()`, names), `animation-range`, `scroll-timeline`,
  `view-timeline` and `timeline-scope` with their longhands (`crates/div-style/src/scroll_timelines.rs`,
  `crates/div-engine/src/css_timelines.rs`). They run on the timelines that `animate_on_scroll` and `animate_on_view`
  already had. `animation-duration: auto` is the whole range. The `animation` shorthand resets the timeline and range.

