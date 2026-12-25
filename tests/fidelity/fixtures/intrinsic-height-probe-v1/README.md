# intrinsic-height-probe-v1

Pinned Chromium's sizes for 22 boxes whose height is `min-content`,
`max-content` or `fit-content` (most of them a `<dialog>`, whose user-agent
height is `fit-content`) and whose content mixes block and inline children.
The native test `crates/divui/tests/intrinsic_height_probe_oracle.rs` builds
the cases M01 to M18 and requires Chromium's height for each, and the top and
height of each block child, exactly, except the named gap below.

- `cases.json`: the cases. Each is an id, a stage, how the target opens
  (`attr` sets `open`, `modal` calls `showModal()`, `show` calls `show()`,
  `none` is not a dialog) and the markup, parsed alone into a stage `<div>`
  whose style is the stage's (`fixed` is `font: 16px/20px sans-serif`,
  `default` is empty), with `html, body { margin: 0 }`. The target is `#t`.
- `chromium-linux.json`: Chromium's results. Each row of `results` is the
  case id, the target's `getBoundingClientRect()` x, y, width and height,
  and for each element child its local name, its top relative to the
  target's top, and its height.

The `fixed` stage sets the line height, so the heights of lines of text do
not depend on the font. Widths, the x positions of centred dialogs, and the
boxes of inline children do, so the test compares none of them. F01 to F04
use default fonts and form controls; the test leaves them out.

## Named gap

- M16: Div 54.5, Chromium 55; inline-block line metrics (div-layout,
  inline). The line holds a 30px inline-block, and Div's line box is half a
  pixel shorter than Chromium's. Both were measured on Linux with the same
  fonts, so the test expects exactly this difference on Linux and fails if
  it changes. On other platforms Div's fonts differ, so it compares nothing
  for M16 there.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`),
  reporting `HeadlessChrome/147.0.0.0`, device scale 1, an 800x600 viewport.
- Run: once, on 11 December 2026 at 00:27:26Z, by the frozen kit
  `F:\div-out\engine\logs\dialog-probe\scripts` (`SHA256SUMS` sha256
  `e458bdb1f172e4cc8c095bc49ea050c539dfc5ca09f9ecd477a29eafdd8cc10f`), in a
  loopback-only network namespace. The kit launches Chromium with the
  renderer matrix's own command line and CDP helpers
  (`tools/accountability/run_all_pixel_comparisons.py` at commit
  `918c909439446f019077f69357cdbc4fb28f1d83`) and reads the page's results
  with `Runtime.evaluate`.
- `chromium-linux.json` is the kit's `results.json`, byte for byte (sha256
  `2930e3d76fe9bbe40f040d0352470659a16ff8b73a3105cfda293254e87f22ca`).
  `cases.json` is the kit's (sha256
  `e0bb27cfa6de6192a29dc1f50561277a3a3befa57340f7f3e18c7bf22edb54f8`).
