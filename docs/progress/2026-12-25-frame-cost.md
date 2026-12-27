# Frame cost (25 December 2026)

- `58909720` switched the gallery avatar to an image source that records vector SVG into the destination. The raw canvas coercion made damage unknown, so even a small edit replayed the viewport. SVG patches, seams and tiling now stay on the paint recorder. The later `31afd1c1` merge did the same thing when calling the number spinner even on ordinary text inputs; it now stays on the recorder too.
- Replacing nonempty leaf text with nonempty text keeps element selectors and `:empty` unchanged (Selectors Level 3 §6.6.5.3). Remove the intermediate parent recascades, without preserving removed handles or skipping the final cascade for real structural changes.
- Repaired unit-test access to the listener count and regenerated the v0.2 dependency policy.
- Windows release gallery `--frame-times`, two 60-frame medians with competing builds: controlled old/new paths in the same diagnostic binary gave switch raster 46.68/43.29 → 3.45/2.91 ms and title raster 43.46/42.44 → 6.70/6.61 ms. Title input was 126.44/115.73 → 0.16/0.16 ms; the two synchronous recascades took 126.19/115.48 ms before. Diagnostics are not shipped. Resizing still damages essentially the full viewport in this probe.

- Historical release probe (repaired module on both): switch raster at `3b9fb62a` was 4.61/4.04 ms, at `58909720` 43.26/44.07 ms. On the uninstrumented build after merging `eb7fdb76`, switch raster was 2.99/2.63 ms, title raster 5.98/6.13 ms, and title input 0.12/0.12 ms.
- After merge: 122 targeted integration tests and 8 focused unit tests passed, including exact fresh/retained SVG and source replay checks. Both new regression tests failed with the repairs removed and passed when restored. The listener compile and v0.2 generator check passed; `next` independently picked up the same listener and generated-file fixes.
- Known gaps: closed-select Up from no selection selects the last option (Chrome leaves it unselected); reproduced on `25e3308a` without this branch. The `css_images` and `css_backgrounds` subset attempt timed out in the WSL slot queue; no pixel-subset verdict. Census needed.

## Sources

Original work. Selectors Level 3 §6.6.5.3; Selectors Level 4 §4.5 (`:has()`).
