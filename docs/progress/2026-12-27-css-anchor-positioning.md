# CSS anchor positioning and container query lengths

27 December 2026.

**What works now**
- `position-area`, `anchor()`, `anchor-size()` and `anchor-center`, with a list of names in `anchor-name`, `anchor-scope`,
  `position-try-fallbacks` with tactics, areas and `@position-try` rules, `position-try-order`, the shorthand `position-try` and
  `position-visibility`. A box follows its anchor as that scrolls, and changes sides when it no longer has room.
- `cqw`, `cqh`, `cqi`, `cqb`, `cqmin` and `cqmax`, relative to the nearest query container of each axis, or to the viewport.
- `overflow-inline`, `overflow-block`, `contain-intrinsic-inline-size` and `contain-intrinsic-block-size`.

**How.** The engine keeps what layout says about each box's anchor and about each query container, and the cascade makes insets, sizes and an
area from it (`crates/div-engine/src/anchored_boxes.rs`, `container_queries.rs`). Each update lays out again until nothing changes; a page
without anchors and container query lengths pays nothing. Layout knows only the area, the anchor's centre and the shift from scrolling
(`crates/div-layout/src/abspos_alignment.rs`). This replaces the nine places that `position-area` had from Rust code.

**Cost.** Each look at the anchors is a layout, which keeps what did not change since the one before. A menu that `display: none` closes costs
none. On a page with an open menu and a query container, an update takes three layouts when nothing that they read changes, five when the
button moves and seven when the menu changes sides. Boxes that never come to rest stop at the first arrangement that comes back.

**Evidence.** Two recordings of Chromium 147.0.7727.50 on Linux, each made twice with the same bytes:
`tests/fidelity/fixtures/anchor-positioning-v1` (1294 pages, 133 values) and `container-units-v1` (291 pages), by
`tools/qualification/capture_anchor_positioning_oracle.py` and `capture_container_units_oracle.py`. Rectangles are compared to the layout unit.
Outside Linux, three container pages are left out because a line of text decides their height. Five cases left the lists of values that
Div refuses in `everyday-css-v1` and `shorthands-v1`; for two of them, both `anchor-center`, the computed value still differs.

**Verify**
```
cargo test -p divui --test anchor_positioning_oracle --test anchored_boxes --test everyday_css_oracle --test shorthands_oracle
```

**Named gaps** (the first three are in `div-gaps.json` beside the recording, 16 pages)
- With an anchor function in one axis only, Chromium moves the box against the scrolling in the other axis. The specification has it stay, and
  so does Div (3 pages).
- The static position of a box in a `vertical-lr`, right-to-left block is off by the box's size, with or without an anchor (12 pages).
- An anchored box with a grid area of its own takes the whole grid as its containing block (1 page).
- `position-anchor: auto` finds no implicit anchor: the button that opened a popover is not one yet.
- `position-visibility` hides with `visibility`, so contents with `visibility: visible` still show, and `getComputedStyle` says `hidden`.
- The scroll offset that a box starts from is that of the first layout; Chromium takes that of the first frame.
- A `style:` attribute of `view!` takes a value of a type, so it refuses `anchor()`, `anchor-center` and `50cqw`, like `calc(1em + 2px)`. Sheets and `style="..."` take them.
- Transitions do not start from or run to an inset or size that comes from an anchor.
- A containing block that is an inline box of several lines counts with its first fragment.
- A box takes one more layout for each anchor that hangs on another anchor, and a chain of more than about 60 is left unfinished. The first
  32 fallbacks of a list are tried.
- At 175 % a few places are a 64th of a pixel beside the anchor's edge.
- The computed value of `anchor-center` reads `center`, and the C interface has no number for it.
- `@container scroll-state()` is missing.
