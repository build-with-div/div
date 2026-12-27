# Positioned boxes in grids, and widths from atomic inlines (25 December 2026)

- A grid container places the positioned boxes it holds in its padding box; a placement line replaces that side. It used the content area.
- Static positions of its own children use the same area; a grid that holds no absolute boxes uses its content box. Descendants keep their own parent's static position.
- Fixed boxes inside an absolute box are now laid out by a transformed grid or flex container. They had no box.
- An atomic inline item always stores its content-box size. Flex and orthogonal ones stored the border box, so wrappers counted padding and border twice; tables counted margins twice.
- Also: percentage padding of inline grids, table `min-width`/`max-width` with `content-box`, the padding-and-border floor, inline-grid baselines, and static positions in right-to-left blocks.
- Evidence: `tools/qualification/capture_box_layout_oracle.py`, pinned Chrome, two equal runs per page. Verify: `cargo test -p divui --features async --test box_layout_oracle`.
- Named gap: vertical table cells. For a 52x22 box in a vertical line, Chrome's cell is 52x22 and Div's 42x26.
- Named gap: vertical inline grids. With 20x10 content and 32x12 edges, Chrome gives 52x22 and Div 52x32.
- Named gap: a text input at `font-size: 0` is 0.171875px too low on the baseline; the capture aligns inputs and selects to the top.
- Named gap: subgrid is missing, and several subgrid pages differ more than before. Baseline alignment pages with nested grids do too, by up to 256 pixels at 1x.
