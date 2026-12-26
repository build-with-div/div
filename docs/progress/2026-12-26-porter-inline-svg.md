# WPT porter: inline SVG as real SVG elements (26 December 2026)

Lane: fidelity. Branch `fidelity/porter-inline-svg`, based on `e904ae80`.

## Problem

`tools/wpt/port_wpt.py` lowered inline SVG into HTML boxes: the outer `svg`
became a transparent replaced canvas with porter-computed sizes, `rect` and
rectilinear `path` became absolutely positioned boxes with a background,
`text` a positioned block, `g` a `display: contents` box, and `use`/`defs`
with `display: contents` were resolved by the porter. Div's own SVG paint
never saw these pages.

## Change

- The outer `svg` and all its content are created with
  `Engine::create_foreign_element(Namespace::Svg, …)` through new fixture
  methods in `tests/fidelity/pixel-compare/src/main.rs`
  (`create_svg_element`, `create_text_node`, `set_author_declaration`,
  `set_attribute_ns`). Names get their SVG case back (HTML Standard
  13.2.6.5 tables: `viewBox`, `foreignObject`, `clipPath`, …); `xlink:*` and
  `xml:*` attributes go through `set_attribute_ns`.
- SVG content keeps no typed (snapshot) styles: its cascaded declarations go
  through the engine's author cascade in cascade-priority order, so they
  outrank presentation attributes and the engine inherits the rest. The outer
  `svg` keeps the typed box styles every element gets, plus author
  declarations for SVG paint properties and for properties its own
  presentation attributes would otherwise outrank (for example CSS
  `width: auto` over `width="100"`).
- Character data in SVG content becomes engine text nodes; `foreignObject`
  content is ported as HTML again.
- The parser now ends SVG content at an HTML start tag (`span`, `div`, …), as
  HTML's tree builder does.
- An element or attribute Div's SVG paint does not read stays in the page and
  gets a `// Named gap: …` comment in its builder.
- The SVG lowering branches are removed (no other page reached them; see the
  proof below). New tests: `tools/wpt/test_inline_svg_porter.py` (8);
  `test_sp19_closure.py` now asserts the SVG element instead of the canvas.

## Changed pages (47)

List: `tools/wpt/inline_svg_ids.json` (also `F:/div-out/fidelity/lost-work/svgport-ids.txt`).
41 census builders (8 modules) and 6 css_grid coverage builders. A page is
in the list when its frozen template parses to a tree with an `svg` element
(`port_wpt._has_inline_svg`); SVG images in `data:` URLs are not inline SVG.
To count them separately in results, select these ids, for example
`subset.py <task> --tests-file <list>` or filter a census report by the ids
in the JSON file.

Census builders were spliced with `splice_text_port.prepare_changes(…,
preserve_templates=True)` (templates, the Chrome input, unchanged), with
`--paint-layers` exactly for the 17 pages whose committed builder already had
paint-layer output. The css_grid builders were replaced in place in their
committed part files: `port_coverage_area.py` no longer reproduces the
committed css_grid parts with the base porter (its `--check` reports all six
parts stale), so a whole-area regeneration would have changed 54 other
builders.

Not re-ported: `wpt/html_dialog/fixed-position-child-with-fo-ancestor`
(inline SVG with a foreignObject). Its WPT directory `html/` is not in the
local WPT copy, and no download was allowed. It keeps the old lowering.

## Proof that nothing else changed

- All 5,967 census-mapped builders were generated (without rustfmt) with the
  base porter and with the new one: exactly the 41 listed builders differ;
  21 errors on both sides, the same ones.
- Function-level comparison of every changed generated file against `HEAD~1`:
  the text outside builders is identical, and the changed builders are
  exactly the 41 census and 6 css_grid ones.
- No other css_grid page parses to any of the tags whose branches were
  removed (`svg rect g path text foreignobject defs use`).
- Data-repository ledgers (`text_ported_tests.json`, templates, report CSVs)
  are byte-identical after the splice.

## Named gaps

No element or attribute gap occurs in these pages (elements: svg, g, path,
rect, defs, text, tspan, use, foreignObject; `version`/`xmlns` are
non-visual). Behaviour gaps seen in the subset check, Chrome 147 frames vs
Div:

1. Paint, `crates/div-paint/src/svg/mod.rs` `paint_inline_svg`: the outer
   `svg` clips its content on both axes when either overflow axis is not
   `visible`, and ignores `overflow-clip-margin` and `contain: paint`. Chrome
   clips per axis, extends the clip by the margin, and clips for paint
   containment. Pages: overflow-clip-margin-svg,
   overflow-clip-x-visible-y-svg, overflow-clip-y-visible-x-svg,
   paint-containment-svg, rounded-overflow-clip-visible,
   rounded-overflow-visible-clip.
2. Engine, `crates/div-engine/src/svg_presentation.rs` `natural_size`:
   `width="100" height="0" viewBox="0 0 1 1"` with CSS `width/height: auto`
   gives Div a 100x0 box; Chrome draws 100x100. Page:
   svg-intrinsic-size-007.tentative.
3. Layout (replaced sizing) of an outer `svg` whose only natural data is a
   `viewBox` ratio: nothing drawn in block flow (Chrome: 760x380 at 800x600,
   aspect-ratio-intrinsic-size-007-ref), as a column flex item with
   `align-items: flex-start` (Chrome 100x100, svg-root-as-flex-item-004,
   -005), with `contain: size; contain-intrinsic-size: 60px` (Chrome 60x60,
   nested-flexbox-image-percentage-max-height-computes-as-none); inside a
   fixed-size inline-block it is the right size but 11px lower than Chrome
   (intrinsic-ratio-replaced-box-sizing).
4. SVG paint and `display: contents` (CSS Display 3, section 2.7): Chrome
   unwraps `display: contents` on `g`, `use`, `tspan` and inner `svg` and
   renders nothing for it on `text` and the outer `svg`; Div's SVG paint
   treats it as a rendered element. Page: display-contents-svg-elements.

The old porter's lowering made these pages exact by working around these
gaps; they are now visible.

## Verification

- `python tools/wpt/test_inline_svg_porter.py`: 8 passed.
- `python -m unittest test_sp19_closure test_sp20_closure test_sp18_closure
  test_renderer_generality test_dialog_porter` (in `tools/wpt`, with
  `CHROMIUM_WPT_ROOT` set to the local WPT copy and the pinned data ledgers
  restored): all passed (`test_sp20_closure` test 30 needed
  `pixel_comparison/results/summary.json` restored first).
- `rustfmt --edition 2021 --check tests/fidelity/pixel-compare/src/main.rs`
  (WSL): clean.
- `cargo check -p pixel-compare` was refused by the build kit on Windows
  (19 GB); the subset check below built pixel-compare with these pages.
- Subset check (not a census result):
  `python subset.py fid-svgport --base e904ae80 --tests-file
  F:/div-out/fidelity/lost-work/svgport-ids.txt --show 60` on commit
  `d55921b5`; all 47 ids known; exit 1.

| Profile | Base exact / different | Head exact / different |
| --- | --- | --- |
| desktop-1280x720@1.25 | 41 / 6 | 32 / 15 |
| desktop-1920x1080@1.5 | 43 / 4 | 33 / 14 |
| legacy-800x600@1 | 47 / 0 | 34 / 13 |
| mobile-375x667@2 | 45 / 2 | 33 / 14 |

  46 rows lost exact and 5 got worse, all on the pages under gaps 1 to 4; 2
  rows became exact (border-image-repeat-1-ref at 1.25, svg-with-transform at
  1.5) and 1 improved (svg-with-transform at 1.25). No errors.

Needs census: yes; it changes 47 builders' pixels.

## Clean-up

- Whitespace-only text between SVG text children may be dropped by the
  porter's general whitespace filter before SVG text sees it.
- `font-size` declared on SVG elements is not threaded into the typed styles
  of HTML inside a `foreignObject`.
- `xmlns` attributes are stored without the XMLNS namespace (Div's
  `AttributeNamespace` has none); no pixel effect.
- The html_dialog page above needs a re-port where the WPT `html/` directory
  is available.

## Sources

Original work. Name tables and the breakout tag list follow the HTML
Standard, section 13.2.6.5; expected pixels are the pinned Chrome 147 frames
the subset check reads.
