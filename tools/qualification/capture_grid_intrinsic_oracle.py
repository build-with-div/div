#!/usr/bin/env python3
"""Record how pinned Chromium sizes the columns of grids that are as wide as
their content.

Flexible, intrinsic and limited columns with items in one and several of them,
in grids of `min-content`, `max-content`, `fit-content` and definite width
(CSS Grid 2, sections 12.5 to 12.7). The trees have the format of
`grid-layout-v1`. An item's content is two floats, 60px and 80px wide, so its
min-content size is 80px and its max-content size 140px:

    python3 tools/qualification/capture_grid_intrinsic_oracle.py --chrome <pinned chrome>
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
grids.FIXTURES = ROOT / "tests/fidelity/fixtures/grid-intrinsic-v1"

CONTENT = [["float: left; width: 60px; height: 10px"], ["float: left; width: 80px; height: 10px"]]
COLUMNS = [
    "1fr 30px", "30px 1fr", "1fr 1fr", "1fr 2fr", "0.3fr 30px", "0.3fr 0.4fr",
    "minmax(20px, 1fr) 30px", "minmax(min-content, 1fr) 30px", "minmax(max-content, 1fr) 30px",
    "minmax(0, 1fr) auto", "1fr auto", "auto 1fr 30px", "1fr min-content", "1fr max-content",
    "minmax(auto, 50px) 30px", "fit-content(60px) 1fr", "fit-content(90px) auto", "auto auto",
    "min-content auto", "minmax(10px, max-content) 1fr", "repeat(auto-fill, 50px)",
    "repeat(auto-fit, minmax(50px, 1fr))",
]
WIDTHS = {
    "min": "width: min-content", "max": "width: max-content", "float": "float: left",
    "fit": "width: fit-content; max-width: 170px", "definite": "width: 90px",
    "least": "float: left; min-width: 250px",
}
ITEMS = {
    "span": [["grid-column: 1 / span 2", *CONTENT]],
    "all": [["grid-column: 1 / -1", *CONTENT]],
    "first": [["grid-column: 1", *CONTENT]],
    "both": [["grid-column: 1 / span 2", *CONTENT], ["grid-column: 2; width: 50px; height: 5px"]],
    "two": [["grid-column: 1; width: 70px; height: 5px"], ["grid-column: 2", *CONTENT]],
    "zero": [["grid-column: 1 / span 2; min-width: 0", *CONTENT]],
    "clip": [["grid-column: 1 / span 2; overflow: hidden", *CONTENT]],
    "fixed": [["grid-column: 1 / span 2; width: 120px; height: 10px"]],
    "least": [["grid-column: 1 / span 2; min-width: 100px", *CONTENT]],
    "gap": [["grid-column: 1 / span 2; margin: 0 5px", *CONTENT], ["height: 5px"]],
}

for number, columns in enumerate(COLUMNS):
    for width_name, width in WIDTHS.items():
        for item_name, items in ITEMS.items():
            gap = "; column-gap: 7px" if item_name == "gap" else ""
            grids.add(
                f"{number}-{width_name}-{item_name}",
                [f"display: grid; grid-template-columns: {columns}; {width}{gap}", *items],
            )

if __name__ == "__main__":
    raise SystemExit(grids.main())
