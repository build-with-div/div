# 2026-12-25 — responsive sidebar

- Added a labeled desktop sidebar with controlled expansion, offcanvas and icon modes, plus a modal drawer on narrow viewports.
- Desktop and mobile share one subtree. A named trigger and Ctrl/Meta+B toggle it, and Escape closes the native dialog and restores focus.
- Evidence: APG Disclosure and Dialog (Modal), HTML dialog and CSS Media Queries; widths and shortcut from recorded configuration M0001, chevron M0012.
- Windows: `cargo check -p div-components`; `cargo test -p div-components --test navigation_components` (4 passed), including a live viewport change.
- Not included: state persistence, shadcn floating/inset variants and all optional rail/menu adornments. No Chrome capture or screen-reader run.
- Handed off a standalone gallery section; no shared renderer path changed.
