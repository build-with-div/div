# Gallery: dark sidebar and the new sections checked on next (components, 25 December 2026)

- **Merged:** `next` at bbe2dc09 (big/grid-2 and the rest). The 42 gallery pages render in light and dark. The 14 more-components sections, Form and Card's title limit were each looked at in both themes.
- **Sidebar:** it now follows the theme switch. It is dark while only the dark panel shows and light otherwise. The gallery test checks its background and text on each switch.
- **Navigation Menu:** the list is `list-none flex-1`, as pinned, through a stylesheet rule because the typed setters have no `list-style-type`. The gallery showed bullets before.
- **Gallery pages:**
  - Toggle sits in a row, so the panel's column no longer stretches it.
  - Aspect Ratio's box uses the theme's muted token; `var(--muted)` drew nothing.
- **Command and Combobox after big/grid-2:** the list has its height now, on the page and in the open Combobox card. The Form's `w-fit` Select trigger fits its text too. The command and alert-dialog `#[ignore]`d tests pass when run with `--ignored`, but their ignores stay for fix/flex-percent and fix/two-gaps to remove. The ::backdrop fade test still fails, which is fix/two-gaps.
- **Verify:**
  - `div.py cargo --windows gallery-nav test -p div-components --lib`: 230 passed, 3 ignored.
  - `test -p components-gallery`: 9 + 1 passed.
  - `run -p components-gallery`: every page rendered.
