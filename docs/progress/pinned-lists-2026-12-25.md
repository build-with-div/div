# Pinned class lists: Select, menus, Tooltip (components, 25 December 2026)

The class lists of 24 December came from the newer registry page. Compared with the pinned files (shadcn@4.23.0, 96da9cc, MIT, under `tests/fidelity/components/reference/shadcn/ui`), these differed and now follow the pinned version:

- **Select trigger:** `w-fit` (the trigger used to stretch to its parent when the page gave no width). `[&_svg:not([class*='text-'])]:text-muted-foreground` now mutes the chevron as well as its `opacity-50`.
- **Select item:** the same muted-svg class mutes the check. The indicator is `data-slot="select-item-indicator"`, without the menus' `pointer-events-none`.
- **Select viewport:** Radix's viewport has no `data-slot`; the extra `select-viewport` is gone.
- **Menu indicators:** no `data-slot` (it was `item-indicator`).
- **Menu sub-triggers:** no `data-variant` and no `data-[disabled]:opacity-50` (the dropdown, context menu and menubar sub-triggers have neither).
- **Tooltip:** `rounded-md` is `calc(var(--radius) * 0.8)`, 8px, not the radius less 2px. On the `asChild` path the child keeps its own slot (props on the child win in Radix's merge), so no `tooltip-trigger` there.
- **Toast:** its extras against the pinned `sonner.tsx` stay a named gap.
- **Verify:** `div.py cargo --windows gallery-nav test -p div-components --lib -- select tooltip dropdown`: 42 passed. The full crate run before the new tests: 228 passed, 3 ignored.
