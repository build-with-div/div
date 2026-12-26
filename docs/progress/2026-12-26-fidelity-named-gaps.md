# Fidelity named gaps parked on 2026-12-26

Lane: Chromium fidelity. These differences from the pinned Chrome are known,
investigated as far as written here, and left open. Each names its owning
subsystem and what was measured. Measurements are from the head-3 census of
`next` and focused subset checks, not a new census.

## css_overflow line-clamp-027 at 1.25 (1,550 px, one row)

- Owner: div-layout, block size of a line-clamp container
  (`crates/div-layout/src/block.rs`, around the `content_edge +
  inline_block_size` step near line 3225).
- First bad commit: engine/device-pixels 7afba59e.
- Chrome paints the `.clamp` box 56 CSS px tall (70 device px: three 16px
  lines plus an 8px under-annotation). Div's box is 71 device px (lines of
  20 device px at 0/20/40, the ruby fragment 30 = 20 + 10). The extra device
  pixel is not in the ruby fragment; it comes from the clamp's block size.
- Probe: `exp_layout_rects.py` (lane experiments).

## css_multicol firefox-bug-1906768 at 1 (3,840 px) and 1.5 (8,640 px)

- Owner: div-layout, multicol column count and width with degenerate
  `columns: 66 0px` and `line-break: anywhere` over form controls (marquee,
  input, optgroup).
- First bad commit: big/defaults 3b9fb62a (form control, option group and
  plain HTML user-agent changes).
- Div fits three Ahem glyphs per column line where Chrome fits four. Not
  investigated further.

## css_overflow scroll-markers scroll-buttons at 1.5: faint edge rows

- Owner: div-paint, native scroll button theme.
- From commit 314c38f5 (big/regressions 65a59566), which turned the direct
  native button theme on at scales other than 1. The glyphs got closer to
  Chrome; the faint anti-aliased edge rows of the button frame that matched
  before are lost at 1.5 (245 px over the family). This is a difference from
  Chrome, open until the button frame edge at 1.5 is measured.
