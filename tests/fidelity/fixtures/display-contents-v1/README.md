# display-contents-v1

What `display: contents` computes to on 119 elements: HTML elements, SVG
elements inside and outside an `svg`, and MathML elements. CSS Display 3,
appendix B, lists the elements it hides; the record is what pinned Chromium
does.

- `cases.json`: paths of element names from the body down. The style is on the
  last element alone.
- `chromium-linux.json`: for each path the computed `display` and the number
  of boxes.

`crates/divui/tests/display_contents.rs` compares them.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1.
- Run on 27 December 2026 by
  `tools/qualification/capture_display_contents_oracle.py`,
  in a loopback-only network namespace. Two runs were byte-identical
  (`chromium-linux.json` has sha256
  `a1f57719db8118d50379f6653b87c59f4646155088d9f0f021366424ed55a320`).
- The cases are the project's own. Chromium is the oracle only: none of its
  source was read.
