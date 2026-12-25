# 25 December 2026 — Directional ellipsis

- Test the ellipsis end in all ten writing-mode/direction combinations. Select the overflow property on the inline axis. Keep an oversized first atomic inline so the clip, not the marker, cuts it off.
- Evidence: CSS Overflow 3 `text-overflow`; text-limits-v1 scans and box geometry from Chrome 147.0.7727.50.
- Linux (via build kit): `test -p divui --features testing --test text_limits` (6 passed). Windows ran the directional test before the clipping change; no full suite or census. Needs census: yes, line paint and atomic inline geometry.
- Gaps: scrollable overflow and form-control ellipsis have not been implemented here; this does not qualify mixed-direction shaping and all descendant/decoration cases.

## Sources

Original work.
