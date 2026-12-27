# 2026-12-25 — navigation menu

- Added labeled disclosure navigation with ordinary links, shared-open state, focus movement, Escape dismissal/restoration, outside dismissal and optional hover activation.
- Evidence: WAI-ARIA APG Disclosure Navigation Menu example; visual inputs M0001 and M0012.
- Windows: public `navigation_components` test enters a panel with arrows and leaves with Escape (1 passed at this checkpoint).
- Shared anchoring and per-item anchoring are supported. Animated viewport/motion and the indicator are not implemented; hover and pixels were not compared against shadcn.
