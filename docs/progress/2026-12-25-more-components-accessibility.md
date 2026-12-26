# 2026-12-25 — accessibility handoff

- Added explicit platform roles, live status, control relationships, and available value reporting via public `divui` APIs, alongside the components' ARIA attributes.
- Added accessible names to icon-only controls and named toggle groups. A keyboard-entered navigation panel no longer keeps its hover-dismiss timer armed.
- Windows: `cargo check -p div-components`; four targeted integration binaries, 18 passing (including platform tree assertions for Slider and Spinner, native Scroll Area keyboard and drag, Spinner reduced motion). Nine targeted accordion/slider/toggle unit tests passed in their respective runs.
- Existing Windows `divui` oracles for aspect ratio and keyboard scrolling: 3 passed. No new Chrome captures, full suite, Linux, or real assistive-technology run.
- Remaining platform gap: the accessibility mapper does not expose general ARIA expanded/pressed/current state or the custom slider/splitter's numeric actions; these need the engine's ARIA work. Do not treat a DOM attribute test as a screen-reader test.
- No engine or default stylesheet changes. Existing pages not using these components do not need the pixel census for this work; new gallery sections have no exact replay yet.
- Sources: original component logic from HTML/CSS specifications and WAI-ARIA APG patterns; appearance inputs M0001 and M0012.
