# Recordings for four behaviours (27 December 2026)

- `pointer-leave-v1`: what the mouse leaving the page does (8 scenarios, 430 events), against
  `crates/divui/tests/pointer_leave_oracle.rs`. 12 of its 14 leaves are equal; the other two follow a release outside
  the page, the first gap below.
- `cascade-v1`: two new cases, `buckets` (which rule wins between ids, classes, names and the rest) and
  `nesting-list` (the specificity of `&` for a parent list). `cascade-changes-v1`: 25 changes of one attribute.
- `intrinsic-limits-v1`: 414 cases of `height`, `max-height`, `min-height`, `width` and `max-width` in boxes as wide as
  their contents, against `crates/divui/tests/box_layout_oracle.rs`.
- Fixed by it: a flex column ignored `max-height` and `min-height` beside a fixed `height` when it broke lines and flexed
  items, a wrapping column's content-based width ignored `min-height`, `max-height: 0` did not limit, and a flex container
  could be smaller than its own border and padding.

Named gaps, each listed in its test: no target outside the window while a button is held (Chrome uses `<html>`, so a
release there reaches it); percentage heights in the content-based width of a wrapping column; the base size an item with
`max-width` shrinks from; the automatic minimum height of a column item whose content wraps.

Verify: the two tests above and `cascade_oracle`; the captures are `tools/qualification/capture_pointer_leave_oracle.py`,
`capture_cascade_oracle.py`, `capture_cascade_changes_oracle.py` and `capture_intrinsic_limits_oracle.py`, with `--chrome`.
