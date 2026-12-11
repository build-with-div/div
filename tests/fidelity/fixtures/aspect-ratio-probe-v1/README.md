# aspect-ratio-probe-v1

Pinned Chromium's used sizes for 30 boxes with `aspect-ratio`, mostly flex
items with a percentage `height` in a container of indefinite height. The
native test `crates/divui/tests/aspect_ratio_probe_oracle.rs` builds the same
boxes and requires the same four sizes for each, exactly.

- `cases.json`: the cases. Each is an id, a parent (one of `parents`), the
  target's declarations, and its content (one of `contents`). Every target
  has `aspect-ratio: 2/1` unless its declarations set another ratio. Each
  case is built alone inside an absolutely positioned 800x400 wrapper at the
  page origin, with `html, body { margin: 0 }`. `controls` are three cases
  that must equal the `aspect-flex` rows of `calc-sizing-v1`.
- `chromium-linux.json`: Chromium's results. Each row of `results` is the
  case id, the target's `getBoundingClientRect()` width and height, the
  parent's width and height, and the target's computed `height`.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`),
  reporting `HeadlessChrome/147.0.0.0`, device scale 1, an 800x600 viewport.
- Run: once, on 10 December 2026 at 23:08:22Z, by the frozen kit
  `F:\div-out\engine\logs\pct-probe-v2\scripts` (`SHA256SUMS` sha256
  `b2af5fa2b716f986e58d040111b4ddb2524035984aa8b7a804eaacc3f0b418f7`), in a
  loopback-only network namespace. The kit launches Chromium with the
  renderer matrix's own command line and CDP helpers
  (`tools/accountability/run_all_pixel_comparisons.py` at commit
  `918c909439446f019077f69357cdbc4fb28f1d83`) and reads the page's results
  with `Runtime.evaluate`. All three controls matched exactly.
- `chromium-linux.json` is the kit's `results.json`, byte for byte (sha256
  `cc8c250b51a934a4745fd98e48044244fa517f831a406ea6eb8bc6a04f591678`).
  `cases.json` is the kit's (sha256
  `ec1b6e37ffa700facb8e0e5f864826d9e933f387d61a2fdd7ba919f54541dbc9`).

The boxes use no text, so the results do not depend on fonts or platform.
