# Select: the item-aligned position (components, 25 December 2026)

- **What changed:** `SelectContent` takes `position: SelectPosition`, `ItemAligned` (the default, as shadcn's) or `Popper` (the earlier placement). Item-aligned, the list lies over the trigger:
  - the chosen item (else the first enabled one) is level with the trigger;
  - its text starts where the value's text does;
  - the list is at least as wide as the trigger and is shifted sideways into the viewport.
- **Fallback:** where the list would leave the viewport vertically, it is placed as in the popper position (`data-side` is set only then).
- **Code:** `popup.rs` gained `align_over`, a placement hook. The select primitive gained `set_item_aligned`. Behaviour is our own, written from the item-aligned idea named in the recorded class list; no geometry constants were taken from elsewhere.
- **Tests:**
  - `an_item_aligned_list_puts_the_chosen_item_over_the_value`, which also reopens after choosing another item;
  - `an_item_aligned_list_without_a_value_aligns_the_first_item`;
  - `an_item_aligned_list_that_does_not_fit_goes_below`.
  - The older placement tests now ask for `Popper`.
- **Verification:**
  - `div.py cargo --windows gallery-nav test -p div-components --lib`: 151 passed, 1 ignored.
  - `test -p components-gallery`: 10 passed.
  - In the gallery the trigger is at the top of the page, so the list goes below there.
- **Not built:** scrolling the list to keep the chosen item over the trigger near the viewport's edges, which falls back to below instead; the scroll buttons.
- **Needs census:** no.
