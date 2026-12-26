# State pictures of the components, and Dialog in the repository (25 December 2026)

- **State pictures:** `tests/fidelity/components/states.json` lists 81 pictures of the ten components of alpha.1: hovered, focused by
  the keyboard, pressed, disabled. `harness/state_pictures.py` does the same input on the shadcn/ui page in pinned Chromium 147 and in
  Div, in both themes and the four census profiles, and compares every fixture at rest too. Chromium is started with a mouse
  (`--blink-settings`, recorded in the file): headless Chrome otherwise reports no pointer and matches no `hover:` rule. The 60 resting
  pictures at 1x have the same pixels with and without that flag. Two runs gave the same 920 Chromium pictures.
- **Dialog:** its pages and those of the nine other popups are in `reference/popup-pages`, as a GitHub runner built them (run 51830139086,
  digests in `provenance.json`), beside their sources in `reference/popups`. `.github/workflows/components-popups.yml` builds them again.
  `reference_harness.py compare --popups` and `trace --popups` need no path any more. No older page changed.
- **Results** (`evidence/states-v1.json`): 654 of 920 pictures are exact; before the repairs below 286 were. The reference pages at rest:
  251 of 336 exact (61 in November). The popups: 72 of 160 (19 before).

## Repaired

- **Text in a registered font sat one device pixel too high above a scale of 1** on Linux, whenever the font's descent rounds down: all
  shadcn text at 1.25, 1.5 and 2. Chromium moves that pixel for a system font and not for an `@font-face` font, `local()` included
  (`web-font-baseline-v1`, 21 lines at four scales). This also closes the gap `web-font-descent-move` (5 rows of
  `native_webfont_fontations`) and 14 of 16 rows of `fractional_baseline`. Three rows of `svg_label_text`, none of them exact before
  or after, have new counts: two smaller, one larger.
- **A pressed tab** focuses itself from its mousedown handler again, as shadcn's does. The first click on a page shows the ring; a click
  after something focused by the mouse shows none. Both were seen in Chromium on the live page.
- The assets manifest did not name `chevrons-up-down`; the harness's unit test and `build.mjs --check` need it.

## Differences that are left (rows of 920)

- **Dialog, 56:** every box is where Chromium has it. Chromium draws the text of a popup in grey and Div in colour (LCD). Tried on
  Dialog and Popover: without the shadow, or for Popover without the `fixed` wrapper, Chromium draws colour too. Every open popup but
  Tooltip, which has no shadow, differs by thousands of pixels in the same way.
  At 1.25 the text of a dialog is also one device pixel off, under its fractional translation. Owner: engine (text raster).
- **Input, disabled, 16:** text in a half transparent field is grey in Div and in colour in Chromium. Owner: engine (text raster).
- **Input, caret, 20:** the caret, or the edge of the selection, is one or two device pixels off. Owner: text editing.
- **Switch, 126; Badge (default), 16; Button (link underline, disabled), 20; Tabs, 4:** antialiased edges, at most 4 of 255 levels and
  79 pixels.
- **Badge (outline), dark, 8:** the round ends of the translucent border, at most 11 levels.
- **Dialog traces:** the three structural differences in `popup-compare-2026-12-25.md` stand; focus and `data-state` match.

## Verify

`cargo test -p div-components --test tabs_focus_ring --test web_font_baseline`, `cargo test -p div-components-render`,
`python3 -m unittest tests/fidelity/components/harness/test_state_pictures.py`, and on Linux with the pinned Chrome
`state_pictures.py --renderer PATH`. Needs a pixel comparison: yes, registered fonts above scale 1.
