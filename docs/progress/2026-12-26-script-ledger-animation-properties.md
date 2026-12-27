# Script test ledger: the transition and animation properties exist

26 December 2026.

`tools/wpt_script/capabilities.json` still said that Div lacks the five `transition-*` and nine `animation-*` longhands, so
`tools/wpt_script/ledger.py --check` (job `python-accountability`) stopped at its first check. The 14 rows now name their `StyleProperty`.

- **Effect on the ledgers:** three subtests lose one blocking feature each: two in `css-transitions` (A1: 2265 to 2263) and one in
  `css-animations` (A2: 645 to 644). All three stay blocked, so no generated test and no expectation changes.
- **How it was found:** the tool's own `build` ran with the old and the new table on local copies of `css/css-transitions`,
  `css/css-animations`, `css/css-easing` and `web-animations`. With the old table, 8,728 of the 8,825 rows came out as committed, and with
  the new table the same 8,728. The other 97 differ because helper files or `-expected.txt` baselines are absent from the copies; the new table
  changes none of them.
- **New test:** `test_the_real_capability_table_agrees_with_the_real_property_table` needs no WPT files. It fails with the old table.

**Not run:** `ledger.py --check` and `codegen.py --check` as CI runs them. `resize-observer`, `pointerevents` and `html/webappapis/animation-frames` are
not on this computer; none of their rows names feature A1 or A2, and `codegen.py` and its other inputs did not change.

## Sources

Original work.
