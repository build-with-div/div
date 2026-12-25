# Canvas Path2D from SVG path data — 25 December 2026

`Path2D::from_svg_path_data` shares SVG's parser and geometry conversion, including
its recovery at the first invalid segment. Canvas trace creation accepts `d`.
The `div-canvas` → `div-svg` edge uses the existing workspace crate and is recorded in all three lockfiles.

Windows `div-canvas --test path2d_svg`: passed. Platform-specific Chrome trace
captures for this constructor are not included. Existing paths are unchanged.

## Sources

Original work. HTML Canvas “Path2D objects”; SVG 2 §§9.3 and 9.5.
