#!/usr/bin/env python3
"""Record pinned Chromium 147's grid track and item geometry.

Every case is one grid container in an absolutely positioned 800x600 wrapper
at the page origin, with its items, and an empty absolutely positioned probe
in the container for each pair of grid lines the case asks about. For each
box the script records the bounding client rectangle; for the container also
the used track lists. The native test `crates/divui/tests/grid_tracks_oracle.rs`
builds the same boxes. No case has text, so the results do not depend on
fonts. Chromium is the oracle only: none of its source is read.

A template is a list of pieces: a CSS track list, or a pair of `auto-fill` or
`auto-fit` and the track list it repeats.

It runs the pinned Linux Chromium (pass it with --chrome) as
`capture_document_root_oracle.py` does.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
from pathlib import Path
import tempfile

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fidelity/fixtures/grid-tracks-v1"
BASE = Path(__file__).with_name("capture_document_root_oracle.py")
WIDTH, HEIGHT = 640, 360
FIT, FILL = "auto-fit", "auto-fill"


def box(width: str = "20px", height: str = "10px", **style: str) -> dict:
    """An item with a fixed size."""
    return {"style": {"width": width, "height": height, **_css(style)}}


def content(**style: str) -> dict:
    """An item sized by its 17x13 content."""
    return {"style": _css(style), "content": [17, 13]}


def _css(style: dict[str, str]) -> dict[str, str]:
    return {name.replace("_", "-"): value for name, value in style.items()}


def lines(count: int) -> list[list]:
    """Probes for every area of one and of two tracks, and for the grid."""
    return [[a, a + 1] for a in range(1, count)] + [[a, a + 2] for a in range(1, count - 1)] + [[1, count]]


def case(columns=None, rows=None, items=(), column_probes=(), row_probes=(), **style: str) -> dict:
    return {"style": {"display": "grid", **_css(style)}, "columns": columns, "rows": rows,
            "items": list(items), "column-probes": list(column_probes), "row-probes": list(row_probes)}


CASES: dict[str, dict] = {}

# Collapsed `auto-fit` tracks (CSS Grid 2, 7.2.3.2). Five 50px tracks with
# 10px gutters fit in 300px; the items fill the second and the fourth.
ALIGNMENTS = ("normal", "start", "center", "end", "space-between", "space-around", "space-evenly", "stretch")
for align in ALIGNMENTS:
    CASES[f"collapse-columns-{align}"] = case(
        [[FIT, "50px"]], None, [box(grid_column="2"), box(grid_column="4")], lines(6),
        width="300px", column_gap="10px", justify_content=align)
    CASES[f"collapse-rows-{align}"] = case(
        "20px", [[FIT, "50px"]], [box(grid_row="2"), box(grid_row="4")], (), lines(6),
        height="300px", width="40px", row_gap="10px", align_content=align)
    CASES[f"collapse-one-left-{align}"] = case(
        [[FIT, "50px"]], None, [box(grid_column="3")], lines(6),
        width="330px", column_gap="10px", justify_content=align)
    CASES[f"collapse-auto-maximum-{align}"] = case(
        [[FIT, "minmax(50px, auto)"]], None, [box(grid_column="1"), box(grid_column="4")], lines(6),
        width="301px", column_gap="10px", justify_content=align)
    CASES[f"collapse-all-{align}"] = case(
        [[FIT, "50px"]], [[FIT, "30px"]], (), lines(3), lines(3),
        width="110px", height="70px", gap="10px", justify_content=align, align_content=align)
CASES |= {
    "collapse-flexible": case(
        [[FIT, "minmax(50px, 1fr)"]], None, [box(grid_column="1"), box(grid_column="4")], lines(6),
        width="300px", column_gap="10px"),
    "collapse-all-auto-height": case(None, [[FIT, "30px"]], (), row_probes=lines(2),
                                     width="100px", row_gap="10px"),
    "collapse-beside-fixed": case(
        ["20px", [FIT, "50px"], "30px"], None, [box(grid_column="3")], lines(7),
        width="300px", column_gap="10px", justify_content="space-between"),
    "collapse-between-fixed": case(
        ["20px", [FIT, "50px"], "30px"], None, [box(grid_column="1")], lines(7),
        width="300px", column_gap="10px", justify_content="space-evenly"),
    "collapse-spanned-kept": case(
        [[FIT, "50px"]], None, [box("120px", grid_column="2 / 4")], lines(6),
        width="300px", column_gap="10px", justify_content="space-around"),
    "collapse-two-values": case(
        [[FIT, "30px 60px"]], None, [box(grid_column="2"), box(grid_column="5")], lines(7),
        width="320px", column_gap="10px", justify_content="end"),
    "collapse-implicit-after": case(
        [[FIT, "50px"]], None, [box(grid_column="1"), box(grid_column="7")], lines(8),
        width="300px", column_gap="10px", grid_auto_columns="25px"),
    "collapse-shrink-to-fit": case(
        [[FIT, "50px"]], None, [box(), box()], lines(3), display="inline-grid", max_width="300px",
        column_gap="10px"),
    "collapse-auto-height": case(
        "20px", [[FIT, "50px"]], [box(grid_row="1"), box(grid_row="3")], (), lines(5),
        min_height="230px", row_gap="10px", width="40px"),
}

# Percentage block sizes in rows that depend on their content (CSS Grid 2,
# 6.2 and 11; CSS Sizing 3, 5.2.1).
for name, height in (("50", "50%"), ("100", "100%"), ("200", "200%"), ("calc", "calc(50% + 10px)")):
    CASES[f"percent-height-{name}"] = case("100px", None, [content(height=height)], width="200px")
    CASES[f"percent-height-{name}-definite-grid"] = case(
        "100px", None, [content(height=height)], width="200px", height="90px")
    CASES[f"percent-width-{name}"] = case("auto auto", None, [content(width=height), box()], width="200px")
    CASES[f"percent-width-{name}-start"] = case(
        "auto auto", None, [content(width=height), box()], width="200px", justify_content="start")
    CASES[f"percent-width-{name}-shrink"] = case(
        "auto auto", None, [content(width=height), box()], display="inline-grid")
CASES |= {
    "percent-height-tall-neighbour": case(
        "50px 50px", None, [content(height="50%"), box(height="40px")], width="200px"),
    "percent-height-short-neighbour": case(
        "50px 50px", None, [content(height="50%"), box(height="4px")], width="200px"),
    "percent-height-margins": case(
        "100px", None, [content(height="50%", margin_top="3px", margin_bottom="4px")], width="200px"),
    "percent-height-padding": case(
        "100px", None, [content(height="50%", padding_top="6px", padding_bottom="2px")], width="200px"),
    "percent-height-border-box": case(
        "100px", None,
        [content(height="50%", padding_top="6px", padding_bottom="2px", box_sizing="border-box")],
        width="200px"),
    "percent-height-spanning": case(
        "50px 50px", None, [content(height="50%", grid_row="1 / 3"), box(height="6px"), box(height="4px")],
        width="200px", row_gap="5px"),
    "percent-height-fixed-row": case("100px", "60px", [content(height="50%")], width="200px"),
    "percent-height-fixed-and-auto-row": case(
        "100px", "30px auto", [content(height="50%", grid_row="1 / 3")], width="200px"),
    "percent-height-minmax-row": case("100px", "minmax(5px, 40px)", [content(height="50%")], width="200px"),
    "percent-height-minmax-auto-row": case("100px", "minmax(auto, 40px)", [content(height="50%")], width="200px"),
    "percent-height-min-content-row": case("100px", "min-content", [content(height="50%")], width="200px"),
    "percent-height-max-content-row": case("100px", "max-content", [content(height="50%")], width="200px"),
    "percent-height-flexible-row": case("100px", "1fr", [content(height="50%")], width="200px"),
    "percent-height-flexible-row-definite": case(
        "100px", "1fr 1fr", [content(height="50%"), box()], width="200px", height="90px"),
    "percent-height-align-end": case(
        "50px 50px", None, [content(height="50%", align_self="end"), box(height="40px")], width="200px"),
    "stretch-percent-minimum-alone": case("100px", None, [content(min_height="150%")], width="200px"),
    "percent-min-height-start": case(
        "100px", None, [content(min_height="150%", align_self="start")], width="200px"),
    "stretch-percent-maximum-alone": case("100px", None, [content(max_height="50%")], width="200px"),
    "percent-height-with-minimum": case(
        "100px", None, [content(height="50%", min_height="20px")], width="200px"),
    "percent-height-with-maximum": case(
        "100px", None, [content(height="50%", max_height="5px")], width="200px"),
    "percent-height-inline-grid": case("100px", None, [content(height="50%")], display="inline-grid"),
    "percent-height-min-height-grid": case(
        "100px", None, [content(height="50%")], width="200px", min_height="80px"),
    "percent-height-of-percent-grid": case(
        "100px", None, [content(height="50%")], width="200px", height="50%"),
}

# Percentage tracks and gutters of a grid whose size depends on them (CSS
# Grid 2, 7.2.1 and 8.1).
PERCENT_TRACKS = {
    "fixed": "50% 30px", "auto": "20% auto", "minimum": "minmax(50%, auto) 10px",
    "maximum": "minmax(auto, 50%) 40px", "fit-content": "fit-content(10%) 40px", "calc": "calc(10% + 4px) 30px",
}
for name, template in PERCENT_TRACKS.items():
    CASES[f"percent-rows-{name}"] = case("50px", template, [content(), box()], width="60px")
    CASES[f"percent-rows-{name}-minimum"] = case("50px", template, [content(), box()], width="60px", min_height="90px")
    CASES[f"percent-columns-{name}"] = case(template, None, [content(), box()], display="inline-grid")
CASES |= {
    "percent-rows-item": case("50px", "50% 30px", [content(height="50%"), box()], width="60px"),
    "percent-row-gap": case("50px", None, [content(), box(), box()], width="60px", row_gap="10%"),
    "percent-row-gap-end": case("50px", None, [content(), box(), box()], width="60px", row_gap="10%",
                                align_content="end"),
    "percent-row-gap-minimum": case("50px", None, [content(), box(), box()], width="60px", row_gap="10%",
                                    min_height="90px"),
    "percent-row-gap-flexible": case("50px", "1fr 1fr", [content(), box()], width="60px", row_gap="10%",
                                     min_height="90px"),
    "percent-column-gap": case("auto auto auto", None, [content(), box(), box()], display="inline-grid",
                               column_gap="10%"),
}

# Minimum contributions of items to `auto` tracks of a definite grid (CSS Grid
# 2, 6.6): a percentage minimum size counts as zero, and the automatic minimum
# size of a scroll container is zero. The items hold 17x13 content.
MINIMUM_ITEMS = {
    "percent-minimum": [{"min-": "100%"}],
    "percent-minimum-and-size": [{"min-": "100%", "": "50%"}],
    "percent-minimum-and-maximum": [{"min-": "100%", "max-": "50%"}],
    "fixed-minimum": [{"min-": "5px"}],
    "scroll": [{"overflow": "hidden"}],
    "scroll-percent": [{"overflow": "hidden", "": "50%"}],
    "scroll-and-content": [{"overflow": "hidden"}, {}],
    "content-and-scroll": [{}, {"overflow": "hidden"}],
    "both-scroll": [{"overflow": "hidden"}, {"overflow": "hidden"}],
    "scroll-padding": [{"overflow": "hidden", "padding": "2px"}],
}
MINIMUM_TRACKS = {
    "auto": "auto auto", "auto-flexible": "auto 1fr", "flexible": "1fr 1fr", "minmax": "minmax(auto, 12px) auto",
    "min-content": "min-content auto", "fit-content": "fit-content(9px) auto",
}
for item_name, declarations in MINIMUM_ITEMS.items():
    for track_name, template in MINIMUM_TRACKS.items():
        for size, room in (("8px", "tight"), ("20px", "some"), ("60px", "ample")):
            for axis, side in (("height", "top"), ("width", "left")):
                items = []
                for item in declarations:
                    style = {}
                    for name, value in item.items():
                        if name == "overflow":
                            style |= {"overflow-x": value, "overflow-y": value}
                        elif name == "padding":
                            style[f"padding-{side}"] = value
                        else:
                            style[f"{name}{axis}"] = value
                    items.append({"style": style, "content": [17, 13]})
                key = f"minimum-{axis}-{item_name}-{track_name}-{room}"
                if axis == "height":
                    CASES[key] = case("30px", template, items, (), lines(3), width="60px", height=size,
                                      align_content="start")
                else:
                    CASES[key] = case(template, None, [i | {"style": i["style"] | {"grid-column": str(n + 1)}}
                                                       for n, i in enumerate(items)],
                                      lines(3), width=size, justify_content="start")
CASES["minimum-height-scroll-spanning"] = case(
    "30px", "auto auto", [content(overflow_x="hidden", overflow_y="hidden", grid_row="1 / 3")], (), lines(3),
    width="60px", height="8px", align_content="start")

# The minimum and maximum sizes of a stretched item, and the maximum size of a
# track that is smaller than the content.
CASES |= {
    "stretch-maximum": case("50px 50px", None, [content(max_height="20px"), box(height="40px")], width="100px"),
    "stretch-percent-maximum": case(
        "50px 50px", None, [content(max_height="50%", padding_top="4px"), box(height="40px")], width="100px"),
    "stretch-border-box-maximum": case(
        "50px 50px", None,
        [content(max_height="20px", padding_top="4px", box_sizing="border-box"), box(height="40px")], width="100px"),
    "stretch-percent-minimum": case(
        "50px 50px", None, [content(min_height="120%", padding_top="4px"), box(height="40px")], width="100px"),
    "small-maximum-rows": case("50px", "minmax(auto, 5px) auto", [content(), content()], (), lines(3), width="100px"),
    "small-maximum-rows-fixed-item": case(
        "50px", "minmax(auto, 5px) auto", [content(height="11px"), content()], (), lines(3), width="100px"),
    "small-maximum-rows-fixed-minimum": case(
        "50px", "minmax(auto, 5px) auto", [content(min_height="11px"), content()], (), lines(3), width="100px"),
    "small-maximum-rows-spanning": case(
        "50px 50px", "minmax(auto, 5px) minmax(auto, 4px)", [content(grid_row="1 / 3")], (), lines(3), width="100px"),
    "small-maximum-columns": case(
        "minmax(auto, 5px) auto", None, [content(), content()], lines(3), display="inline-grid"),
    "small-maximum-columns-definite": case(
        "minmax(auto, 5px) 30px", None, [content(), content()], lines(3), width="100px"),
}


def axis_case(rows: bool, template, items: list[dict], size: dict[str, str], probes: int = 3, **style: str) -> dict:
    """A grid with one item in each track of `template` along one axis. The
    names of the declarations leave out `width` or `height`; `track` places an
    item, and `content` is the size of its content in the axis."""
    axis, side, other = ("height", "top", "width") if rows else ("width", "left", "height")
    placed = []
    for index, item in enumerate(items):
        declarations = {f"grid-{'row' if rows else 'column'}": item.get("track", str(index + 1))}
        for name, value in item.items():
            if name == "overflow":
                declarations |= {"overflow-x": value, "overflow-y": value}
            elif name in ("padding", "margin"):
                declarations[f"{name}-{side}"] = value
            elif name not in ("track", "content"):
                declarations[f"{name}{axis}"] = value
        room = item.get("content", 13)
        placed.append({"style": declarations, "content": [17, room] if rows else [room, 13]})
    style = {f"{name}{axis}": value for name, value in size.items()} | _css(style)
    if rows:
        return case("30px", template, placed, (), lines(probes), **{other: "60px"}, **style)
    return case(template, None, placed, lines(probes), (), **style)


# Items in tracks with a fixed minimum (CSS Grid 2, 12.4 and 12.5): they never
# raise the base size of such a track, only its growth limit.
FIXED_MINIMUM_TRACKS = {
    "0-flexible": "minmax(0px, 1fr) minmax(0px, 1fr)",
    "100-flexible": "minmax(100px, 1fr) minmax(100px, 1fr)",
    "0-auto": "minmax(0px, auto) 40px",
    "50-auto": "minmax(50px, auto) 40px",
    "50-max-content": "minmax(50px, max-content) 40px",
    "50-fixed": "minmax(50px, 120px) 40px",
    "fill": [[FILL, "minmax(100px, 1fr)"]],
    "fit": [[FIT, "minmax(100px, 1fr)"]],
    "fixed-and-flexible": "200px minmax(0px, 1fr)",
}
WIDE_ITEMS = {
    "auto": {}, "percent-100": {"": "100%"}, "percent-50": {"": "50%"}, "scroll": {"overflow": "hidden"},
    "scroll-percent": {"overflow": "hidden", "": "100%"}, "minimum": {"min-": "120px"},
    "spanning": {"track": "1 / 3"},
}
for axis, rows in (("height", True), ("width", False)):
    for track_name, template in FIXED_MINIMUM_TRACKS.items():
        for item_name, item in WIDE_ITEMS.items():
            CASES[f"fixed-minimum-{axis}-{track_name}-{item_name}"] = axis_case(
                rows, template, [item | {"content": 500}, {"track": "2"}], {"": "300px"})
        CASES[f"fixed-minimum-{axis}-{track_name}-second"] = axis_case(
            rows, template, [{}, {"content": 500}], {"": "300px"})

# Flexible tracks (CSS Grid 2, 12.5 and 12.7): an item that spans one has no
# automatic minimum size, and a grid of automatic height gives each of its
# rows the same `1fr`, within its own minimum and maximum height.
FLEXIBLE_TRACKS = {
    "equal": "1fr 1fr", "unequal": "1fr 2fr", "auto": "auto 1fr", "fixed": "40px 1fr",
    "min-content": "min-content 1fr", "small-factors": "0.25fr 0.25fr",
}
SPANNING_ITEMS = {
    "auto": {}, "percent": {"": "50%"}, "scroll": {"overflow": "hidden"}, "minimum": {"min-": "250px"},
    "fixed": {"": "400px"}, "padding": {"padding": "9px"},
}
for axis, rows in (("height", True), ("width", False)):
    for track_name, template in FLEXIBLE_TRACKS.items():
        for item_name, item in SPANNING_ITEMS.items():
            CASES[f"flexible-{axis}-{track_name}-spanning-{item_name}"] = axis_case(
                rows, template, [item | {"track": "1 / 3", "content": 500}, {"track": "1"}], {"": "300px"})
        CASES[f"flexible-{axis}-{track_name}-single"] = axis_case(
            rows, template, [{"content": 60}, {"content": 90}], {"": "300px"})
for track_name, template in FLEXIBLE_TRACKS.items():
    for size_name, size in {"none": {}, "minimum": {"min-": "300px"}, "maximum": {"max-": "100px"},
                            "large-maximum": {"max-": "900px"}}.items():
        for item_name, items in {
            "single": [{"content": 60}, {"content": 90}],
            "scroll": [{"content": 60, "overflow": "hidden"}, {"content": 90, "overflow": "hidden"}],
            "spanning": [{"track": "1 / 3", "content": 120}, {"track": "1"}],
        }.items():
            CASES[f"flexible-automatic-height-{track_name}-{item_name}-{size_name}"] = axis_case(
                True, template, items, size, row_gap="10px")
# What truncation to layout units takes from a track goes to the next.
for template, count in (("1fr 1fr 1fr", 3), ("1fr 2fr", 2), ("2fr 1fr", 2), ("1fr 2fr 3fr", 3), ("1fr 40px 2fr", 3),
                        ("0.3fr 0.2fr 0.4fr", 3), ("1fr 1fr 1fr 1fr 1fr 1fr 1fr", 7)):
    for size in ("100px", "200px", "301px", "77.7px"):
        for axis, rows in (("height", True), ("width", False)):
            CASES[f"flexible-{axis}-rounding-{template.replace(' ', '-').replace('.', '')}-{size[:-2].replace('.', '-')}"] = (
                axis_case(rows, template, [{"content": 3}] * count, {"": size}, count + 1))
CASES["flexible-width-rounding-inflexible"] = axis_case(
    False, "1fr 1fr 1fr 1fr", [{"content": 3}, {"content": 60}, {"content": 3}, {"content": 3}], {"": "100px"}, 5)
SHELL = [{"content": 30}, {"content": 1000, "overflow": "hidden"}, {"content": 40}]
for size_name, size in {"none": {}, "size": {"": "300px"}, "minimum": {"min-": "300px"},
                        "maximum": {"max-": "300px"}}.items():
    CASES[f"flexible-middle-{size_name}"] = axis_case(True, "auto 1fr auto", SHELL, size, 4)
    CASES[f"flexible-middle-fixed-minimum-{size_name}"] = axis_case(
        True, "auto minmax(0px, 1fr) auto", [SHELL[0], {"content": 1000}, SHELL[2]], size, 4)

# The minimum and maximum sizes of items in the inline axis.
for name, item in {
    "maximum": content(max_width="50px"),
    "maximum-border-box": content(max_width="50px", padding_left="6px", box_sizing="border-box"),
    "maximum-content-box": content(max_width="50px", padding_left="6px"),
    "maximum-percent": content(max_width="25%"),
    "maximum-small": content(max_width="5px"),
    "minimum": content(min_width="260px"),
    "minimum-percent": content(min_width="120%"),
    "minimum-above-maximum": content(min_width="80px", max_width="50px"),
    "maximum-margins": content(max_width="50px", margin_left="3px", margin_right="4px"),
    "maximum-centred": content(max_width="10px", margin_left="auto", margin_right="auto"),
    "minimum-centred": content(min_width="70px", margin_left="auto", margin_right="auto"),
    "maximum-justified": content(max_width="10px", justify_self="end"),
    "minimum-justified": content(min_width="70px", justify_self="end"),
}.items():
    for track_name, template in (("fixed", "200px"), ("flexible", "1fr"), ("two", "1fr 1fr"), ("narrow", "20px")):
        CASES[f"stretch-inline-{name}-{track_name}"] = case(template, None, [item, box()], width="200px")

# Items that are larger than their area overflow it on the side they are
# aligned away from.
for align in ("start", "center", "end"):
    CASES[f"overflow-inline-{align}"] = case("20px", None, [box("50px", "10px", justify_self=align)], width="200px")
    CASES[f"overflow-block-{align}"] = case("50px", "20px", [box("50px", "60px", align_self=align)], width="200px")

# Percentages in the padding of a stretched item resolve against the inline
# size of its area in both axes.
CASES |= {
    "stretch-percent-padding-maximum": case(
        "200px", "400px", [content(padding_top="10%", padding_bottom="10%", max_height="100px")], width="200px"),
    "stretch-percent-padding-minimum": case(
        "300px", "40px", [content(padding_top="10%", min_height="50px")], width="300px"),
    "stretch-percent-padding-border-box": case(
        "300px", "40px", [content(padding_top="10%", min_height="50px", box_sizing="border-box")], width="300px"),
    "stretch-percent-padding-percent-maximum": case(
        "200px", "400px", [content(padding_top="10%", max_height="50%")], width="200px"),
    "stretch-percent-padding-inline-maximum": case(
        "200px", "400px", [content(padding_left="10%", max_width="50%")], width="200px"),
}

# Auto-repeat counts (CSS Grid 2, 7.2.3.2).
LAST = {"grid_column": "-2 / -1"}
LAST_ROW = {"grid_row": "-2 / -1"}


def repeat_columns(template: list, **style: str) -> dict:
    return case(template, None, [box("5px", "5px"), box("5px", "5px", **LAST)], **style)


def repeat_rows(template: list, **style: str) -> dict:
    return case("20px", template, [box("5px", "5px"), box("5px", "5px", **LAST_ROW)],
                **{"width": "40px", **style})


REPEATS = {
    "one": [[FILL, "50px"]],
    "two": [[FILL, "30px 40px"]],
    "beside-fixed": ["25px", [FILL, "30px 40px"], "45px"],
    "minmax-fixed": [[FILL, "minmax(20px, 50px)"]],
    "minmax-reversed": [[FILL, "minmax(50px, 20px)"]],
    "minmax-auto-maximum": [[FILL, "minmax(50px, auto)"]],
    "minmax-auto-minimum": [[FILL, "minmax(auto, 50px)"]],
    "beside-minmax": ["minmax(10px, 60px)", [FILL, "40px"]],
    "percent": [[FILL, "20%"]],
    "tiny": [[FILL, "0.25px"]],
}
SIZES = {
    "size": {"": "200px"},
    "maximum": {"max-": "200px"},
    "minimum": {"min-": "200px"},
    "minimum-below-maximum": {"min-": "110px", "max-": "200px"},
    "minimum-above-maximum": {"min-": "240px", "max-": "120px"},
    "size-above-maximum": {"": "300px", "max-": "200px"},
    "size-below-minimum": {"": "60px", "min-": "200px"},
}
for size_name, sizes in SIZES.items():
    for repeat_name, template in REPEATS.items():
        for gap in ("0px",) if repeat_name in ("percent", "tiny") else ("10px",):
            key = f"{repeat_name}-{size_name}-gap-{gap}"
            CASES[f"repeat-rows-{key}"] = repeat_rows(
                template, row_gap=gap, **{f"{prefix}height": value for prefix, value in sizes.items()})
            CASES[f"repeat-columns-{key}"] = repeat_columns(
                template, column_gap=gap, display="inline-grid",
                **{f"{prefix}width": value for prefix, value in sizes.items()})
            if size_name in ("maximum", "minimum", "minimum-above-maximum"):
                CASES[f"repeat-block-columns-{key}"] = repeat_columns(
                    template, column_gap=gap, **{f"{prefix}width": value for prefix, value in sizes.items()})
for sizing in ("content-box", "border-box"):
    for name in ("height", "min-height", "max-height"):
        CASES[f"repeat-rows-{name}-{sizing}"] = repeat_rows(
            [[FILL, "30px"]], padding_top="13px", padding_bottom="8px", box_sizing=sizing, **{name: "150px"})
    for name in ("width", "min-width", "max-width"):
        CASES[f"repeat-columns-{name}-{sizing}"] = repeat_columns(
            [[FILL, "30px"]], display="inline-grid", padding_left="13px", padding_right="8px",
            box_sizing=sizing, **{name: "150px"})
for name in ("height", "min-height", "max-height"):
    CASES[f"repeat-rows-percent-{name}"] = repeat_rows([[FILL, "50px"]], **{name: "50%"})
CASES |= {
    "repeat-rows-ratio": repeat_rows([[FILL, "50px"]], width="200px", aspect_ratio="1 / 1"),
    "repeat-columns-ratio": repeat_columns([[FILL, "50px"]], height="200px", aspect_ratio="1 / 1",
                                           display="inline-grid"),
    "repeat-rows-fit-minimum": repeat_rows([[FIT, "50px"]], min_height="230px", row_gap="10px"),
    "repeat-rows-stretched": case("20px", [[FILL, "50px"]], [box("5px", "5px", **LAST_ROW)],
                                  position="absolute", top="0px", bottom="0px", width="40px"),
}

SCRIPT = """
(() => {
  const spec = %s;
  document.body.style.margin = '0';
  const wrapper = document.createElement('div');
  wrapper.style.cssText = 'position: absolute; left: 0; top: 0; width: 800px; height: 600px';
  document.body.append(wrapper);
  const set = (element, style) => {
    for (const [name, value] of Object.entries(style)) {
      element.style.setProperty(name, value);
      if (!element.style.getPropertyValue(name)) throw new Error(`${name}: ${value}`);
    }
  };
  const text = (template) => template === null ? 'none' : typeof template === 'string' ? template :
    template.map((piece) => typeof piece === 'string' ? piece : `repeat(${piece[0]}, ${piece[1]})`).join(' ');
  const grid = document.createElement('div');
  grid.style.position = 'relative';
  set(grid, spec.style);
  set(grid, {'grid-template-columns': text(spec.columns), 'grid-template-rows': text(spec.rows)});
  wrapper.append(grid);
  const items = spec.items.map((item) => {
    const element = document.createElement('div');
    set(element, item.style);
    if (item.content) {
      const inner = document.createElement('div');
      set(inner, {width: `${item.content[0]}px`, height: `${item.content[1]}px`});
      element.append(inner);
    }
    grid.append(element);
    return element;
  });
  const probe = (property) => ([start, end]) => {
    const element = document.createElement('div');
    set(element, {position: 'absolute', left: '0px', top: '0px', right: '0px', bottom: '0px',
                  [property]: `${start} / ${end}`});
    grid.append(element);
    return element;
  };
  const columns = spec['column-probes'].map(probe('grid-column'));
  const rows = spec['row-probes'].map(probe('grid-row'));
  const rect = (element) => {
    const value = element.getBoundingClientRect();
    return [value.x, value.y, value.width, value.height];
  };
  const style = getComputedStyle(grid);
  return JSON.stringify({
    grid: rect(grid),
    tracks: [style.gridTemplateColumns, style.gridTemplateRows],
    items: items.map(rect),
    'column-areas': columns.map(rect).map(([x, , width]) => [x, width]),
    'row-areas': rows.map(rect).map(([, y, , height]) => [y, height]),
  });
})()
"""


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
    with tempfile.TemporaryDirectory(prefix="div-grid-oracle-pages-") as directory:
        page = Path(directory) / "page.html"
        page.write_text("<!DOCTYPE html><html><body></body></html>", encoding="utf-8")
        with base.LinuxChrome(args.chrome) as chrome:
            for case_id, case_spec in CASES.items():
                chrome.load(page)
                results[case_id] = case_spec | {"chromium": json.loads(
                    chrome.evaluate(SCRIPT % json.dumps(case_spec)))}
    lines_out = [f" {json.dumps(case_id)}: {json.dumps(value, separators=(',', ':'))}"
                 for case_id, value in results.items()]
    head = json.dumps({"chromium": base.CHROMIUM_VERSION, "platform": "linux",
                       "viewport": [WIDTH, HEIGHT]})[:-1]
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with open(args.output, "x", encoding="utf-8", newline="\n") as output:
        output.write(f"{head}, \"cases\": {{\n" + ",\n".join(lines_out) + "\n}}\n")
    print(f"{len(results)} cases")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
