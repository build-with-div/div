#!/usr/bin/env python3
"""Record how pinned Chromium sizes grid items with an aspect ratio.

Boxes with a preferred ratio, canvases with a natural one and items that hold
such canvases, in rows and columns of fixed and automatic size, with every
kind of preferred, minimum and maximum size (CSS Grid 2, sections 6.6 and
12.1; CSS Sizing 4, section 5). The trees have the format of `grid-layout-v1`;
a style that starts with `canvas 20x10;` belongs to a canvas of that natural
size:

    python3 tools/qualification/capture_grid_ratio_oracle.py --chrome <pinned chrome>
"""
from __future__ import annotations

import importlib.util
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location(
    "capture_grid_layout_oracle", ROOT / "tools/qualification/capture_grid_layout_oracle.py"
)
grids = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(grids)
grids.CASES.clear()
grids.FIXTURES = ROOT / "tests/fidelity/fixtures/grid-ratio-v1"

CREATE = "const element = document.createElement('div');"
ASSIGN = "tree[0]"
SELECT = "querySelectorAll('div')"
assert all(grids.SCRIPT.count(text) == 1 for text in (CREATE, ASSIGN, SELECT))
grids.SCRIPT = grids.SCRIPT.replace(
    CREATE,
    """const canvas = /^canvas (\\d+)x(\\d+);(.*)$/.exec(tree[0]);
    const element = document.createElement(canvas ? 'canvas' : 'div');
    if (canvas) [element.width, element.height] = [canvas[1], canvas[2]];""",
).replace(
    "cssText = tree[0]", "cssText = canvas ? canvas[3] : tree[0]"
).replace(SELECT, "querySelectorAll('div, canvas')")

OTHER = ["width: 30px; height: 60px"]
GRIDS = {
    "fixed": ("display: grid; float: left; grid-template: 100px / 160px", []),
    "rows": ("display: grid; float: left; grid-template-rows: 100px", []),
    "auto": ("display: grid; float: left; grid-template-columns: auto auto", [OTHER]),
    "wide": ("display: grid; width: 300px; height: 120px; grid-template-columns: auto 1fr", [OTHER]),
    "zero": ("display: grid; width: 0; grid-template-columns: auto auto", [OTHER]),
}
ITEMS = {
    "box": ("aspect-ratio: 2", []),
    "edges": ("aspect-ratio: 2; box-sizing: border-box; padding: 5px 7px; border: 2px solid black", []),
    "outer": ("aspect-ratio: 2; padding: 5px 7px; margin: 3px 4px", []),
    "content": ("aspect-ratio: 1", [["width: 130px; height: 10px"]]),
    "canvas": ("canvas 20x10; display: block", []),
    "square": ("canvas 20x10; display: block; aspect-ratio: 1", []),
    "holder": ("", [["canvas 20x10; display: block; height: 100%"]]),
}
ALIGNS = {
    "normal": "",
    "start": "place-self: start",
    "block": "align-self: stretch",
    "inline": "justify-self: stretch",
    "both": "place-self: stretch",
}
SIZES = [
    "", "height: 100%", "height: 50%", "height: 40px", "width: 50%", "width: 40px",
    "min-height: 60%", "min-height: 70px", "max-height: 30px", "min-width: 90px",
    "max-width: 15px", "height: 50%; width: 50%", "min-width: 0; height: 40px",
    "overflow: hidden; height: 40px",
]


def join(*styles: str) -> str:
    return "; ".join(style for style in styles if style)


for grid_name, (container, others) in GRIDS.items():
    for item_name, (item, children) in ITEMS.items():
        for align_name, align in ALIGNS.items():
            for number, size in enumerate(SIZES):
                grids.add(
                    f"{grid_name}-{item_name}-{align_name}-{number}",
                    [container, [join(item, align, size), *children], *others],
                )

# Items across the grid's writing mode, and grids in a vertical one.
for number, (container, item) in enumerate(
    (container, item)
    for container in (
        "display: grid; float: left; grid-template-rows: 100px",
        "display: grid; float: left; grid-template-columns: 100px",
        "display: grid; float: left; writing-mode: vertical-rl; grid-template-rows: 100px",
        "display: grid; float: left; writing-mode: vertical-lr; grid-template-columns: 100px",
    )
    for item in (
        "aspect-ratio: 2; height: 50%",
        "aspect-ratio: 2; width: 50%",
        "aspect-ratio: 2; writing-mode: vertical-rl; height: 50%",
        "aspect-ratio: 2; writing-mode: horizontal-tb; width: 50%",
        "canvas 20x10; display: block; height: 50%",
        "canvas 20x10; display: block; width: 50%",
        "canvas 20x10; display: block; place-self: stretch",
        "canvas 20x10; display: block; writing-mode: vertical-rl; place-self: stretch",
    )
):
    grids.add(f"mode-{number}", [container, [item]])

# Repeated columns of a grid that has a ratio itself.
for number, style in enumerate([
    "min-height: 60px", "height: 90px", "max-height: 80px", "min-height: 110px; max-width: 130px",
    "min-height: 60px; padding: 5px", "min-height: 60px; padding: 5px; box-sizing: border-box",
    "min-height: 60px; min-width: 120px", "width: 120px",
]):
    for ratio in ("1", "2"):
        for repeat in ("auto-fill", "auto-fit"):
            columns = f"grid-template-columns: repeat({repeat}, 50px)"
            for position in ("float: left", "position: absolute"):
                grids.add(
                    f"repeat-{number}-{ratio}-{repeat}-{position[:5]}",
                    [f"display: grid; {position}; aspect-ratio: {ratio}; {columns}; {style}", *[["height: 10px"]] * 3],
                )

# Which tracks are sized again once the other ones have sizes: items that wrap
# in the first width of a column, beside ones that widen it through a ratio.
WRAPS = ["", *[["float: left; width: 40px; height: 10px"]] * 3]
for number, items in enumerate([
    [["aspect-ratio: 2; grid-column: 1"], ["; ".join(["grid-column: 1; width: auto"]), *WRAPS[1:]]],
    [["aspect-ratio: 2; padding: 5px 7px; height: 100%"]],
    [["aspect-ratio: 2; padding: 5px 7px; height: 50%"]],
    [["aspect-ratio: 2; padding: 5px 7px; min-height: 80%"]],
    [["canvas 20x10; display: block; padding: 5px 7px; height: 100%"]],
    [["padding: 5px 7px; height: 100%", ["canvas 20x10; display: block; height: 100%"]]],
    [["padding: 5px 7px", ["canvas 20x10; display: block; height: 100%"]]],
    [["padding: 5px 7px", ["canvas 20x10; display: block; height: 100%"], ["float: left; width: 40px; height: 10px"], ["float: left; width: 40px; height: 10px"]]],
    [["aspect-ratio: 1; height: 100%", *WRAPS[1:]]],
    [["aspect-ratio: 1", *WRAPS[1:]]],
    [["aspect-ratio: 1; min-width: 0; height: 100%", *WRAPS[1:]]],
]):
    for grid_name, (container, others) in GRIDS.items():
        for rows in ("", "; grid-template-rows: minmax(20px, auto)", "; grid-template-rows: 1fr"):
            for width in ("", "; width: 100px"):
                if grid_name in ("fixed", "rows") and rows:
                    continue
                grids.add(
                    f"again-{number}-{grid_name}-{rows[-4:-1]}{width[-5:-2]}",
                    [container + rows + width, *items, *others],
                )

if __name__ == "__main__":
    raise SystemExit(grids.main())
