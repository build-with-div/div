# 2026-12-25 — navigation and display components

- Added Breadcrumb, Pagination, Kbd, Spinner, and Aspect Ratio with separate gallery sections.
- Evidence: HTML link types and the `kbd` element, WAI-ARIA `status` and `aria-current`, APG Breadcrumb, CSS Box Sizing Level 4 §4.2.
- Appearance inputs: recorded shadcn classes (M0001), existing Lucide icons (M0012).
- Windows: `cargo test -p div-components --test semantic_components` (5 passed).
- Links are native anchors; app routing remains the application's job. Ellipses use text rather than the icon. No pixel replay or screen-reader run.
- Census: no existing renderer path changed by these opt-in components.
