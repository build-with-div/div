# Combobox trigger chevrons

- The Combobox trigger puts a decorative `ChevronsUpDown` after the label at half opacity. Its outline Button supplies the 16 × 16 size, no shrink, 12 px horizontal padding, and no pointer events. The gallery's Collapsible now uses the same glyph instead of a rotating single chevron.
- Evidence: the vendored shadcn Combobox demo and Button rules (M0001) and Lucide paths (M0012). The regression test checks the exact bounds and opacity, the label/icon order, and pointer hit testing with a negative control.
- The Combobox demo has no stored component accessibility case. Only `collapsible` and `collapsible_open` changed markup. Two offline captures with pinned Chrome 147 produced identical trees matching the stored ones. Full input SHA-256: `07f164893fac16432312af9dae1785383c0f2c237df27f2ab173c676374c3a78`; captured subset: `10877e460ca29d3a0c6f61199696419a01b9a32cef0dff2700cb24d35f3eb1da`.
- Verified on Windows and Linux: 33 tests per system across Combobox, icons, asset manifest, accessibility trees, component states, site page and gallery. Provenance and notices pass. The 640 v1 Lucide captures and the SVG paint v1 cases are unchanged.
- Headless light and dark gallery images show both arrows on the right, dimmer than the label, with the popup closed and open. No full census or WPT subset run; the rendered component output changed.
