#!/usr/bin/env python3
"""Record what pinned Chromium's container query lengths come to.

`cqw`, `cqh`, `cqi`, `cqb`, `cqmin` and `cqmax` (CSS Conditional Rules 5,
"Container Relative Lengths") in sizes, edges, fonts, tracks and
calculations: in containers of both types, inside each other, in vertical
writing modes and without a container. Also the flow-relative names of
`contain-intrinsic-*` (CSS Sizing 4) and `overflow` (CSS Overflow 3). The
trees are plain boxes without text, in the format of `grid-layout-v1`:

    python3 tools/qualification/capture_container_units_oracle.py --chrome <pinned chrome>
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
grids.FIXTURES = ROOT / "tests/fidelity/fixtures/container-units-v1"
# The part of the 640x480 window that is left for the page. Lengths without a
# container are relative to it.
grids.HEIGHT = 360
add = grids.add

UNITS = ["cqw", "cqh", "cqi", "cqb", "cqmin", "cqmax"]
CONTAINERS = {
    "inline": "container-type: inline-size; width: 300px; height: 120px",
    "size": "container-type: size; width: 300px; height: 120px",
    "none": "width: 300px; height: 120px",
    "named": "container: card / size; width: 210px; height: 90px",
    "padded": "container-type: size; width: 300px; height: 120px; box-sizing: border-box; padding: 10px 20px; border: 5px solid black",
    "scrolls": "container-type: size; width: 300px; height: 120px; overflow: scroll",
    "vertical": "container-type: size; writing-mode: vertical-rl; width: 300px; height: 120px",
    "vertical-inline": "container-type: inline-size; writing-mode: vertical-rl; width: 300px; height: 120px",
    "fraction": "container-type: size; width: 300.4px; height: 120.7px",
    "empty": "container-type: size",
    "percent": "container-type: inline-size; width: 47%; height: 30%",
}
OUTER = "container-type: size; width: 500px; height: 350px"
for kind, container in CONTAINERS.items():
    for unit in UNITS:
        child = [f"width: 10{unit}; height: 7.5{unit}"]
        add(f"{kind}-{unit}", [container, child])
        add(f"{kind}-inside-{unit}", [OUTER, [container, child]])
        add(f"{kind}-writing-{unit}", [container, [f"writing-mode: vertical-lr; width: 10{unit}; height: 7.5{unit}"]])
for kind in ["inline", "size", "none"]:
    for number, style in enumerate([
        "width: 50cqw; padding: 1cqw 2cqh 3cqi 4cqb; margin: 1cqmin 2cqmax; border: 1cqw solid black",
        "width: calc(100cqw - 20px); height: calc(10cqi + 1%)",
        "width: min(50cqi, 200px); height: clamp(10px, 5cqw, 40px)",
        "font-size: 10cqw; width: 2em; height: 1em",
        "position: relative; left: 5cqw; top: 5cqh; width: 10px; height: 10px",
        "width: 100cqi; aspect-ratio: 4; max-width: 60cqw",
        "width: 10cqw; height: 10px; transform: translate(10cqw, 5cqi)",
        "line-height: 10cqw; width: 10px; height: 1lh",
        "--size: 20cqw; width: var(--size); height: var(--size)",
        "container-type: size; width: 50cqw; height: 50cqh",
        "width: 1CQW; height: 1Cqh",
        "width: -10cqw; height: 10cqw",
    ]):
        add(f"{kind}-use-{number}", [CONTAINERS[kind], [style, ["width: 10cqw; height: 5cqh"]]])
    add(f"{kind}-tracks", [CONTAINERS[kind], ["display: grid; grid-template-columns: 10cqw minmax(20cqi, 1fr); gap: 2cqw", ["height: 10px"], ["height: 5cqw"]]])
    add(f"{kind}-flex", [CONTAINERS[kind], ["display: flex; gap: 2cqi", ["flex: 0 0 30cqw; height: 10px"], ["flex: 1; height: 10px"]]])
    add(f"{kind}-between", [CONTAINERS[kind], ["width: 50px; height: 50px", ["width: 10cqw; height: 10cqh"]]])
    add(f"{kind}-contents", [CONTAINERS[kind], ["display: contents; container-type: size", ["width: 10cqw; height: 10cqh"]]])
    add(f"{kind}-inline-box", [CONTAINERS[kind], ["display: inline; container-type: size", ["display: inline-block; width: 10cqw; height: 10cqh"]]])
    add(f"{kind}-abspos", [CONTAINERS[kind], ["position: absolute; width: 10cqw; height: 10cqh"]])
    add(f"{kind}-fixed", [CONTAINERS[kind], ["position: fixed; width: 10cqw; height: 10cqh"]])
    add(f"{kind}-chain", [CONTAINERS[kind], ["container-type: inline-size; width: 50cqw", ["container-type: inline-size; width: 50cqw", ["width: 50cqw; height: 50cqw"]]]])

for mode in ["horizontal-tb", "vertical-rl", "vertical-lr"]:
    for number, style in enumerate([
        "contain: size; contain-intrinsic-inline-size: 50px; contain-intrinsic-block-size: 30px",
        "contain: size; contain-intrinsic-inline-size: 50px",
        "contain: size; contain-intrinsic-width: 40px; contain-intrinsic-inline-size: 50px",
        "contain: size; contain-intrinsic-inline-size: 50px; contain-intrinsic-width: 40px",
        "contain: inline-size; contain-intrinsic-inline-size: 50px; contain-intrinsic-block-size: 30px",
        "contain: size; contain-intrinsic-block-size: auto 30px; contain-intrinsic-inline-size: none",
    ]):
        add(f"intrinsic-{mode}-{number}", ["width: 300px; height: 200px", [f"writing-mode: {mode}; float: left; {style}", ["width: 70px; height: 60px"]]])
    for number, style in enumerate([
        "overflow-inline: scroll", "overflow-block: scroll", "overflow-inline: scroll; overflow-block: hidden",
        "overflow: scroll; overflow-inline: hidden", "overflow-inline: hidden; overflow-x: scroll; overflow-y: scroll",
    ]):
        add(f"overflow-{mode}-{number}", [f"writing-mode: {mode}; width: 100px; height: 80px; {style}", ["width: 100%; height: 100%"]])

if __name__ == "__main__":
    raise SystemExit(grids.main())
