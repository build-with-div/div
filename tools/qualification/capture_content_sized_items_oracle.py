#!/usr/bin/env python3
"""Record boxes whose sizes come from content, in pinned Chromium.

Grid and flex items with `min-content`, `max-content` and `fit-content` as
width or limit, items that hold a box whose width follows from their height
through a ratio, canvases with percentages in automatic rows, canvases with
keywords and limits in blocks, boxes with a percentage height in containers of
automatic height, and absolutely positioned boxes with percentage padding or
vertical lines, and flex containers as wide as items with limits, margins and
padding. Inline blocks stand for words, because fonts differ between
systems.

    python3 tools/qualification/capture_content_sized_items_oracle.py --chrome <pinned chrome>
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
grids.FIXTURES = ROOT / "tests/fidelity/fixtures/content-sized-items-v1"
add = grids.add

WORD = "display: inline-block; vertical-align: top; width: 40px; height: 20px"
FLOAT = "float: left; width: 40px; height: 20px"
SMALL = ["width: 10px; height: 10px; flex: none"]
LOW = ["height: 10px"]

KEYWORDS = {
    "w-min": "width: min-content",
    "w-max": "width: max-content",
    "w-fit": "width: fit-content",
    "minw-min": "min-width: min-content",
    "minw-max": "min-width: max-content",
    "minw-fit": "min-width: fit-content",
    "maxw-min": "max-width: min-content",
    "maxw-max": "max-width: max-content",
    "maxw-fit": "max-width: fit-content",
}

# Items with a keyword in containers that are as wide as their content.
CONTAINERS = {
    "grid-auto": "display: grid; float: left; grid-template-columns: auto auto",
    "grid-min": "display: grid; float: left; grid-template-columns: min-content max-content",
    "grid-fr": "display: grid; width: 200px; grid-template-columns: 1fr 1fr",
    "grid-in-min": "display: grid; width: min-content",
    "grid-vertical": "display: grid; float: left; writing-mode: vertical-rl;"
    " grid-template-columns: auto auto",
    "row": "display: flex; float: left",
    "row-narrow": "display: flex; width: 50px",
    "row-wide": "display: flex; width: 200px",
    "column": "display: flex; flex-direction: column; float: left",
    "column-wide": "display: flex; flex-direction: column; width: 200px",
    "column-center": "display: flex; flex-direction: column; width: 200px; align-items: center",
    "block": "float: left",
    "block-min": "width: min-content",
    "block-max": "width: max-content",
}
COMBINED = {
    **KEYWORDS,
    "w-min-minw": "width: min-content; min-width: 60px",
    "w-max-maxw": "width: max-content; max-width: 60px",
    "w-max-padding": "width: max-content; padding: 0 5px; box-sizing: border-box",
    "w-min-both": "width: min-content; min-width: max-content",
    "w-max-both": "width: max-content; max-width: min-content",
    "w60-minmax": "width: 60px; min-width: max-content",
    "w60-maxmin": "width: 60px; max-width: min-content",
    "w-min-ratio": "width: min-content; aspect-ratio: 3; height: 20px",
}
CONTENT = {
    "floats": [[FLOAT], [FLOAT]],
    "words": [[WORD], [WORD]],
    "block": [["width: 40px; height: 20px"]],
}
for container, outer in CONTAINERS.items():
    for item, style in COMBINED.items():
        for content, boxes in CONTENT.items():
            add(
                f"keyword-{container}-{item}-{content}",
                [f"{outer}; line-height: 0", [style, *boxes], LOW],
            )

# Items that wrap in a column of a grid.
for name, tracks in {
    "fr": "1fr",
    "auto": "auto",
    "min": "min-content",
    "50": "50px",
    "100": "100px",
    "200": "200px",
    "fr-20": "minmax(0, 1fr) 20px",
}.items():
    for justify in ("stretch", "start", "center"):
        for item, style in {
            **KEYWORDS,
            "maxw-max-padding": "max-width: max-content; padding: 0 5px",
            "maxw-max-border-box": "max-width: max-content; padding: 0 5px;"
            " box-sizing: border-box",
            "maxw-max-margin": "max-width: max-content; margin: 0 5px",
            "minw-max-maxw": "min-width: max-content; max-width: 90px",
            "maxw-max-minw": "max-width: max-content; min-width: 130px",
        }.items():
            add(
                f"wrapping-{name}-{justify}-{item}",
                [
                    f"display: grid; width: 120px; grid-template-columns: {tracks};"
                    f" justify-items: {justify}; line-height: 0",
                    [style, [WORD], [WORD], [WORD]],
                    SMALL,
                ],
            )

# Items that wrap in a flex column, with an item below them.
for align in ("center", "start", "stretch"):
    for width, size in {
        "100": "width: 100px",
        "float": "float: left",
        "100-60": "width: 100px; height: 60px",
    }.items():
        for item, style in {
            "auto": "",
            "maxw-300": "max-width: 300px",
            "maxw-90": "max-width: 90px",
            "maxw-half": "max-width: 50%",
            "maxw-full": "max-width: 100%",
            "maxw-max": "max-width: max-content",
            "maxw-min": "max-width: min-content",
            "maxw-fit": "max-width: fit-content",
            "fit": "width: fit-content",
            "fit-maxw": "width: fit-content; max-width: 90px",
            "fit-minw": "width: fit-content; min-width: 120px",
            "max": "width: max-content",
            "max-maxw": "width: max-content; max-width: 90px",
            "minw-120": "min-width: 120px",
            "margin": "margin: 0 10px",
            "margin-fit": "margin: 0 10px; width: fit-content",
            "margin-auto": "margin: 0 auto",
            "padding": "padding: 0 10%",
            "padding-fit": "padding: 0 10px; width: fit-content",
            "full": "width: 100%",
        }.items():
            add(
                f"column-{align}-{width}-{item}",
                [
                    f"display: flex; flex-direction: column; align-items: {align};"
                    f" line-height: 0; {size}",
                    [style, [WORD], [WORD], [WORD], [WORD]],
                    SMALL,
                ],
            )

# Grid items that hold a box whose width follows from their height.
for width, size in {"0": "width: 0", "60": "width: 60px", "auto": "float: left"}.items():
    for justify in ("center", "start", "stretch"):
        for item, (style, *content) in {
            "full": ("height: 100%", ["height: 100%; aspect-ratio: 1"]),
            "fixed": ("height: 80px", ["height: 100%; aspect-ratio: 1"]),
            "stretched": ("", ["height: 100%; aspect-ratio: 1"]),
            "half": ("height: 100%", ["height: 50%; aspect-ratio: 2"]),
            "deep": ("height: 100%", ["height: 100%", ["height: 100%; aspect-ratio: 1"]]),
            "minimum": ("height: 100%", ["min-height: 100%; aspect-ratio: 1"]),
        }.items():
            add(
                f"holder-{width}-{justify}-{item}",
                [f"{size}; height: 100px; display: grid; justify-items: {justify}", [style, *content]],
            )

# Canvases in cells that are too small for them.
for alignment, items in {
    "normal": "",
    "start": "justify-items: start",
    "top": "align-items: start",
    "center": "place-items: center",
}.items():
    for name, tracks in {"none": "none", "auto": "auto", "fr": "1fr", "10": "10px"}.items():
        for size, style in {
            "h100": "height: 100px",
            "h-full": "height: 100%",
            "minh": "min-height: 100px",
            "h100-maxw-full": "height: 100px; max-width: 100%",
            "w100": "width: 100px",
            "maxh": "max-height: 100px",
            "h100-minw-0": "height: 100px; min-width: 0",
        }.items():
            add(
                f"small-cell-{alignment}-{name}-{size}",
                [
                    "display: grid; width: 10px; height: 10px;"
                    f" grid-template-columns: {tracks}; {items}",
                    [f"canvas 200x200; {style}"],
                ],
            )

# Canvases with percentages in rows.
for height, outer in {
    "100": "height: 100px",
    "10": "height: 10px",
    "min": "min-height: 60px",
    "max": "max-height: 15px",
    "auto": "",
}.items():
    for name, tracks in {
        "auto": "auto",
        "min": "min-content",
        "fr": "1fr",
        "fr-0": "minmax(0, 1fr)",
        "auto-15": "minmax(auto, 15px)",
        "fit-15": "fit-content(15px)",
    }.items():
        for size, style in {
            "full": "height: 100%",
            "half": "height: 50%",
            "calc": "height: calc(100% - 5px)",
            "maxh-half": "max-height: 50%",
            "minh-half": "min-height: 50%",
            "full-minh": "height: 100%; min-height: 30px",
            "full-minh-0": "height: 100%; min-height: 0",
            "full-hidden": "height: 100%; overflow: hidden",
            "full-both": "width: 100%; height: 100%",
            "minh": "min-height: 30px",
            "maxh": "max-height: 15px",
            "half-minh-max": "height: 50%; min-height: max-content",
        }.items():
            add(
                f"row-{height}-{name}-{size}",
                [
                    f"display: grid; width: 60px; {outer}; grid-template-rows: {tracks};"
                    " justify-items: start; align-items: start",
                    [f"canvas 40x20; display: block; {style}"],
                ],
            )

# Canvases with keywords and limits outside of grids.
for display, kind in {
    "block": "display: block",
    "float": "float: left",
    "absolute": "position: absolute",
}.items():
    for size, style in {
        "auto": "",
        "w-min": "width: min-content",
        "w-max": "width: max-content",
        "w-fit": "width: fit-content",
        "h-min": "height: min-content",
        "h-max": "height: max-content",
        "w30": "width: 30px",
        "h30": "height: 30px",
        "w-max-h30": "width: max-content; height: 30px",
        "w30-h-max": "width: 30px; height: max-content",
        "both-max": "width: max-content; height: max-content",
        "w-max-ratio": "width: max-content; aspect-ratio: 1",
    }.items():
        for limit, limits in {
            "none": "",
            "minh": "min-height: 50px",
            "maxh": "max-height: 8px",
            "minw": "min-width: 50px",
            "maxw": "max-width: 8px",
            "minh-maxw": "min-height: 50px; max-width: 60px",
            "maxh-minw": "max-height: 8px; min-width: 30px",
        }.items():
            add(
                f"canvas-{display}-{size}-{limit}",
                ["width: 80px; height: 120px", [f"canvas 20x10; {kind}; {style}; {limits}"]],
            )

# A percentage of a height that isn't definite behaves as `auto`.
TALL = ["height: 400px"]
for container, outer in {
    "block": "",
    "column": "display: flex; flex-direction: column",
    "row": "display: flex",
    "row-start": "display: flex; align-items: flex-start",
    "float": "float: left",
    "grid": "display: grid",
    "grid-start": "display: grid; align-items: start",
    "grid-200": "display: grid; height: 200px",
    "grid-200-start": "display: grid; height: 200px; align-content: start",
    "grid-200-fr": "display: grid; height: 200px; grid-template-rows: 1fr",
    "table": "display: table",
}.items():
    for item, tree in {
        "flex": ["display: flex; height: 100%", TALL],
        "flex-half": ["display: flex; height: 50%", TALL],
        "flex-calc": ["display: flex; height: calc(50% + 10px)", TALL],
        "flex-minimum": ["display: flex; min-height: 100%", TALL],
        "flex-maximum": ["display: flex; max-height: 50%", TALL],
        "column": ["display: flex; flex-direction: column; height: 100%", TALL],
        "column-grow": [
            "display: flex; flex-direction: column; height: 100%",
            ["flex: 1; overflow: auto", TALL],
        ],
        "grid": ["display: grid; height: 100%", TALL],
        "block": ["height: 100%", TALL],
        "scroller": ["display: flex; height: 100%", ["overflow: auto; width: 50px", TALL]],
        "nested": [
            "display: flex; height: 100%",
            [
                "display: grid; width: 50px; grid-template-rows: 50px 1fr",
                [""],
                ["overflow: auto; max-height: 100%", TALL],
            ],
        ],
    }.items():
        add(f"percentage-height-{container}-{item}", [outer, tree])

# Positioned boxes with percentages in their padding.
for mode in ("horizontal-tb", "vertical-rl"):
    for size, style in {
        "auto": "padding: 10%",
        "top": "padding-top: 30%",
        "top-width": "padding-top: 30%; width: 50%",
        "border-box": "padding: 10%; width: 60px; box-sizing: border-box",
        "stretched": "padding: 10%; inset: 0",
        "margin": "padding: 5%; margin: 5%; inset: 0",
        "maximum": "padding: 10%; max-height: 30px",
        "minimum": "padding: 10%; min-height: 80px",
        "half": "padding: 5%; width: 50%; height: 50%",
        "ratio": "padding: 5%; aspect-ratio: 2; width: 50%",
    }.items():
        for content, child in {
            "box": ["width: 10px; height: 10px"],
            "half": ["width: 50%; height: 50%"],
            "padding": ["padding: 10%"],
            "absolute": ["position: absolute; width: 50%; height: 50%; bottom: 0"],
            "wide": ["width: 100%; height: 10px"],
        }.items():
            for inset, place in {"static": "", "inset": "top: 0; left: 0"}.items():
                add(
                    f"padding-{mode}-{size}-{content}-{inset}",
                    [
                        "position: relative; width: 200px; height: 120px",
                        [f"position: absolute; {place}; {style}; writing-mode: {mode}", child],
                    ],
                )

# The width of a positioned box with vertical lines.
TURNED = "display: inline-block; vertical-align: top; width: 20px; height: 60px"
for container, outer, area in (
    (
        "grid",
        "display: grid; grid: 100px 90px / 80px 70px; width: 300px; height: 250px;"
        " position: relative",
        "grid-area: 1 / 1 / 2 / 2",
    ),
    ("block", "width: 80px; height: 100px; position: relative", ""),
):
    for mode in ("vertical-lr", "vertical-rl"):
        for name, style in {
            "y": "top: 0; bottom: 0",
            "top": "top: 0",
            "none": "",
            "left-y": "left: 0; top: 0; bottom: 0",
            "right-y": "right: 0; top: 0; bottom: 0",
            "all": "inset: 0",
            "height": "height: 70px",
            "height-130": "height: 130px; left: 0",
            "height-half": "height: 50%; right: 5px",
            "y-maximum": "top: 0; bottom: 0; max-height: 60px",
            "y-padding": "top: 0; bottom: 0; padding: 10px; margin: 3px",
        }.items():
            add(
                f"vertical-{container}-{mode}-{name}",
                [
                    outer,
                    [
                        f"writing-mode: {mode}; position: absolute; line-height: 0; {style}; {area}",
                        [TURNED],
                        [TURNED],
                        [TURNED],
                    ],
                ],
            )

# The names that gaps had first (CSS Box Alignment 3, section 8.4).
for name, style in {
    "both": "grid-gap: 100px",
    "two": "grid-gap: 10px 20%",
    "row": "grid-row-gap: 30px",
    "column": "grid-column-gap: 30px",
}.items():
    add(
        f"grid-gap-{name}",
        [
            "display: grid; width: 500px; height: 500px; align-items: center; justify-items: center;"
            " grid-template-rows: repeat(auto-fit, 200px);"
            f" grid-template-columns: repeat(auto-fit, 200px); {style}",
            *([["width: 50%; height: 50%"]] * (1 if name == "both" else 3)),
        ],
    )

# What limits of flex items make of the width of their container.
LIMITS = {
    "none": "",
    "min": "min-width: 100px",
    "max": "max-width: 50px",
    "both": "min-width: 100px; max-width: 60px",
    "min-percent": "min-width: 50%",
    "max-percent": "max-width: 50%",
    "min-min": "min-width: min-content",
    "min-max": "min-width: max-content",
    "min-fit": "min-width: fit-content",
    "max-min": "max-width: min-content",
    "max-max": "max-width: max-content",
    "max-fit": "max-width: fit-content",
    "width-min": "width: min-content",
    "width-max": "width: max-content",
    "width-fit": "width: fit-content",
    "width": "width: 60px",
    "width-min-max": "width: 60px; min-width: max-content",
    "basis-0": "flex: 1 1 0px; min-width: 0",
    "basis-0-min": "flex: 1 1 0px; min-width: 100px",
    "basis-70": "flex-basis: 70px",
    "zero": "min-width: 0",
    "calc": "min-width: calc(10px + 5%)",
}
EDGES = {
    "plain": "",
    "margin": "margin: 0 10px",
    "padding": "padding: 0 10px; border: 0 solid; border-width: 0 3px",
    "border-box": "padding: 0 10px; box-sizing: border-box",
    "negative": "margin: 0 -15px",
}
for container, outer in {
    "float": "display: flex; float: left",
    "inline": "display: inline-flex; vertical-align: top",
    "minimum": "display: flex; width: min-content",
    "wrap": "display: flex; float: left; flex-wrap: wrap",
    "column": "display: flex; float: left; flex-direction: column",
    "narrow": "display: flex; width: 50px",
    "wide": "display: flex; width: 200px",
}.items():
    for limit, style in LIMITS.items():
        for edge, edges in EDGES.items():
            if edge != "plain" and container not in ("float", "minimum", "column"):
                continue
            add(
                f"flex-limit-{container}-{limit}-{edge}",
                [
                    "width: 400px; line-height: 0",
                    [
                        outer,
                        [f"{style}; {edges}", [WORD], [WORD]],
                        ["width: 5px; height: 10px; flex: none"],
                    ],
                ],
            )

if __name__ == "__main__":
    raise SystemExit(grids.main())
