# Chart dashboard, 25 December 2026

- What: `examples/rust/chart-dashboard`, an app with an area, a bar, a line and a donut chart as inline `<svg>` from its own `chart` module. Value and category axes, a legend that switches series, a tooltip at the pointer or the arrow keys, charts that follow their card's width (`ResizeObserver`), eased changes (`request_animation_frame`, none with reduced motion), and system, light and dark themes through `var()`.
- `view!`: `style:left`, `right`, `top`, `bottom`, `shape-margin` and every property whose value type has no conversion of its own (`visibility`, `fill`, `grid-template-columns`, ...) now take text that follows signals. Before, such an expression did not compile.
- Evidence: `cargo test -p chart-dashboard` reads pixels at values that the axis labels give, and drives pointer, keys, legend, viewport width and color scheme. `cargo test -p divui --test view_attributes` for `view!` (CSSOM: a declaration is parsed with its property's grammar). There is no Chrome capture of this page, so its pixels are not compared with Chrome.
- Verify: `cargo run -p chart-dashboard` writes a light and a dark PNG; with `--features windows` or `linux` it opens a window.
- Gaps: Div paints no SVG `<text>` yet, so the axis labels are HTML beside the drawing (owner: SVG). Shapes in this app have no client rect (owner: SVG). Scroll bars stay light under `color-scheme: dark` (owner: paint). The Recharts port in `sample-charts` is not mounted.
- Clean-up: `examples/rust/charts` is an older, smaller example of the same kind; the list of converted types in `div-macros` could come from the property schema.
- Needs census: no (example and macro only).

## Sources

Original work.
