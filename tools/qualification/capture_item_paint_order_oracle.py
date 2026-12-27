#!/usr/bin/env python3
"""Record in which order pinned Chromium paints the children of grids and flex
containers.

Two or three children of the same size lie on each other: items, positioned
items and absolutely positioned boxes, with and without `order`, whose
containing block is the container or an ancestor of it (CSS Grid 2, section
6.3; CSS Flexbox 1, section 5.4). A result is the index of the box at one
point, in document order and counted from the container:

    python3 tools/qualification/capture_item_paint_order_oracle.py --chrome <pinned chrome>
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
grids.FIXTURES = ROOT / "tests/fidelity/fixtures/item-paint-order-v1"

RESULT = grids.SCRIPT[grids.SCRIPT.index("  return JSON.stringify(") :]
grids.SCRIPT = grids.SCRIPT.replace(
    RESULT,
    """  const top = document.elementFromPoint(20, 20);
  return JSON.stringify([...wrapper.querySelectorAll('div')].indexOf(top));
})()""",
)

SIZE = "width: 40px; height: 40px"
CONTAINERS = {
    "grid": f"display: grid; {SIZE}",
    "flex": f"display: flex; {SIZE}",
    "grid-relative": f"display: grid; position: relative; {SIZE}",
    "flex-relative": f"display: flex; position: relative; {SIZE}",
    "flex-reverse": f"display: flex; flex-direction: row-reverse; {SIZE}",
    "block": SIZE,
}
KINDS = {
    "abs": f"position: absolute; {SIZE}",
    "rel": f"position: relative; {SIZE}",
    "item": SIZE,
}

for container_name, container in CONTAINERS.items():
    # Every child lies in the first cell, or starts at the same edge.
    flex = container_name.startswith("flex")
    place = {
        "grid": "; grid-area: 1 / 1",
        "flex": "; flex: none; margin-right: -40px",
        "bloc": "; margin-bottom: -40px",
    }[container_name[:4]]
    if container_name == "flex-reverse":
        place = "; flex: none; margin-left: -40px"
    for first in KINDS:
        for second in KINDS:
            for orders in ((None, None), (1, None), (None, 1), (-1, None), (None, -1), (1, 2), (2, 1)):
                children = []
                for kind, order in zip((first, second), orders):
                    style = KINDS[kind] + ("" if kind == "abs" else place)
                    if kind == "abs" and container_name.startswith("grid"):
                        style += place
                    children.append([style + ("" if order is None else f"; order: {order}")])
                name = "".join("n" if order is None else str(order) for order in orders)
                grids.add(f"{container_name}-{first}-{second}-{name}", [container, *children])
    # The positioned box is inside another item.
    for first, second in (("abs", "rel"), ("rel", "abs")):
        for orders in ((0, 0), (1, 0), (0, 1)):
            children = []
            for index, (kind, order) in enumerate(zip((first, second), orders)):
                inner = [f"position: absolute; {SIZE}"]
                style = KINDS[kind] + ("" if kind == "abs" and flex else place) + f"; order: {order}"
                children.append([style, inner])
            grids.add(
                f"{container_name}-{first}-{second}-nested-{orders[0]}{orders[1]}",
                [container, *children],
            )

if __name__ == "__main__":
    raise SystemExit(grids.main())
