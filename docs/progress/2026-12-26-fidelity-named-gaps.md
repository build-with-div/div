# Fidelity named gaps parked on 2026-12-26

These differences from the pinned Chrome are known,
investigated as far as written here, and left open. Each names its owning
subsystem and what was measured. Measurements are from the head-3 census of
`next` and focused subset checks, not a new census. The sections from
*Tables and vertical alignment* on are from the census of 299a3eb0.

## css_overflow line-clamp-027 at 1.25 (1,550 px, one row)

- Owner: div-layout, block size of a line-clamp container
  (`crates/div-layout/src/block.rs`, around the `content_edge +
  inline_block_size` step near line 3225).
- First bad commit: engine/device-pixels 7afba59e.
- Chrome paints the `.clamp` box 56 CSS px tall (70 device px: three 16px
  lines plus an 8px under-annotation). Div's box is 71 device px (lines of
  20 device px at 0/20/40, the ruby fragment 30 = 20 + 10). The extra device
  pixel is not in the ruby fragment; it comes from the clamp's block size.
- Probe: `exp_layout_rects.py`, not in the repository.

## css2_floats crashtests_firefox-bug-1906768 at 1 (3,840 px) and 1.5 (8,640 px)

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

## Tables and vertical alignment, since c44766f5

- Owner: div-layout. Found by subset checks: 5cb35445, the commit before the
  merge c44766f5 (editor and markdown samples), shows none of these
  differences. Among other things that merge changed anonymous tables, the
  baseline of inline blocks, line heights given as a number, and scroll
  widths. Which of them causes which difference is not known.
- css_break table_repeated-section_fixedpos-in-footer-forced-break-print, exact
  before at all four scales: 20,352 px at 1, 37,280 at 1.25, 53,712 at 1.5 and
  61,056 at 2. At 1 Chrome paints the text at the top in five lines, 304 px
  wide; Div spreads it over 754 px in four lines.
- css_multicol table_multicol-table-cell-vertical-align-001, exact before at
  all four scales: 13,200, 20,400, 29,880 and 52,800 px. The page is a table
  cell of 120x400 with two columns and `vertical-align: middle`. At 1 the cell
  has the same size in both, but Div's text is 55 px lower than Chrome's.
- css_grid alignment_grid-align-baseline-table-002, not exact before either:
  21,991 to 23,863 px at 1, 33,979 to 36,497 at 1.25, 49,028 to 53,211 at 1.5
  and 87,964 to 95,452 at 2.
- css_multicol multicol-span-all-button-001: 28 to 4,252 px at 1.25 and 1 to
  6,043 at 2. Its reference: 28 to 4,470 and 1 to 6,391. Both are exact at 1.

## css_grid abspos_grid-abspos-staticpos-justify-self-img-001

- Owner: not known; no commit was searched for. The page was exact on `main`
  (c6e6bdd4) at 1 and 2 and differs at 299a3eb0 by 5,316 and 21,202 px. The
  page's builder and Chrome's picture are the same on both sides. At 1.25 and
  1.5 the difference became smaller, 15,369 to 8,482 and 23,887 to 12,228 px.

## css_break rounded-clipped-border-ref at 2 (37 px)

- Owner: not known; not investigated. The page was exact on `main` (c6e6bdd4)
  at 2. At 1.25 and 1.5 the difference became smaller, 15,803 to 15 and 23,736
  to 36 px.
