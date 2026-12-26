# 2026-12-25 — resizable panes and scroll area

- Added a nestable split layout with a named ARIA separator, pointer dragging, keyboard sizing, and optional collapse/restore.
- Scroll Area keeps native scrolling and focus, with observed content/viewport measurements for overlay scrollbar sizing and pointer dragging.
- Evidence: APG Window Splitter, CSS Overflow §3.1, CSSOM View scroll offsets; appearance inputs M0001.
- Windows: `cargo check -p div-components`; `cargo test -p div-components --test layout_controls` (2 passed). Tests mount the independent gallery sections.
- Follow-up: multi-panel constraints within one split, pointer/RTL and overlay visibility coverage, no gallery pixel replay.
