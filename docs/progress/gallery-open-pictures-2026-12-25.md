# Gallery pictures with popups open (components, 25 December 2026)

- **What changed:** the headless gallery (`cargo run -p components-gallery -- <folder>`) also writes `<page>-open-light.png` and `<page>-open-dark.png` for seven pages: Dropdown Menu (with the "Invite users" submenu open), Select, Dialog, Alert Dialog, Sheet, Tooltip and Toast.
  - Each is opened by pointer events through the public API: a click on the trigger, a hover for the tooltip and the submenu.
  - The renderer then runs 800 ms of frames, so timers, transitions and animations settle before the picture is taken.
  - Triggers are looked up among shown elements only, because the other theme's panel is `display: none`.
- **Result:** all seven open in both themes; none failed to open headlessly. I looked at the pictures:
  - Dropdown light and dark: the sub-trigger has `bg-accent` and the chevron; the sub-content has the content classes with `shadow-lg`; only the chosen radio row shows its dot, at `left-2`.
  - Select: item-aligned, the first option over the trigger because no value is chosen.
  - Tooltip dark, Dialog light, Alert Dialog dark, Sheet dark and Toast light also look right.
- **Verification:**
  - `div.py cargo --windows gallery-nav run -p components-gallery -- F:\div-out\components\open-pictures`: 56 PNGs (42 at rest, 14 open).
  - `test -p components-gallery`: 9 passed.
- **Needs census:** no.
