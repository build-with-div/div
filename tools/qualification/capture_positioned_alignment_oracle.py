#!/usr/bin/env python3
"""Record how pinned Chromium aligns absolutely positioned boxes.

`justify-self` and `align-self` of a box between two insets (CSS Positioned
Layout 3, section 4), in containing blocks that are blocks, flex containers
and grids, with automatic and definite sizes, margins, both directions and
vertical writing modes. The trees are plain boxes without text, in the format
of `grid-layout-v1`:

    python3 tools/qualification/capture_positioned_alignment_oracle.py --chrome <pinned chrome>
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
grids.FIXTURES = ROOT / "tests/fidelity/fixtures/positioned-alignment-v1"

CONTAINERS = {
    "block": "display: block",
    "rtl": "display: block; direction: rtl",
    "vertical": "display: block; writing-mode: vertical-rl",
    "flex": "display: flex; justify-content: end; align-items: end",
    "grid": "display: grid; justify-items: end; align-items: end",
}
VALUES = [
    "normal", "stretch", "start", "center", "end", "self-start", "self-end", "flex-end",
    "baseline", "last baseline", "safe center", "unsafe end",
]
BOX = "width: 300px; height: 200px; position: relative; padding: 5px 7px 9px 11px; border: 2px solid black"
CHILD = ["width: 40px; height: 30px"]


def add(name: str, container: str, style: str, *children: list) -> None:
    grids.add(name, [f"{container}; {BOX}", [f"position: absolute; {style}", *children]])


for kind, container in CONTAINERS.items():
    for value in VALUES:
        name = value.replace(" ", "-")
        both = f"justify-self: {value}; align-self: {value}"
        add(f"{kind}-auto-{name}", container, f"inset: 10px 20px 30px 40px; {both}", CHILD)
        add(f"{kind}-size-{name}", container, f"inset: 10px 20px 30px 40px; width: 60px; height: 50px; {both}")
        add(f"{kind}-between-{name}", container, f"inset: 10px 20px 30px 40px; width: 290px; height: 200px; {both}")
        add(f"{kind}-outside-{name}", container, f"inset: -10px 20px 30px -40px; width: 340px; height: 210px; margin: 1px 2px 3px 4px; {both}")
        add(f"{kind}-wide-{name}", container, f"inset: 10px 20px 30px 40px; width: 400px; height: 260px; {both}")
    for number, style in enumerate([
        "inset: 10px 20px 30px 40px; margin: 3px 5px 7px 9px; justify-self: center; align-self: end",
        "inset: 10px 20px 30px 40px; margin: auto; justify-self: end; align-self: end",
        "inset: 10px 20px 30px 40px; margin: 0 auto; justify-self: end; align-self: center",
        "inset: 10px auto 30px 40px; justify-self: center; align-self: center",
        "inset: auto 20px 30px auto; justify-self: center; align-self: center",
        "inset: 10% 20% 30% 5%; justify-self: center; align-self: center",
        "inset: 0; place-self: center; padding: 3px; border: 1px solid black",
        "inset: 0; place-self: center; min-width: 70px; max-height: 20px",
        "inset: 0; place-self: center; writing-mode: vertical-rl; direction: rtl",
        "inset: 0; place-self: self-end; writing-mode: vertical-lr",
        "inset: 0; place-self: end; width: 50%; box-sizing: border-box; padding: 4px",
        "inset: 0; place-self: center; width: max-content; height: fit-content",
        "inset: 0; place-self: center; width: 100px; aspect-ratio: 2",
    ]):
        add(f"{kind}-more-{number}", container, style, CHILD)

if __name__ == "__main__":
    raise SystemExit(grids.main())
