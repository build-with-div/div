# Frame cost (25 December 2026)

- `58909720` switched the gallery avatar to an image source that records vector SVG into the destination. The raw canvas coercion made damage unknown, so even a small edit replayed the viewport. SVG patches, seams and tiling now stay on the paint recorder. The later `31afd1c1` merge did the same thing when calling the number spinner even on ordinary text inputs; it now stays on the recorder too.
- Replacing nonempty leaf text with nonempty text keeps element selectors and `:empty` unchanged (Selectors Level 3 §6.6.5.3). Remove the intermediate parent recascades, without preserving removed handles or skipping the final cascade for real structural changes.
- Repaired unit-test access to the listener count and regenerated the v0.2 dependency policy.
- Windows release gallery `--frame-times`, two 60-frame medians with competing builds: controlled old/new paths in the same diagnostic binary gave switch raster 46.68/43.29 → 3.45/2.91 ms and title raster 43.46/42.44 → 6.70/6.61 ms. Title input was 126.44/115.73 → 0.16/0.16 ms; the two synchronous recascades took 126.19/115.48 ms before. Diagnostics are not shipped. Resizing still damages essentially the full viewport in this probe.

## Sources

Original work. Selectors Level 3 §6.6.5.3; Selectors Level 4 §4.5 (`:has()`).
