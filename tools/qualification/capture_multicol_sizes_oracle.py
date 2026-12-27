#!/usr/bin/env python3
"""Record the sizes and baselines of multi-column boxes, in pinned Chromium.

Three groups of trees. `size-`: containers as wide (or, with vertical lines, as
high) as their smallest and largest content; the second box is the container.
`baseline-`: a grid with a box beside a multi-column item, aligned to its first
or last baseline; the second box is the one beside it. `vertical-`: block-level
boxes with vertical lines inside a horizontal block. Inline blocks stand for
words, because fonts differ between systems.

    python3 tools/qualification/capture_multicol_sizes_oracle.py --chrome <pinned chrome>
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
grids.FIXTURES = ROOT / "tests/fidelity/fixtures/multicol-sizes-v1"
add = grids.add

SQUARE = ["display: inline-block; width: 1em; height: 1em; line-height: 0"]
AVOID = "break-inside: avoid; break-before: column; break-after: column"


def block(size: int, style: str = "", lines: int = 3) -> list:
    return [f"font-size: {size}px; {style}"] + [["display: block", SQUARE]] * lines


def words(*sizes: int) -> list:
    return [[f"display: inline-block; width: {size}px; height: {size}px"] for size in sizes]


SPANNER = ["column-span: all"] + [["display: block", SQUARE]] * 2
CONTENTS = {
    "30-10-20": [block(30, AVOID), block(10, AVOID), block(20, AVOID)],
    "10-30-20": [block(10, AVOID), block(30, AVOID), block(20, AVOID)],
    "20-10-40": [block(20, AVOID), block(10, AVOID), block(40, AVOID)],
    "one-four": [block(20, AVOID, 1), block(10, AVOID, 4)],
    "padding": [block(10, AVOID + "; padding-top: 40px"), block(10, AVOID), block(10, AVOID)],
    "spanner-middle": [block(30, AVOID), SPANNER, block(10, AVOID), block(20, AVOID, 1)],
    "spanner-end": [block(30, AVOID), block(10, AVOID), SPANNER],
    "spanner-wide": [block(10, AVOID), ["column-span: all"] + words(150, 20)],
    "spanner-only": [SPANNER],
    "words": words(20, 30, 10, 20, 40, 15),
    "word": words(20),
    "empty": [],
    "floats": [
        ["float: left; width: 30px; height: 30px"],
        ["float: left; width: 30px; height: 30px"],
        block(10),
    ],
}
COLUMNS = {
    "3": "columns: 3",
    "2-gap": "columns: 2; column-gap: 5px",
    "40px": "column-width: 40px",
    "40px-3": "columns: 3 40px",
    "10px": "column-width: 10px",
    "10px-3-gap": "columns: 3 10px; column-gap: 7px",
    "0": "column-width: 0",
}
MODES = ("horizontal-tb", "vertical-rl", "vertical-lr")

for mode in MODES:
    for content, children in CONTENTS.items():
        for count, columns in COLUMNS.items():
            for size in ("min-content", "max-content"):
                add(
                    f"size-{mode}-{size}-{content}-{count}",
                    [
                        f"display: flow-root; writing-mode: {mode}; inline-size: 300px",
                        [f"inline-size: {size}; padding: 3px; {columns}; font-size: 20px"]
                        + children,
                    ],
                )
        for baseline in ("first", "last"):
            add(
                f"baseline-{mode}-{baseline}-{content}",
                [
                    f"display: grid; grid-auto-flow: column; inline-size: 300px; line-height: 0;"
                    f" writing-mode: {mode}; align-items: {baseline} baseline",
                    ["font-size: 20px", SQUARE],
                    ["columns: 3; font-size: 20px; padding: 2px 3px 4px 5px"] + children,
                ],
            )

BOX = ["width: 30px; height: 40px"]
FLOAT = ["float: left; width: 30px; height: 40px"]
for display in ("block", "flow-root", "flex", "grid", "table"):
    for mode in MODES[1:]:
        for content, children in {
            "box": [BOX],
            "float": [FLOAT],
            "both": [FLOAT, BOX],
            "word": [["display: inline-block; width: 30px; height: 40px"]],
            "empty": [],
            "nested": [["display: flow-root", FLOAT]],
        }.items():
            for name, style in {
                "auto": "",
                "height": "height: 100px",
                "width": "width: 90px",
                "minimum": "min-width: 50px",
                "maximum": "max-width: 20px",
                "edges": "padding: 5px; border: 2px solid; margin: 3px 4px",
                "centered": "margin: auto",
            }.items():
                add(
                    f"vertical-{display}-{mode}-{content}-{name}",
                    [
                        "width: 300px",
                        [f"display: {display}; writing-mode: {mode}; {style}"] + children,
                        ["height: 5px"],
                    ],
                )

if __name__ == "__main__":
    raise SystemExit(grids.main())
