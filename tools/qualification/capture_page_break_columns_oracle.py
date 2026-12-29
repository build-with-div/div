#!/usr/bin/env python3
"""Record which break values end a column on the screen, in pinned Chromium.

Three boxes in three columns of 100px. `forced-`: they all fit in the first
column, so only a forced break moves one. `avoided-`: the third does not fit
and can't be cut, and an avoided break before it takes the second with it.
`inside-`: the second box holds two that do not both fit. Every value of `break-before`,
`break-after` and `break-inside`, and of their older names `page-break-*`.

    python3 tools/qualification/capture_page_break_columns_oracle.py --chrome <pinned chrome>
"""
from __future__ import annotations

import importlib.util
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location(
    "capture_grid_ratio_oracle", ROOT / "tools/qualification/capture_grid_ratio_oracle.py"
)
ratios = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ratios)
grids = ratios.grids
grids.CASES.clear()
grids.FIXTURES = ROOT / "tests/fidelity/fixtures/page-break-columns-v1"

COLUMNS = "columns: 3; column-gap: 0; column-fill: auto; width: 300px; height: 100px"
BREAKS = ("auto", "always", "page", "column", "left", "right", "recto", "verso", "avoid",
          "avoid-page", "avoid-column")
OLD = ("auto", "always", "left", "right", "avoid")


def boxes(height: int, *styles: str) -> list:
    return [COLUMNS] + [[f"height: {height}px; {style}"] for style in styles]


for side in ("before", "after"):
    for name, values in ((f"break-{side}", BREAKS), (f"page-break-{side}", OLD)):
        for value in values:
            style = f"{name}: {value}"
            styles = ("", style, "") if side == "before" else (style, "", "")
            grids.add(f"forced-{name}-{value}", boxes(20, *styles))
            styles = ("", "", style) if side == "before" else ("", style, "")
            whole = [f"break-inside: avoid; {style}" for style in styles]
            grids.add(f"avoided-{name}-{value}", boxes(40, *whole))
for name, values in (("break-inside", ("auto", "avoid", "avoid-page", "avoid-column")),
                     ("page-break-inside", ("auto", "avoid"))):
    for value in values:
        inner = [f"{name}: {value}", ["height: 40px"], ["height: 40px"]]
        grids.add(f"inside-{name}-{value}", [COLUMNS, ["height: 40px"], inner, ["height: 20px"]])

if __name__ == "__main__":
    raise SystemExit(grids.main())
