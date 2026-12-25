# Gallery: the more-components sections registered (components, 25 December 2026)

- **Registered:** the gallery now lists 42 components. New since this change: Accordion, Aspect Ratio, Breadcrumb, Collapsible, Form, Kbd, Navigation Menu, Pagination, Resizable, Scroll Area, Sidebar, Slider, Spinner, Toggle and Toggle Group. Each has its root `data-slot` checked by `every_component_shows_in_both_themes`. These sections were written on big/more-components; Form's section is from 94a4e02f.
- **Card:** the page now also shows the title limited to two lines (big/text-clamp's `card::section`).
- **Fixed test:** `tests/card_section.rs` expected `LineClamp::Lines(2)`. Tailwind's `line-clamp-2` is `-webkit-line-clamp: 2` in a `-webkit-box`, which Div computes as `LegacyLines(2)`, so the test now expects that.
- **Verify:** `div.py cargo --windows gallery-nav test -p components-gallery`: 9 + 1 passed. `run -p components-gallery` rendered every page.
