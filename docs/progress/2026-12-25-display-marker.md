# 2026-12-25 — One declaration for `display`

- `display` is a longhand. The `-webkit-box` keywords retain their identity as values and share one cascade slot with ordinary display. Canonical projection carries the layout flag with the value; applying a modern value clears it in both typed and renderer writes.
- The regression covers both rule orders with and without a clamp, typed replacement, discrete effect application, CSS-wide keywords, and one declaration per value with the canonical spelling. Div has no CSSStyleDeclaration API to exercise `item()`, `cssText`, or `getPropertyValue()` directly.
- Windows after merging `next` through `43e474d8`: 227 style and 70 macro unit tests passed. Seven named Div targets passed, including all 10 `text_limits` tests (wrap-balance paragraph 3 passed). `shorthands_oracle` has the same six `list-style` differences as the merged base (owner: style). `div-ffi --lib` passed 147 tests; the two element-dimension rounding failures also reproduce on that base (owner: layout/FFI).
- Subset check against `43e474d8`: `--test 'wpt/css_overflow/*line-clamp*' --scale 1`, 241 exact comparisons on each side, no changes. Needs census: yes, this affects layout.

## Sources

Original work. CSS Display 3 sections 2 and 2.7, CSS Cascade 5 sections 6.1 and 7.3, CSS Overflow 4 legacy line clamping, CSSOM section 6.6.1, and the existing `text-limits-v1` Chromium 147 capture for the prefixed spellings.
