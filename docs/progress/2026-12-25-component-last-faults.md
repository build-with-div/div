# Components: focus, disabled, long lists, and shadcn's classes (25 December 2026)

- **Lists scroll to the focused option.** A select opened in a `fixed` or `sticky` list was in the right place, but keys and
  opening left the focused option out of view, in an ordinary page too. A select scrolls its own list by the nearest edge; keys in
  a menu scroll as the DOM's `focus()` does (`tests/pinned_select.rs`).
- **Focus rings after a press.** `press-focus-v1` records `:focus-visible` in Chromium 147 for 80 uses (16 uses from 5 starts) of a
  range input and of pages of our own that focus as our slider, select, menu and popover do. The slider and the resize handle showed
  a ring they shouldn't; menu, select and popover already agreed (`tests/press_focus_ring.rs`).
- **`disabled` follows a signal** in Accordion, Collapsible, Command, Combobox and Navigation Menu; an open select or combobox closes.
  `Button` takes `href` and is then a link (`tests/disabled_follows_signal.rs`).
- **Labels dim beside a disabled checkbox or switch.** An engine fault hid this beside a switch: a style write between a state change
  and the next update hid the change from `~`, `+` and `:has()` rules. Repaired in `rule_cascade.rs`, with a test there. A radio's
  label isn't dimmed, because the pinned `radio-group.tsx` has no `peer` class.
- **Repaired against the pinned class lists** (`tests/shadcn_classes.rs`): Accordion (trigger radius, width, chevron curve), Breadcrumb
  (separator icon size), Navigation Menu (root width, focus, open and active colours, panel offset), Pagination (button classes, dark
  colours, slot, padding, icon), Resizable (1px line, ring, grip), Scroll Area (thumb size, radius, outline), Sidebar (ring, trigger
  size, rail overflow), Slider (height, shadow, hover ring), Toggle and Toggle Group (radius, padding, corners, attributes).
- **Still different from shadcn:** Navigation Menu's animated viewport and indicator; Sidebar's variants, sizes, tooltip, disabled look,
  width animation and hidden drawer button; Scroll Area's bar fades; Spinner stops under reduced motion; the resize handle's pointer
  area is 9px, not 4px; `asChild` exists only as `href`.
