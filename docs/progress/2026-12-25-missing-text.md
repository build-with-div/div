# Words missing at random from repeated drawings

25 December 2026. Original work.

- **Fault.** `examples/rust/chart-dashboard` drew different pictures from run to run: single axis labels, a legend value or a button group were missing.
- **Cause.** The painter keeps the addresses of hoisted fragments in a thread-local set and skips them in the in-flow phase. A flex container collected the
  positioned descendants of its items that have a `z-index` without recording them as hoisted. Inside a clip that is no stacking context no ancestor had
  recorded them either. They were painted twice, and the second time put their addresses into the set for good. The next layout freed the tree, and whatever
  fragment got one of those addresses was skipped. In the dashboard these are the chart tooltips (`z-index: 1`, transparent).
- **Fix.** The flex collection records what it hoists, leaves what an ancestor owns, and stops at clips, columns and boxes that paint as a group. Phases take out exactly
  what they put in. Each recording has address sets of its own (`FragmentTreeWalk`); debug builds assert that the paired phases leave them empty.
- **Same mistake elsewhere.** The text control layout cache compared a font collection by the address of an `Arc` it did not hold. It holds a `Weak` now.
- **Verify.** `cargo test -p div-paint --test stacking_ownership`, `cargo test -p div-layout --lib fonts_key`, `cargo test --release -p chart-dashboard`.
- **Changed output.** Positioned `z-index` descendants of flex items inside such a clip are painted once, not twice (visible when translucent), and no longer outside a clip or
  transform of the item that holds them.
- **Named gap.** `is_fragment_stacking_context` doesn't count plain transforms, filters and blend modes; CSS Transforms 1 section 3 and Filter Effects 1 section 5 make them stacking contexts. Not changed here.
