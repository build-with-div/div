# Indefinite percentages, control minimums, and Card clamp (25 December 2026)

- `next` already integrated the preferred flex block-size fix and corrected Card's raw style assertion. This branch keeps those changes, makes a cyclic maximum nonbinding in the flex aspect-ratio and grid container paths, and re-enables the Command geometry check.
- Cyclic preferred or maximum widths no longer keep a compressible control's wrapper open in Grid, Flexbox, or auto-layout tables. Min-content sees the zero-basis width; max-content retains the uncompressed control width. The shared rule is outside grid track sizing.
- Layout expectations: CSS 2 §10.5/§10.7, CSS Sizing 3 §5.1/§5.2.2, CSS Sizing 4 §4.2, and CSS Flexbox §7.2.3/§9.3. The Card test checks exact two-line ink spans, including the marker, from pinned Chrome 147 `text-limits-v1` (`clamp-2` versus `clamp-exact`; CSS Overflow 4 §5.1).
- After merging `bbe2dc09`: 83 targeted runs per platform. Windows: 5,496 passed, 6 ignored; Linux: 5,499 passed, 3 ignored. Each had one failure: `select_oracle::a_closed_select_takes_keys_as_in_chromium`. The same failure reproduces on unmodified `bbe2dc09` on Windows (Up from no selection chooses the last option and emits events). The new tests, Command, Combobox, and gallery passed. Windows `check` passed.
- Exact flexbox/sizing subset versus `bbe2dc09`: 8,084 comparisons per side, 7,823 exact and 261 different on each side; no gains, losses, or errors. Needs full census: yes (layout behavior changed).

## Sources

Original work. CSS specifications and the existing Chrome 147 text-limits capture named above.
