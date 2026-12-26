# 2026-12-25 — disclosure and value controls

- Added Accordion, Collapsible, Slider, Toggle and Toggle Group, with headless state and separate gallery sections.
- Behavior evidence: WAI-ARIA APG Accordion, Disclosure, Slider, Button and roving tabindex patterns; HTML Range State's step rounding.
- Appearance inputs: recorded shadcn class lists (M0001) and the existing Lucide icons (M0012).
- Windows: `cargo check -p div-components` and `cargo test -p div-components --test disclosure_controls` (5 passed).
- No visual or assistive-technology comparison. Disclosures retain child state while closed. Pointer and transition coverage is thin.
- Census: no shared renderer edits. New component appearances need their own gallery captures.
