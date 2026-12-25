# Headless Combobox (components, 25 December 2026)

- **What this is:** `primitives/combobox.rs` (`ComboboxState`), shadcn/ui's combobox example as a primitive: a Popover whose content is a Command, from the APG combobox patterns. Behaviour only: no look, no styled parts and no gallery section until the pinned shadcn files are recorded.
- **Trigger:** the popover's button with `role="combobox"`, keeping `aria-expanded`, `aria-controls` and `data-state`.
- **Opening:** focus moves to the command's input, the search starts empty and the first item is active. Closing clears the search, as Radix unmounting the content would.
- **Choosing:** Enter or a click sets the value (or clears it when it was already chosen, as the example does; `deselect: false` turns that off) and closes. Focus returns to the trigger. The chosen item gets `data-checked="true"` for the check mark.
- **Escape and presses outside:** they close without choosing, through the popover.
- **Not built:** several values; an editable combobox.
- **Tests:** four, through the public API.
- **Verification:**
  - `div.py cargo --windows gallery-nav test -p div-components --lib`: 179 passed, 1 ignored (the link focus gap).
  - `test -p components-gallery`: 9 passed.
- **Needs census:** no.
