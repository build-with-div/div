#!/usr/bin/env python3
"""Record pinned Chromium 147's geometry for grid placement, baselines,
subgrids, positioned children and writing modes.

Every case is a tree of `<div>`s in an absolutely positioned 600x400 wrapper at
the page origin. A tree is a list: the element's style, then its children. For
each element, in document order, the script records the bounding client
rectangle. The native test `crates/divui/tests/grid_layout_oracle.rs` builds
the same trees through Div's public API with the same style text. No case has
text, so the results do not depend on fonts. Chromium is the oracle only: none
of its source is read.

It runs the pinned Linux Chromium (pass it with --chrome) as
`capture_document_root_oracle.py` does.
"""

from __future__ import annotations

import argparse
import importlib.util
import itertools
import json
import os
from pathlib import Path
import tempfile

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fidelity/fixtures/grid-layout-v1"
BASE = Path(__file__).with_name("capture_document_root_oracle.py")
WIDTH, HEIGHT = 640, 480

CASES: dict[str, list] = {}


def add(name: str, tree: list) -> None:
    if name in CASES:
        raise SystemExit(f"duplicate case {name}")
    CASES[name] = tree


def grid(style: str, *children: list) -> list:
    return [f"display: grid; {style}", *children]


def item(style: str = "", *children: list) -> list:
    """An item that is at least 12x8."""
    return [f"min-width: 12px; min-height: 8px; {style}", *children]


def text(height: int, *more: str, width: int = 10) -> list:
    """A box whose first and last baselines are `height` below its top: a line
    with an empty inline block and nothing else."""
    return [f"font-size: 0; line-height: 0; {' '.join(more)}",
            [f"display: inline-block; width: {width}px; height: {height}px"]]


# Lines by number and by name.
LINES = "width: 400px; grid-template-columns: [a] 40px [b c] 50px [a] 60px [d-start] 70px [b d-end]; grid-auto-columns: 11px 13px 17px; grid-auto-rows: 20px 25px; gap: 3px 5px;"
for index, placement in enumerate((
    "a", "b", "c", "d", "e", "a 2", "a 3", "a 4", "2 a", "b -1", "b -2", "b -3", "b -5", "a / b", "b / a", "a / b 2",
    "a 2 / a 1", "d / d", "a / d", "d / a", "c / span 2", "c / span b", "a / span a", "a / span 2 a", "a / span 3 a",
    "span b / 3", "span a / 5", "span 2 a / 5", "span 3 a / 5", "span 2 / c", "span 2 / 1", "span 3 / -1", "span / 3 / 1",
    "1 / 3", "3 / 1", "2 / 2", "-1 / 1", "-1", "-2", "-5", "-6", "-7", "-8", "-9 / 2", "5", "6", "7 / 9", "e / e", "e / span 2",
    "span 2 / span 3", "span a / span 2", "span 2 a", "span 2", "span 6", "auto / 3", "auto / a", "auto / e", "e 2", "e -2",
    "a / -1", "d-start / d-end", "d-end", "zero-start / zero-end", "-7 / 7",
)):
    if placement.count("/") > 1:
        continue
    add(f"lines-{index}", grid(LINES, item(f"grid-column: {placement}"), item(), item("grid-column: 2"), item()))
    add(f"rows-{index}", grid(
        "height: 300px; grid-template-rows: [a] 40px [b c] 50px [a] 60px [d-start] 70px [b d-end]; grid-auto-rows: 11px 13px 17px; grid-auto-columns: 20px 25px; gap: 5px 3px; grid-auto-flow: column",
        item(f"grid-row: {placement}"), item(), item("grid-row: 2"), item()))

AREAS = 'width: 300px; grid-template-areas: "h h h" "n m m" "n m m" "f . x"; gap: 4px 6px; grid-auto-rows: 14px 18px;'
for index, placement in enumerate((
    "grid-area: h", "grid-area: m", "grid-area: n", "grid-area: f", "grid-area: x", "grid-area: q", "grid-column: m; grid-row: h",
    "grid-area: m-start", "grid-area: m-end", "grid-row: m-start / f-end; grid-column: h-start / n-end", "grid-column: n / x",
    "grid-column: span m-end / h-end", "grid-area: n / m", "grid-area: 1 / m / span 2 / m", "grid-row: x / span h-end",
    "grid-column: m-start 2", "grid-column: -2 / m", "grid-column: 5", "grid-row: 6", "grid-row: -6",
)):
    for template, columns in (("none", ""), ("two", "grid-template-columns: 40px 60px; grid-auto-columns: 25px 35px;"),
                              ("four", "grid-template-columns: 40px 60px 50px [m-end] 30px; grid-template-rows: 10px;")):
        add(f"areas-{template}-{index}", grid(AREAS + columns, item(placement), item(), item(), item("grid-column: 2")))
add("areas-page", grid(
    'width: 500px; height: 300px; grid-template-areas: "head head" "nav main" "nav foot"; grid-template-rows: 50px 1fr 30px; grid-template-columns: 150px 1fr; gap: 10px',
    item("grid-area: main"), item("grid-area: head"), item("grid-area: foot"), item("grid-area: nav")))

for index, (template, placement) in enumerate(itertools.product(
    ("repeat(3, [x] 30px [y])", "[s] repeat(auto-fill, [x] 60px [y]) [e]", "repeat(auto-fill, [x] 60px 20px [y])",
     "[x] 25px repeat(auto-fit, [x] 60px [y]) [x] 35px"),
    ("x 2", "y 2", "x -1", "y / span 2 y", "s / e", "x 9", "e"),
)):
    add(f"repeated-names-{index}", grid(f"width: 300px; column-gap: 4px; grid-template-columns: {template}",
                                        item(f"grid-column: {placement}"), item(), item("grid-column: span 2")))

# The implicit grid.
add("implicit-empty", grid("width: 300px; grid-auto-rows: 50px; grid-auto-columns: 50px"))
add("implicit-empty-template", grid("width: 300px; grid-template-rows: 50px 20px; row-gap: 5px"))
add("implicit-empty-areas", grid('width: 300px; grid-auto-rows: 50px 20px; row-gap: 5px; grid-template-areas: "a" "b" "c"'))
for index, (first, second) in enumerate((
    ("grid-column: -1", ""), ("grid-column: -3", ""), ("grid-column: 3", ""), ("grid-column: 1 / 4", "grid-column: 2"),
    ("grid-area: -3 / -4", "grid-area: 3 / 3"), ("grid-column: span 3", "grid-column: 2"),
    ("grid-row: -2", "grid-row: 4"), ("grid-row: span 2 / 1", "grid-row: 2"), ("grid-column: -4 / span 2", "grid-column: 1"),
)):
    for template in ("", "grid-template: 40px / 30px 35px;"):
        for flow in ("row", "column", "row dense", "column dense"):
            add(f"implicit-{index}-{'template' if template else 'none'}-{flow.replace(' ', '-')}", grid(
                f"width: 400px; {template} grid-auto-flow: {flow}; grid-auto-columns: 11px 13px 17px; grid-auto-rows: 10px 14px 18px; gap: 2px 3px",
                item(first), item(second), item(), item(), item("grid-column: span 2")))
for index, line in enumerate(("1000000000", "-1000000000", "20000 / span 3", "span 1000000000", "1 / 1000000000", "5000", "999999")):
    add(f"implicit-far-{index}", grid("width: 100px; grid-auto-columns: 1px; grid-auto-rows: 10px",
                                      item(f"grid-column: {line}; min-width: 0"), item("min-width: 0")))

# Placement of automatic items.
FLOW = "width: 300px; grid-template-columns: repeat(4, 40px); grid-template-rows: repeat(3, 20px); grid-auto-rows: 15px; grid-auto-columns: 25px; gap: 2px 3px;"
SETS = {
    "holes": ("grid-column: span 3", "grid-column: span 2", "", "grid-column: span 3", "", ""),
    "wide": ("grid-column: span 5", "", "grid-column: span 2", ""),
    "tall": ("grid-row: span 4", "", "grid-row: span 2", "", "grid-area: span 2 / span 2", "", ""),
    "locked-column": ("grid-column: 3", "", "grid-column: 1", "", "grid-column: 2 / span 2", "", "grid-column: 6"),
    "locked-row": ("grid-row: 2", "", "grid-row: 1; grid-column: span 2", "", "grid-row: 2 / span 2", "", "grid-row: 5", "grid-row: 2"),
    "locked-both": ("grid-area: 1 / 2", "", "", "grid-area: 2 / 2 / span 2 / span 2", "", "", "", "grid-row: 1", ""),
    "order": ("order: 2", "order: 1; grid-column: span 2", "grid-column: 2", "order: -1", "order: 1", ""),
    "many-in-row": tuple("grid-row: 1" for _ in range(6)),
    "many-in-column": tuple("grid-column: 1" for _ in range(6)),
    "overlap": ("grid-area: 1 / 1 / 3 / 3", "grid-area: 2 / 2 / 4 / 4", "", "", "grid-row: 2", "grid-column: 3"),
    "negative": ("grid-column: -6", "", "", "grid-row: -5", "", "", "grid-column: span 2"),
}
for (name, placements), flow in itertools.product(SETS.items(), ("row", "column", "row dense", "column dense")):
    add(f"flow-{name}-{flow.replace(' ', '-')}", grid(FLOW + f"grid-auto-flow: {flow}", *(item(p) for p in placements)))

# Positioned children.
POSITIONED = ("width: 300px; height: 200px; position: relative; padding: 5px 7px 9px 11px; border: 2px solid black; "
              "grid-template-columns: [a] 50px 60px [b] 70px; grid-template-rows: 40px 50px; gap: 6px 4px; {}")
PLACES = ("", "grid-column: 1 / 2", "grid-column: 2", "grid-column: 2 / auto", "grid-column: auto / 2", "grid-column: 4", "grid-column: auto / 1",
          "grid-column: 9", "grid-column: 2 / 9", "grid-column: 9 / 2", "grid-column: 3 / 2", "grid-column: 2 / 2", "grid-column: span 2",
          "grid-column: span 2 / 3", "grid-column: span 5 / 3", "grid-column: 2 / span 2", "grid-column: 2 / span 5", "grid-column: b", "grid-column: a / b",
          "grid-column: zz", "grid-column: b / zz", "grid-column: -1", "grid-column: -2 / -1", "grid-column: -9", "grid-row: 2", "grid-area: 2 / 2",
          "grid-area: 1 / 2 / 3 / 4", "grid-row: 3 / auto", "grid-column: 5", "grid-column: 6")
for index, place in enumerate(PLACES):
    for kind, sizes in (("fill", "inset: 0"), ("static", "width: 20px; height: 10px"), ("inset", "inset: 3px 4px 5px 6px"),
                        ("end", "right: 5px; bottom: 6px; width: 20px; height: 10px"), ("percent", "width: 50%; height: 25%; left: 10%; margin: 1px 2px")):
        add(f"positioned-{index}-{kind}", grid(POSITIONED.format(""), item(), [f"position: absolute; {place}; {sizes}"], item("grid-column: 4")))
for index, container in enumerate(("justify-content: center; align-content: end", "direction: rtl", "justify-content: space-between; align-content: space-evenly",
                                   "writing-mode: vertical-rl", "writing-mode: vertical-lr", "overflow: scroll", "justify-items: center; align-items: end",
                                   "grid-auto-columns: 15px; justify-items: end; align-items: center", "direction: rtl; writing-mode: vertical-rl")):
    for place, (kind, sizes) in itertools.product((0, 2, 4, 8, 25), (("fill", "inset: 0"), ("static", "width: 20px; height: 10px"))):
        add(f"positioned-container-{index}-{place}-{kind}", grid(
            POSITIONED.format(container), item(), [f"position: absolute; {PLACES[place]}; {sizes}"], item("grid-column: 4")))
for index, align in enumerate(("start", "center", "end", "stretch", "self-end", "flex-end", "baseline", "normal", "last baseline", "self-start")):
    for place in ("", "grid-area: 2 / 2", "grid-area: 1 / 3 / auto / auto"):
        for position in ("relative", "static"):
            name = f"positioned-self-{align.replace(' ', '-')}-{'none' if not place else place[11]}-{position}"
            add(name, grid(POSITIONED.format("").replace("position: relative", f"position: {position}"), item(),
                           [f"position: absolute; {place}; width: 20px; height: 10px; align-self: {align}; justify-self: {align}"]))
    add(f"positioned-self-{align.replace(' ', '-')}-auto-size", grid(
        POSITIONED.format(""), [f"position: absolute; grid-area: 2 / 2; align-self: {align}; justify-self: {align}", ["width: 20px; height: 10px"]]))
    add(f"positioned-self-{align.replace(' ', '-')}-insets", grid(
        POSITIONED.format(""), [f"position: absolute; inset: 1px 2px 3px 4px; width: 20px; height: 10px; grid-area: 2 / 2; align-self: {align}; justify-self: {align}"]))
add("positioned-descendant", grid(POSITIONED.format(""), item("grid-column: 2", ["position: absolute; grid-column: 3; inset: 0"],
                                                            ["position: absolute; width: 5px; height: 6px"])))
add("positioned-only", grid("width: 200px; position: relative; padding: 3px; grid-auto-rows: 30px", ["position: absolute; grid-area: 1 / 1 / 2 / 2; inset: 0"]))
add("positioned-extends-nothing", grid("width: 200px; position: relative; grid-auto-rows: 30px; grid-template-columns: 50px", item(),
                                       ["position: absolute; grid-row: 1 / 3; inset: 0"], ["position: absolute; grid-row: 2; inset: 0"]))

# Baselines. Items hold a line whose baseline is the height of its content.
for index, (align, columns, rows) in enumerate(itertools.product(
    ("baseline", "last baseline"), ("40px 50px 60px", "auto auto 1fr"), ("", "grid-template-rows: 60px 50px;", "grid-template-rows: auto 40px; height: 200px;", "grid-auto-rows: 1fr;", "grid-auto-rows: minmax(0, auto); align-content: start; height: 200px;"),
)):
    container = f"width: 300px; grid-template-columns: {columns}; {rows} row-gap: 5px; align-items: {align}; "
    add(f"baseline-{index}-plain", grid(container, text(10), text(25), text(18), text(7), text(30), text(12)))
    add(f"baseline-{index}-boxes", grid(container, text(10, "margin: 6px 0 2px; padding: 3px 0 9px"), text(25, "border: 1px solid; border-width: 0 0 12px"),
                                        text(18, "margin-top: -4px"), text(7, "height: 45px"), item("height: 20px; margin-bottom: 5px"), text(12, "align-self: end")))
    add(f"baseline-{index}-spans", grid(container, text(10, "grid-row: span 2"), text(25), text(18, "grid-row: span 2; padding-top: 20px"), text(7), text(30, "grid-column: span 2"), text(12)))
    add(f"baseline-{index}-percent", grid(container, text(10, "height: 50%"), text(25), text(18, "height: 100%; padding-top: 4px")))
for index, align in enumerate(("baseline", "first baseline", "last baseline", "safe center", "unsafe end")):
    add(f"baseline-mixed-{index}", grid(
        "width: 300px; grid-template-columns: repeat(4, 50px)", text(10, f"align-self: {align}"), text(25, "align-self: baseline"),
        text(18, "align-self: last baseline; padding-bottom: 11px"), text(7, f"align-self: {align}; padding: 8px")))
add("baseline-auto-margin", grid("width: 300px; grid-template-columns: repeat(3, 50px); align-items: baseline",
                                 text(10, "margin-top: auto"), text(25), text(18, "margin-bottom: auto; padding-top: 11px")))
for index, inside in enumerate(("display: flex; padding: 7px 0", "display: grid; padding: 7px 0", "display: block; padding: 7px 0", "display: block; overflow: hidden; padding: 7px 0 3px",
                                "display: grid; grid-template-rows: 9px 12px; align-items: end", "display: grid; grid-template-columns: 20px 20px; align-items: baseline")):
    add(f"baseline-nested-{index}", grid("width: 300px; grid-template-columns: repeat(3, 80px); align-items: baseline",
                                         [inside, text(9), text(14)], text(25), text(4)))
    add(f"baseline-nested-last-{index}", grid("width: 300px; grid-template-columns: repeat(3, 80px); align-items: last baseline",
                                              [inside, text(9), text(14)], text(25), text(4)))
for index, (mode, side) in enumerate(itertools.product(("vertical-rl", "vertical-lr"), ("baseline", "last baseline"))):
    add(f"baseline-orthogonal-align-{index}", grid(
        f"width: 300px; grid-template-columns: repeat(3, 60px); align-items: {side}", text(10, f"writing-mode: {mode}"), text(25), text(14, f"writing-mode: {mode}; padding: 3px 5px 7px 9px")))
    add(f"baseline-orthogonal-justify-{index}", grid(
        f"width: 300px; grid-template-columns: auto 60px; justify-content: start; justify-items: {side}", text(10, f"writing-mode: {mode}"), text(25),
        text(14, f"writing-mode: {mode}; padding: 3px 5px 7px 9px"), text(6), text(21, f"writing-mode: {mode}")))
    add(f"baseline-vertical-grid-{index}", grid(
        f"width: 300px; height: 200px; writing-mode: {mode}; grid-template-columns: repeat(3, 60px); align-items: {side}", text(10), text(25), text(14, "padding: 3px 5px 7px 9px"), text(6), text(21)))

# The baseline of the container itself, on a line with an inline block.
def on_line(style: str, *children: list) -> list:
    return ["font-size: 0; line-height: 0", ["display: inline-block; width: 10px; height: 100px"], [f"display: inline-grid; {style}", *children]]


for index, children in enumerate((
    [], [item()], [text(10)], [text(10, "padding-top: 5px"), text(20)], [text(10, "align-self: baseline"), text(20, "align-self: baseline")],
    [text(10), text(20, "align-self: baseline; padding-top: 7px")], [text(10, "grid-row: 2"), text(20, "grid-row: 1; grid-column: 2")],
    [text(10, "order: 2"), text(20)], [item("grid-column: 2"), text(9)], [text(10, "align-self: end"), text(30)],
    [text(10, "align-self: last baseline"), text(20)], [text(10, "grid-row: 2"), text(11, "grid-row: 3")], [text(10, "writing-mode: vertical-lr"), text(20)],
    [["position: absolute; width: 5px; height: 5px"], text(20)], [text(10, "grid-row: span 2"), text(20), text(7)],
)):
    for style_name, style in (("columns", "grid-template-columns: 40px 40px"), ("one", "padding: 4px; row-gap: 3px"), ("short", "height: 15px; overflow: hidden; grid-template-columns: 40px 40px")):
        for vertical in ("baseline", "last baseline"):
            if vertical == "last baseline" and style_name == "short":
                continue
            tree = on_line(style, *children) if vertical == "baseline" else grid(
                "grid-template-columns: 60px 100px; align-items: last baseline; width: 200px", text(90), [f"display: grid; {style}", *children])
            add(f"container-baseline-{index}-{style_name}-{vertical.split()[0]}", tree)

# Subgrids.
OUTER = "width: 400px; grid-template-columns: {}; grid-template-rows: {}; gap: 10px 20px;"
SUB = "display: grid; grid-template-columns: {}; grid-template-rows: {}; {}"
for index, (columns, rows) in enumerate((("50px 60px 70px 80px", "30px 40px 50px"), ("auto auto auto auto", "auto auto auto"), ("1fr 2fr 1fr auto", "auto 1fr auto"),
                                         ("minmax(30px, max-content) min-content fit-content(40px) 1fr", "min-content auto minmax(10px, 20px)"))):
    for name, (inner_columns, inner_rows) in {"columns": ("subgrid", "none"), "rows": ("none", "subgrid"), "both": ("subgrid", "subgrid")}.items():
        for more_index, more in enumerate(("", "gap: 0", "gap: 30px", "padding: 3px 5px 7px 9px; border: 2px solid; margin: 1px 4px 6px 8px", "justify-content: center; align-content: center; justify-self: center; align-self: start; width: 30px; height: 30px",
                                           "direction: rtl; padding-left: 13px", "column-gap: 6px; row-gap: normal")):
            add(f"subgrid-{name}-{index}-{more_index}", grid(
                OUTER.format(columns, rows), item(),
                [SUB.format(inner_columns, inner_rows, more) + "; grid-column: 2 / span 3; grid-row: 2 / span 2",
                 item("", ["width: 35px; height: 21px"]), item("grid-column: span 2", ["width: 111px; height: 12px"]), item("grid-row: 2; grid-column: 2", ["width: 23px; height: 44px"]), item("grid-row: 1 / span 2; grid-column: 3", ["width: 48px; height: 95px"])],
                item("", ["width: 25px; height: 11px"])))
for index, placement in enumerate(("1", "3", "4", "5", "-1", "-5", "2 / span 9", "a", "b", "c", "m", "in", "in 2", "c 2", "out", "m-end", "span 2 / b", "span 9", "a / -1", "in / out")):
    add(f"subgrid-lines-{index}", grid(
        'width: 400px; grid-template-columns: [a] 40px [b] 50px [c] 60px [a] 70px [out]; grid-template-areas: "m m n n"; grid-auto-rows: 20px; column-gap: 6px',
        [SUB.format("subgrid [in] [] [in]", "auto", "") + "; grid-column: 2 / 5", item(f"grid-column: {placement}"), item()]))
for index, names in enumerate(("subgrid [x] repeat(2, [y] [z]) [w]", "subgrid repeat(auto-fill, [x] [y])", "subgrid [s] repeat(auto-fill, [x]) [e]", "subgrid [x] repeat(9, [y])")):
    for placement in ("x", "y", "y 2", "x 2", "z", "w", "e", "x -1", "y -1"):
        add(f"subgrid-repeat-{index}-{placement.replace(' ', '')}", grid(
            "width: 400px; grid-template-columns: 40px 50px 60px 70px; column-gap: 6px", [SUB.format(names, "auto", "") + "; grid-column: 1 / -1", item(f"grid-column: {placement}"), item()]))
for index, (sub_style, areas) in enumerate(itertools.product(("subgrid", "none"), ('"p q" "r r"', '"p q s t u"'))):
    for area in ("p", "q", "r", "u"):
        add(f"subgrid-areas-{index}-{area}", grid(
            "width: 300px; grid-template-columns: 40px 50px 60px; gap: 6px; grid-auto-rows: 15px",
            [f"display: grid; grid-template-columns: {sub_style}; grid-template-rows: subgrid; grid-template-areas: {areas}; grid-area: 1 / 1 / span 2 / span 3", item(f"grid-area: {area}"), item()]))
add("subgrid-implicit-rows", grid(OUTER.format("repeat(3, 40px)", "none") + "grid-auto-rows: 20px",
                                  [SUB.format("subgrid", "auto", "grid-auto-rows: 9px; grid-column: span 3"), *(item() for _ in range(7))], item()))
add("subgrid-auto-span", grid(OUTER.format("repeat(4, 40px)", "none"), [SUB.format("subgrid [a] [b] [c]", "auto", ""), *(item() for _ in range(3))], item()))
add("subgrid-auto-placement", grid(OUTER.format("repeat(4, 40px)", "none"), item(), [SUB.format("subgrid", "subgrid", "grid-column: span 2; grid-row: span 2"), *(item() for _ in range(6))], item(), item()))
add("subgrid-empty", grid(OUTER.format("auto auto", "auto"), [SUB.format("subgrid", "subgrid", "padding: 5px 7px; border: 1px solid; margin: 2px")], item()))
for index, more in enumerate(("", "padding: 5px", "column-gap: 0", "margin: 0 12px")):
    add(f"subgrid-nested-{index}", grid(
        OUTER.format("auto auto auto auto", "auto auto"),
        [SUB.format("subgrid", "subgrid", more) + "; grid-column: 1 / 5; grid-row: 1 / 3", item("", ["width: 20px; height: 10px"]),
         [SUB.format("subgrid", "subgrid", more) + "; grid-column: 2 / 5; grid-row: 1 / 3", item("", ["width: 33px; height: 15px"]), item("grid-column: 2 / 4", ["width: 140px; height: 15px"]),
          item("grid-row: 2; grid-column: 3", ["width: 31px; height: 27px"])]],
        item("grid-column: 1 / 3", ["width: 90px; height: 5px"])))
for index, mode in enumerate(("vertical-rl", "vertical-lr", "vertical-rl; direction: rtl")):
    for name, (inner_columns, inner_rows) in {"columns": ("subgrid", "none"), "rows": ("none", "subgrid"), "both": ("subgrid", "subgrid")}.items():
        add(f"subgrid-orthogonal-{index}-{name}", grid(
            OUTER.format("auto auto auto", "auto auto auto"), item("", ["width: 15px; height: 9px"]),
            [SUB.format(inner_columns, inner_rows, "padding: 1px 2px 3px 4px") + f"; grid-column: 2 / span 2; grid-row: 1 / span 3; writing-mode: {mode}",
             item("", ["width: 35px; height: 21px"]), item("grid-row: 2", ["width: 23px; height: 44px"]), item("grid-column: 2 / span 2", ["width: 17px; height: 61px"])]))
for index, align in enumerate(("baseline", "last baseline")):
    add(f"subgrid-baseline-{index}", grid(
        OUTER.format("auto auto auto", "auto auto") + f"align-items: {align}", text(10),
        [SUB.format("subgrid", "subgrid", "padding: 5px 0 8px") + f"; grid-column: 2 / span 2; grid-row: 1 / span 2; align-items: {align}", text(30), text(17), text(12), text(9)], text(22)))
    add(f"subgrid-baseline-rows-{index}", grid(
        OUTER.format("auto auto", "auto auto") + f"align-items: {align}", text(10),
        [SUB.format("none", "subgrid", "") + f"; grid-row: 1 / span 2; align-items: {align}", text(30), text(17)], text(22)))
add("subgrid-positioned", grid(OUTER.format("40px 50px 60px 70px", "20px 30px"), [
    SUB.format("subgrid", "subgrid", "position: relative; padding: 2px 3px; grid-area: 1 / 2 / span 2 / span 3"), item(),
    ["position: absolute; inset: 0; grid-column: 2 / 3; grid-row: 2"], ["position: absolute; inset: 0"], ["position: absolute; width: 7px; height: 8px; grid-column: 3"]]))
add("subgrid-percent", grid(OUTER.format("40px 1fr 60px", "auto 60px"), [
    SUB.format("subgrid", "subgrid", "grid-area: 1 / 1 / span 2 / span 3"), item("width: 50%; height: 50%"), item("grid-area: 2 / 2; width: 25%; height: 100%"), item("grid-area: 1 / 3; margin: 10%")]))
add("subgrid-not-in-grid", ["", [SUB.format("subgrid", "subgrid", "width: 100px"), item(), item()]])
add("subgrid-under-flex", grid(OUTER.format("40px 50px", "auto"), ["display: flex", [SUB.format("subgrid", "subgrid", ""), item(), item()]]))
add("subgrid-contained", grid(OUTER.format("40px 50px 60px", "30px"), [SUB.format("subgrid", "subgrid", "contain: layout; grid-column: span 3"), item(), item()]))
add("subgrid-positioned-self", grid("position: relative; " + OUTER.format("40px 50px 60px", "30px"), [SUB.format("subgrid", "subgrid", "position: absolute; inset: 0; grid-column: 1 / 4"), item(), item()]))
add("subgrid-min-content-grid", ["width: min-content", grid("grid-template-columns: auto auto auto; column-gap: 5px", [
    SUB.format("subgrid", "auto", "grid-column: 1 / 4; padding: 0 3px"), item("", ["width: 25px; height: 5px"]), item("", ["width: 35px; height: 5px"]), item("", ["width: 45px; height: 5px"])],
    item("", ["width: 40px; height: 6px"]))])
add("subgrid-inline-grid", ["", ["display: inline-grid; grid-template-columns: auto auto auto; column-gap: 5px", [
    SUB.format("subgrid", "auto", "grid-column: 1 / 4; padding: 0 3px"), item("", ["width: 25px; height: 5px"]), item("grid-column: span 2", ["width: 85px; height: 5px"])],
    item("", ["width: 40px; height: 6px"])]])
add("subgrid-form", grid("width: 300px; grid-template-columns: auto 1fr; gap: 8px 12px", *(
    [SUB.format("subgrid", "auto", "grid-column: 1 / -1"), item("", [f"width: {width}px; height: 10px"]), item("height: 14px")] for width in (30, 62, 45))))
add("subgrid-cards", grid("width: 330px; grid-template-columns: repeat(3, 1fr); gap: 10px", *(
    [SUB.format("none", "subgrid", "grid-row: span 3; row-gap: 4px; padding: 6px; border: 1px solid"), item(f"height: {a}px"), item(f"height: {b}px"), item(f"height: {c}px")]
    for a, b, c in ((20, 35, 12), (31, 18, 12), (15, 60, 22), (10, 10, 10)))))

# Writing modes of the grid and of its items.
for index, (mode, direction) in enumerate(itertools.product(("horizontal-tb", "vertical-rl", "vertical-lr"), ("ltr", "rtl"))):
    container = f"writing-mode: {mode}; direction: {direction}; gap: 4px 7px; "
    children = (item("", ["width: 31px; height: 12px"]), item("grid-column: span 2", ["width: 22px; height: 45px"]), item("margin: 1px 2px 3px 4px", ["width: 17px; height: 16px"]))
    add(f"modes-{index}-fixed", grid(container + "width: 300px; height: 200px; grid-template-columns: 40px 50px 60px; grid-template-rows: 30px 20px", *children))
    add(f"modes-{index}-auto", grid(container + "width: 300px; height: 200px; grid-template-columns: auto 1fr auto", *children))
    add(f"modes-{index}-content", grid(container + "grid-template-columns: auto auto auto", *children))
    add(f"modes-{index}-aligned", grid(container + "width: 300px; height: 200px; grid-template-columns: 60px 70px 50px; grid-auto-rows: 50px; justify-items: end; align-items: center; justify-content: end; align-content: space-between", *children))
    add(f"modes-{index}-left", grid(container + "width: 300px; height: 200px; grid-template-columns: 60px 70px 50px; grid-auto-rows: 50px; justify-items: left; justify-content: right", *children))
    for inner, (item_mode, item_direction) in enumerate((("vertical-rl", "ltr"), ("vertical-lr", "rtl"), ("horizontal-tb", "rtl"))):
        orthogonal = lambda style="", *boxes: item(f"writing-mode: {item_mode}; direction: {item_direction}; {style}", *boxes)
        children = (orthogonal("", ["width: 31px; height: 12px"]), orthogonal("grid-column: span 2; padding: 1px 2px 3px 4px", ["width: 22px; height: 45px"]), orthogonal("margin: 5% 2px 3px 4px", ["width: 17px; height: 50%"]),
                    orthogonal("justify-self: self-start; align-self: self-end", ["width: 13px; height: 7px"]), orthogonal("justify-self: center; align-self: center; width: 50%", ["width: 13px; height: 7px"]))
        add(f"modes-{index}-items-{inner}-fixed", grid(container + "width: 300px; height: 200px; grid-template-columns: 40px 50px 60px; grid-template-rows: 30px 20px", *children))
        add(f"modes-{index}-items-{inner}-auto", grid(container + "width: 300px; height: 200px; grid-template-columns: auto 1fr auto; align-content: start", *children))
        add(f"modes-{index}-items-{inner}-content", grid(container + "grid-template-columns: auto auto auto", *children))

# Baselines of items without lines, in a group with items that have them.
for number, container in enumerate([
    "", "direction: rtl", "writing-mode: vertical-rl", "writing-mode: vertical-lr",
    "writing-mode: vertical-rl; direction: rtl", "writing-mode: vertical-rl; text-orientation: sideways",
    "writing-mode: vertical-lr; text-orientation: sideways", "text-orientation: sideways",
]):
    for axis, flow in (("justify-items", "row"), ("align-items", "column")):
        for value in ("baseline", "last baseline"):
            for mode in ("horizontal-tb", "vertical-rl", "vertical-lr"):
                other = "vertical-lr" if mode == "vertical-rl" else "vertical-rl"
                add(
                    f"synthesized-{number}-{axis[:-6]}-{value.replace(' ', '-')}-{mode}",
                    grid(
                        f"{container}; width: 300px; height: 200px; place-content: start; grid-auto-flow: {flow}; {axis}: {value}",
                        ["width: 40px; height: 25px; writing-mode: " + mode],
                        text(30, f"writing-mode: {mode}", width=20),
                        text(14, f"writing-mode: {mode}; padding: 1px 2px 3px 4px", width=12),
                        ["width: 23px; height: 17px"],
                        text(22, f"writing-mode: {other}", width=16),
                        ["width: 9px; height: 11px; margin: 4px 3px 2px 1px; writing-mode: " + other],
                    ),
                )

SCRIPT = """(() => {
  const build = (tree, parent) => {
    const element = document.createElement('div');
    element.style.cssText = tree[0];
    parent.append(element);
    for (const child of tree.slice(1)) build(child, element);
  };
  document.body.style.margin = '0';
  const wrapper = document.createElement('div');
  wrapper.style.cssText = 'position: absolute; left: 0; top: 0; width: 600px; height: 400px';
  document.body.append(wrapper);
  build(%s, wrapper);
  return JSON.stringify([...wrapper.querySelectorAll('div')].map(element => {
    const box = element.getBoundingClientRect();
    return [box.x, box.y, box.width, box.height];
  }));
})()"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES / "chromium-linux.json")
    args = parser.parse_args()
    if os.name == "nt":
        raise SystemExit("Linux only")
    if args.output.exists():
        raise SystemExit(f"{args.output} exists")
    spec = importlib.util.spec_from_file_location("capture_document_root_oracle", BASE)
    base = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(base)
    results = {}
    with tempfile.TemporaryDirectory(prefix="div-grid-layout-pages-") as directory:
        page = Path(directory) / "page.html"
        page.write_text("<!DOCTYPE html><html><body></body></html>", encoding="utf-8")
        with base.LinuxChrome(args.chrome) as chrome:
            for name, tree in CASES.items():
                chrome.load(page)
                results[name] = {"tree": tree, "rects": json.loads(chrome.evaluate(SCRIPT % json.dumps(tree)))}
    lines = [f" {json.dumps(name)}: {json.dumps(value, separators=(',', ':'))}" for name, value in results.items()]
    head = json.dumps({"chromium": base.CHROMIUM_VERSION, "platform": "linux", "viewport": [WIDTH, HEIGHT]})[:-1]
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with open(args.output, "x", encoding="utf-8", newline="\n") as output:
        output.write(f"{head}, \"cases\": {{\n" + ",\n".join(lines) + "\n}}\n")
    print(f"{len(results)} cases")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
