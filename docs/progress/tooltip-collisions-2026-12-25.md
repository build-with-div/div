# Tooltip flips and shifts at the window edge (components, 25 December 2026)

- **What changed:** the tooltip is placed through `popup.rs`'s `place_box`, shared with the menus and the select. It flips to the opposite side when it fits only there, and shifts along the trigger to stay in the viewport. The arrow keeps pointing at the trigger's center, and `data-side` names the side it ended on.
- **Tests:** `the_content_flips_when_it_fits_only_across` (a trigger 4px from the top shows its tooltip below) and `the_content_shifts_into_the_viewport` (a trigger near the right edge). Each fails on the old placement, which centered the tooltip without checking the viewport.
- **Verification:**
  - `div.py cargo --windows gallery-nav test -p div-components --lib`: 148 passed, 1 ignored.
  - `test -p components-gallery`: 9 passed.
- **Not built:** alignments other than center; placing again while open when the trigger moves.
- **Needs census:** no.
