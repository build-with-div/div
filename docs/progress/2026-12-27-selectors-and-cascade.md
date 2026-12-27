# 2026-12-27 — `@scope`, `@starting-style`, form and direction pseudo-classes, media features

- **`@scope (root) to (limit)`** with nesting in style rules, in groups and in other scopes. The nearer root wins after layers and specificity and before source order, for important declarations too. Changes of classes, attributes, states and places that a root or limit reads restyle what is in the scope.
- **`@starting-style`**, as a group and inside a style rule: an element that was not rendered starts its first transitions from it, when it is new, shown again or in a parent that is.
- **Pseudo-classes:** `:scope` in a scope, `:user-valid`, `:user-invalid`, `:in-range`, `:out-of-range`, `:default`, `:dir()`, `:autofill` (never matches). `:read-write` and `:read-only` now follow `contenteditable`. A form that gets a new invalid control is `:invalid` at once.
- **Media features:** `color`, `color-index`, `monochrome`, `grid`, `color-gamut`, `dynamic-range`, `overflow-block`, `overflow-inline`, `update`, `scripting`.

## Evidence

`tools/qualification/capture_selectors_cascade_oracle.py` records `tests/fidelity/fixtures/selectors-cascade-v1` in the pinned Linux Chrome 147.0.7727.50 (sha256 `0ba87684...6f08848`) with only loopback: whether 36 `@scope` preludes are valid, computed `opacity` of 53 style sheets with their steps, 86 media queries, and what matches `:user-valid` and `:user-invalid` through 34 steps of real mouse and key input. Two captures were identical.

Where Chrome differs from the text of a standard, Div follows Chrome, and the code says so:

- An adopted sheet has no implicit scoping root, so `@scope { }` matches nothing. Div reports it as an error instead.
- A declaration directly in a group in `@scope` is dropped; `@scope (.a) { @media … { & { … } } }` works.
- A time range over midnight is `:out-of-range` for every time.
- Moving a slider and `click()` from code don't make a control `:user-valid`, and a form reset leaves a checkbox or radio button `:user-invalid`.
- `(dynamic-range)` without a value, `inverted-colors` and `video-dynamic-range` are unknown.

## Verify

```
cargo test -p div-style --lib
cargo test -p div-macros
cargo test -p div-engine --lib form_pseudo_classes
cargo test -p divui --features async,http,testing --test selectors_cascade_oracle --test match_media_oracle
```

Windows, 27 December:

- `div-style` unit tests: 274 passed. `div-macros`: 84 passed.
- `divui` with `async,http,testing`, 31 test files about style sheets, forms, dialogs, dates, popups, animations and guides: 168 passed, `selectors_cascade_oracle` (4) and `stylesheet_macro` with them.
- `div-engine`: `rule_cascade`, `selector_matching`, `form_state_pseudo_classes` and `match_media` 37 passed; 49 unit tests about forms, animations, selectors, dialogs and editing passed.

Linux: not run yet.

## Named gaps

- `prefers-contrast`, `prefers-reduced-transparency`, `display-mode`, `device-width`, `device-height`, `device-aspect-ratio` and `scan` are still unknown.
- `@starting-style` for `::backdrop`, `::before` and `::after` has no recording and no test.
- `:user-valid` after a date or color popup follows HTML, not a recording.
- `&` outside a style rule and `@scope` is an error, and `:scope` in Chrome.
- `@import`, `@counter-style`, `@namespace`, `@page`, `@position-try`, `@view-transition`, `@font-feature-values`, `@font-palette-values`, `@function`, `:fullscreen` and `:target` are missing.

**Needs census:** yes. A page whose sheet has `@scope`, `@starting-style` or one of the new pseudo-classes or media features is drawn differently now. So is one that uses `:read-only` or `:read-write` in an editing host, or `:invalid` on a form that gets a control later. Others don't change.

## Sources

Original work. Behaviour from CSS Cascade 6, CSS Transitions 2, Selectors 4, Media Queries 5 and HTML, and the recording above.
