#!/usr/bin/env python3
"""Record where pinned Chromium puts boxes that are placed against an anchor.

CSS Anchor Positioning 1: `position-area`, `anchor()`, `anchor-size()`,
`anchor-center`, `position-try-fallbacks` with and without `@position-try`
rules, `position-try-order`, `position-visibility` and `anchor-scope`; in
both directions, in vertical writing modes, in scroll containers and with
anchors that are positioned themselves. The trees are plain boxes without
text, in the format of `grid-layout-v1`, with two more keys: `scroll` gives
the scroll offset of a box by its number, and `hits` names for each box the
box that is hit at its middle. `then` has more scroll offsets, one after the
other, and `later` the rectangles after each. `values` has what `getComputedStyle` gives for
a declaration, or null when Chromium does not know it:

    python3 tools/qualification/capture_anchor_positioning_oracle.py --chrome <pinned chrome>
"""
from __future__ import annotations

import argparse
import importlib.util
import json
import os
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BASE = ROOT / "tools/qualification/capture_document_root_oracle.py"
FIXTURES = ROOT / "tests/fidelity/fixtures/anchor-positioning-v1"
# The part of the 640x480 window that is left for the page.
WIDTH, HEIGHT = 640, 360

SHEET = """
@position-try --below { position-area: bottom; }
@position-try --right { position-area: right; margin: 0 0 0 5px; }
@position-try --corner { inset: auto auto 0 0; position-area: none; }
@position-try --by-function { inset: auto; top: anchor(bottom); left: anchor(right); position-area: none; }
@position-try --narrow { position-area: bottom; width: 30px; height: 15px; }
@position-try --start { position-area: none; inset: 3px auto auto 4px; align-self: start; }
@position-try --other-anchor { position-anchor: --b; inset: auto; bottom: anchor(top); left: anchor(right); position-area: none; }
@position-try --below { position-area: bottom span-right; }
"""

CASES: dict[str, dict] = {}
BLOCK = "display: flow-root; position: relative; width: 300px; height: 200px"
ANCHOR = "anchor-name: --a; margin: 70px 0 0 100px; width: 40px; height: 30px"
BOX = "position: absolute; position-anchor: --a"
CHILD = ["width: 50px; height: 20px"]


def case(name: str, tree: list, scroll: dict | None = None, then: list | None = None) -> None:
    if name in CASES:
        raise SystemExit(f"duplicate case {name}")
    CASES[name] = {"tree": tree} | ({"scroll": scroll} if scroll else {}) | ({"then": then} if then else {})


def add(name: str, style: str, *children: list, block: str = "", anchor: str = "") -> None:
    """A box in the usual block with the usual anchor."""
    case(name, [f"{BLOCK}; {block}", [f"{ANCHOR}; {anchor}"], [f"{BOX}; {style}", *(children or [CHILD])]])


# The grid of areas.
COLUMNS = ["left", "center", "right", "span-left", "span-right", "span-all"]
ROWS = ["top", "center", "bottom", "span-top", "span-bottom", "span-all"]
for row in ROWS:
    for column in COLUMNS:
        add(f"area-{row}-{column}", f"position-area: {row} {column}")
ONE = [
    "top", "left", "center", "right", "bottom", "span-all", "span-top", "span-left", "start", "end",
    "span-start", "span-end", "self-start", "self-end", "span-self-start", "block-start", "block-end",
    "inline-start", "inline-end", "span-block-start", "span-inline-end", "x-start", "x-end", "y-start",
    "y-end", "span-x-start", "span-y-end", "self-block-start", "self-inline-end", "self-x-start",
    "self-y-end", "span-self-x-end", "span-self-y-start", "span-self-block-end", "span-self-inline-start",
]
TWO = [
    "start end", "end start", "center start", "self-start self-end", "block-start inline-end",
    "inline-start block-end", "x-start y-end", "right top", "span-left bottom", "span-end center",
    "self-x-end self-y-start", "span-all start",
]
MODES = {
    "ltr": ("", ""),
    "rtl": ("direction: rtl", ""),
    "self-rtl": ("", "direction: rtl"),
    "vertical-rl": ("writing-mode: vertical-rl", ""),
    "self-vertical-lr": ("", "writing-mode: vertical-lr"),
    "vertical-lr-rtl": ("writing-mode: vertical-lr; direction: rtl", ""),
}
for mode, (block, own) in MODES.items():
    # The anchor is placed physically, so that only the area changes.
    for area in ONE + TWO:
        case(f"mode-{mode}-{area.replace(' ', '-')}", [
            f"{BLOCK}; {block}",
            ["anchor-name: --a; position: absolute; left: 100px; top: 70px; width: 40px; height: 30px"],
            [f"{BOX}; {own}; position-area: {area}", CHILD],
        ])

WIDE = ["width: 280px; height: 20px"]
TALL = ["width: 50px; height: 190px"]
HUGE = ["width: 350px; height: 250px"]
FLEXIBLE = ["display: flex; flex-wrap: wrap", *([["width: 30px; height: 10px"]] * 12)]
for area in ["top", "bottom", "left", "right", "top left", "bottom right", "bottom span-left",
             "top span-right", "center", "span-all", "right span-bottom"]:
    key = area.replace(" ", "-")
    for name, child in {"wide": WIDE, "tall": TALL, "huge": HUGE, "flexible": FLEXIBLE}.items():
        add(f"content-{key}-{name}", f"position-area: {area}", child)
    for number, style in enumerate([
        "width: 100%; height: 50%",
        "width: 60px; height: 24px; margin: 3px 5px 7px 9px",
        "width: 60px; height: 24px; inset: 2px 4px 6px 8px",
        "inset: 0; margin: auto; width: 20px; height: 10px",
        "padding: 10%; margin: 5%; max-width: 50%; min-height: 30%",
        "width: 60px; height: 24px; place-self: center",
        "place-self: stretch",
        "width: 60px; height: 24px; justify-self: start; align-self: end",
        "width: 60px; height: 24px; place-self: anchor-center",
        "top: 5px; left: 6px; width: 20px; height: 10px",
        "width: stretch; height: stretch",
        "width: 200px; height: 150px; place-self: unsafe center",
        "width: 200px; height: 150px; place-self: safe end",
    ]):
        add(f"sized-{key}-{number}", f"position-area: {area}; {style}")

# An anchor at or beyond an edge of the containing block.
for name, place in {
    "corner": "margin: 0", "outside": "margin: -50px 0 0 -60px", "far": "margin: 190px 0 0 280px",
    "beyond": "margin: 250px 0 0 340px", "large": "margin: -10px; width: 340px; height: 240px",
    "fraction": "margin: 70.3px 0 0 100.6px; width: 40.4px; height: 30.2px",
}.items():
    for area in ["top", "bottom", "left", "bottom right", "center", "span-all", "top span-left"]:
        add(f"edge-{name}-{area.replace(' ', '-')}", f"position-area: {area}", anchor=place)
add("block-padding", "position-area: bottom right", block="padding: 5px 7px 9px 11px; border: 3px solid black")
add("block-padding-function", "top: anchor(bottom); left: anchor(right)", block="padding: 5px 7px 9px 11px; border: 3px solid black")

# anchor-center without an area.
for number, style in enumerate([
    "justify-self: anchor-center", "align-self: anchor-center", "place-self: anchor-center",
    "justify-self: anchor-center; top: anchor(bottom)", "place-self: anchor-center; inset: 0",
    "place-self: anchor-center; inset: 0; width: 60px; height: 30px",
    "justify-self: anchor-center; width: 260px; height: 10px", "justify-self: anchor-center; left: 90px",
    "justify-self: anchor-center; width: 260px; height: 10px; left: 0; right: 0",
    "justify-self: anchor-center; margin: 0 20px 0 0; width: 60px; height: 10px",
]):
    add(f"center-{number}", style)
    add(f"center-wide-{number}", style, WIDE)
    add(f"center-flexible-{number}", style, FLEXIBLE)
    add(f"center-edge-{number}", style, anchor="margin: 190px 0 0 280px")
    add(f"center-rtl-{number}", style, block="direction: rtl", anchor="margin: 70px 100px 0 0")

# anchor()
SIDES = ["top", "bottom", "left", "right", "start", "end", "self-start", "self-end", "center",
         "inside", "outside", "0%", "25%", "150%", "-10%"]
for side in SIDES:
    for inset in ["top", "right", "bottom", "left"]:
        add(f"function-{inset}-{side}", f"{inset}: anchor({side})")
for mode, (block, own) in list(MODES.items())[1:]:
    for side in ["start", "end", "self-start", "self-end", "inside", "25%"]:
        for inset in ["top", "left", "right", "bottom"]:
            case(f"function-{mode}-{inset}-{side}", [
                f"{BLOCK}; {block}",
                ["anchor-name: --a; position: absolute; left: 100px; top: 70px; width: 40px; height: 30px"],
                [f"{BOX}; {own}; {inset}: anchor({side})", CHILD],
            ])
for number, style in enumerate([
    "top: calc(anchor(bottom) + 8px); left: calc(anchor(left) - 1em)",
    "top: max(anchor(bottom), 150px); left: min(anchor(left), 10%)",
    "top: anchor(--a bottom); left: anchor(right --a)",
    "top: anchor(--missing bottom, 12px); left: anchor(--missing left, 10%)",
    "top: anchor(--missing bottom); left: 7px",
    "top: anchor(left, 13px); left: anchor(top, 14px)",
    "top: anchor(left); left: 7px",
    "inset: anchor(top) anchor(right) anchor(bottom) anchor(left)",
    "top: anchor(top); bottom: anchor(bottom); left: anchor(right); right: 0",
    "top: anchor(bottom); left: anchor(left); right: anchor(right)",
    "inset-block-start: anchor(end); inset-inline-start: anchor(start)",
    "inset-area: bottom; top: anchor(bottom)",
    "width: anchor(right); height: 10px",
    "margin-top: anchor(bottom)",
    "position-anchor: --missing; top: anchor(bottom); left: 3px",
    "position-anchor: auto; top: anchor(bottom, 4px); left: 3px",
    "position: fixed; top: anchor(bottom); left: anchor(right)",
    "position: relative; top: anchor(bottom); left: 5px",
    "top: anchor(--missing top, anchor(bottom)); left: anchor(--missing top, anchor(--a right))",
    "top: calc(anchor(bottom) / 2 + anchor(top) / 2); left: 0",
    "top: 0; left: 0; transform: translate(10px, 5px); margin-left: 10px",
    "bottom: anchor(top); right: anchor(left); margin: 4px",
    "top: anchor(bottom); left: anchor(right); width: 300px; height: 10px",
    "top: 100%; left: anchor(50%)",
]):
    add(f"expression-{number}", style)

# anchor-size()
SIZES = ["", "width", "height", "block", "inline", "self-block", "self-inline", "--a width", "height --a",
         "--missing width, 33px", "--missing width"]
for size in SIZES:
    key = size.replace(" ", "-").replace(",", "") or "none"
    for prop in ["width", "height", "min-width", "max-height", "margin-left", "top"]:
        add(f"size-{prop}-{key}", f"{prop}: anchor-size({size}); left: 3px")
add("size-calc", "width: calc(anchor-size(width) * 2 + 1px); height: max(anchor-size(height), 50px); left: anchor(left); top: anchor(bottom)")
add("size-border-box", "box-sizing: border-box; padding: 4px; width: anchor-size(width); min-height: anchor-size(height)")
add("size-min-width", "position-area: bottom span-right; min-width: anchor-size(width)", ["width: 10px; height: 10px"])
add("size-vertical", "width: anchor-size(inline); height: anchor-size(block)", block="writing-mode: vertical-rl")
add("size-self-vertical", "writing-mode: vertical-rl; width: anchor-size(self-inline); height: anchor-size(self-block)")

# Fallbacks. The box fits below the usual anchor and not above a high one.
PLACES = {
    "middle": "", "high": "margin: 10px 0 0 100px", "low": "margin: 165px 0 0 100px",
    "left": "margin: 70px 0 0 10px", "right": "margin: 70px 0 0 250px", "corner": "margin: 5px 0 0 5px",
    "far-corner": "margin: 165px 0 0 255px",
}
FALLBACKS = [
    "position-area: top; position-try-fallbacks: flip-block",
    "position-area: bottom; position-try-fallbacks: flip-block",
    "position-area: left; position-try-fallbacks: flip-inline",
    "position-area: right; position-try-fallbacks: flip-inline",
    "position-area: bottom span-right; position-try-fallbacks: flip-inline, flip-block, flip-block flip-inline",
    "position-area: top left; position-try-fallbacks: flip-start",
    "position-area: top; position-try-fallbacks: left, right, bottom",
    "position-area: top; position-try-fallbacks: --below",
    "position-area: left; position-try-fallbacks: --right, --corner",
    "position-area: top; position-try-fallbacks: --by-function, --corner",
    "position-area: top; position-try-fallbacks: --unknown, --start",
    "position-area: left; position-try-fallbacks: --right flip-inline, --right",
    "bottom: anchor(top); left: anchor(left); position-try-fallbacks: flip-block, flip-inline, flip-block flip-inline",
    "top: anchor(bottom); right: anchor(right); margin: 0 0 6px 3px; position-try-fallbacks: flip-block flip-inline",
    "top: calc(anchor(bottom) + 4px); left: anchor(center); position-try-fallbacks: flip-block, flip-start",
    "position-area: bottom; margin-top: 8px; position-try-fallbacks: flip-block",
    "position-area: top; position-try: most-height flip-block",
    "position-area: left; position-try: most-width flip-inline",
    "position-area: top; position-try-order: most-block-size; position-try-fallbacks: flip-block, left",
    "position-area: right; position-try: most-inline-size flip-inline, bottom",
    "position-area: top right; position-try-fallbacks: flip-x, flip-y, flip-x flip-y",
]
for place, anchor in PLACES.items():
    for number, style in enumerate(FALLBACKS):
        add(f"try-{place}-{number}", style, ["width: 60px; height: 50px"], anchor=anchor)
        add(f"try-large-{place}-{number}", style, ["width: 120px; height: 110px"], anchor=anchor)
for place in ["high", "low", "corner"]:
    add(f"try-tooltip-{place}", "position-area: top; width: max-content; margin: 6px; position-try-fallbacks: --narrow, flip-block",
        ["width: 60px; height: 50px"], anchor=PLACES[place])
    add(f"try-percent-{place}", "position-area: top; height: 100%; width: 20px; position-try-fallbacks: flip-block", anchor=PLACES[place])
    add(f"try-static-{place}", "inset: auto; position-try-fallbacks: --start, --corner", ["width: 60px; height: 170px"], anchor=PLACES[place])

# A percentage of `anchor()` that is a sum, and one that is a fallback.
for number, inset in enumerate(["top: anchor(calc(20% + 5%))", "top: anchor(max(10%, 25%))", "top: anchor(--missing top, 90%)",
                                "top: anchor(--missing top, calc(90% + 1px))", "top: anchor(--missing 10%, anchor(30%, 7%))"]):
    for place in ["middle", "low"]:
        add(f"try-sides-{place}-{number}", f"left: 0; {inset}; position-try-fallbacks: flip-block",
            ["width: 10px; height: 80px"], anchor=PLACES[place])
# A rule that names another anchor, also one that is scrolled.
for height in [20, 80, 120, 190]:
    for name, (block, scroll) in {"still": ("", None), "scrolled": ("overflow: hidden", {"2": [15, 25]})}.items():
        case(f"try-other-anchor-{name}-{height}", [
            BLOCK, ["anchor-name: --a; position: absolute; left: 100px; top: 150px; width: 40px; height: 30px"],
            [f"position: absolute; left: 150px; top: 20px; width: 100px; height: 100px; {block}",
             ["width: 200px; height: 300px; padding: 80px 0 0 30px; box-sizing: border-box", ["anchor-name: --b; width: 20px; height: 10px"]]],
            [f"{BOX}; left: 0; top: anchor(bottom); position-try-fallbacks: --other-anchor", [f"width: 10px; height: {height}px"]],
        ], scroll)

# Which anchor.
SMALL = "width: 20px; height: 10px"
case("which-last", [BLOCK, [f"anchor-name: --a; {SMALL}"], [f"anchor-name: --a; {SMALL}; margin-left: 50px"],
                    [f"{BOX}; position-area: right", CHILD], [f"anchor-name: --a; {SMALL}; margin-left: 90px"]])
case("which-list", [BLOCK, [f"anchor-name: --b, --a; {SMALL}; margin-left: 50px"], [f"{BOX}; position-area: right", CHILD],
                    [f"position: absolute; position-anchor: --b; top: anchor(bottom)", CHILD]])
case("which-hidden", [BLOCK, [f"anchor-name: --a; {SMALL}"], [f"anchor-name: --a; {SMALL}; display: none"], [f"{BOX}; position-area: right", CHILD]])
case("which-invisible", [BLOCK, [f"anchor-name: --a; {SMALL}; visibility: hidden"], [f"{BOX}; position-area: right", CHILD]])
case("which-earlier-abspos", [BLOCK, [f"anchor-name: --a; {SMALL}; position: absolute; left: 60px; top: 50px"], [f"{BOX}; position-area: right", CHILD]])
case("which-later-abspos", [BLOCK, [f"{BOX}; position-area: right; left: 0", CHILD], [f"anchor-name: --a; {SMALL}; position: absolute; left: 60px; top: 50px"]])
case("which-later-flow", [BLOCK, [f"{BOX}; position-area: right", CHILD], [f"anchor-name: --a; {SMALL}; margin: 40px"]])
case("which-chain", [BLOCK, [f"anchor-name: --a; {SMALL}; margin: 40px"], [f"{BOX}; anchor-name: --b; position-area: right", CHILD],
                     ["position: absolute; position-anchor: --b; position-area: bottom", CHILD]])
case("which-own-child", [BLOCK, [f"{BOX}; position-area: right; top: 3px", [f"anchor-name: --a; {SMALL}"]]])
case("which-containing-block", [f"{BLOCK}; anchor-name: --a", [f"{BOX}; position-area: center", CHILD], [f"{BOX}; top: anchor(bottom, 9px)", CHILD]])
case("which-outside-block", ["", [f"anchor-name: --a; {SMALL}; margin: 5px"], [BLOCK, [f"{BOX}; position-area: bottom right", CHILD], [f"{BOX}; left: anchor(right, 9px)", CHILD]]])
case("which-nested-anchor", [BLOCK, ["padding: 9px", ["position: relative; left: 5px; padding: 4px", [f"anchor-name: --a; {SMALL}"]]], [f"{BOX}; position-area: right", CHILD]])
case("which-fixed", [BLOCK, [f"anchor-name: --a; {SMALL}; margin: 40px"], [f"{BOX}; position: fixed; position-area: bottom right", CHILD]])
case("which-fixed-anchor", [BLOCK, [f"anchor-name: --a; {SMALL}; position: fixed; left: 70px; top: 30px"], [f"{BOX}; position: fixed; position-area: bottom right", CHILD], [f"{BOX}; position-area: bottom right", CHILD]])
case("which-nested-block", [BLOCK, [f"anchor-name: --a; {SMALL}; margin: 40px"], ["padding: 6px", [f"{BOX}; position-area: right", CHILD]]])
case("which-transform", [BLOCK, [f"anchor-name: --a; {SMALL}; margin: 40px; transform: translate(30px, 20px) scale(2)"], [f"{BOX}; position-area: right", CHILD], [f"{BOX}; width: anchor-size(width); top: anchor(bottom); left: anchor(right)", CHILD]])
case("which-transformed-parent", [BLOCK, ["transform: translate(30px, 20px)", [f"anchor-name: --a; {SMALL}; margin: 40px"]], [f"{BOX}; position-area: right", CHILD]])
case("which-flex-item", [f"{BLOCK}; display: flex; justify-content: center; align-items: center", [f"anchor-name: --a; {SMALL}"], [f"{BOX}; position-area: right", CHILD]])
case("which-grid-item", [f"{BLOCK}; display: grid; grid-template-columns: 1fr 1fr", [SMALL], [f"anchor-name: --a; {SMALL}"], [f"{BOX}; position-area: bottom", CHILD], [f"{BOX}; grid-column: 2; position-area: bottom", CHILD]])
for scope in ["none", "all", "--a", "--b", "--b, --a"]:
    row = [f"anchor-scope: {scope}; padding: 5px", [f"anchor-name: --a; {SMALL}"], [f"{BOX}; position-area: right", CHILD]]
    case(f"scope-{scope.replace(', ', '-')}", [BLOCK, row, row, [f"{BOX}; position-area: bottom", CHILD]])
case("scope-own", [BLOCK, [f"anchor-name: --a; anchor-scope: --a; {SMALL}", [f"{BOX}; position-area: right", CHILD]], [f"{BOX}; position-area: right; left: 5px", CHILD]])

# Scroll containers, and whether the box is shown.
SCROLLER = "overflow: hidden; width: 200px; height: 100px"
LONG = "width: 400px; height: 400px; padding: 60px 0 0 80px; box-sizing: border-box"
for name, (x, y) in {"start": (0, 0), "some": (30, 40), "cut": (90, 65), "out": (120, 200)}.items():
    for visibility in ["", "always", "anchors-visible", "no-overflow", "anchors-valid"]:
        shown = f"; position-visibility: {visibility}" if visibility else ""
        key = f"{name}-{visibility or 'initial'}"
        case(f"scroll-outside-{key}", [BLOCK, [SCROLLER, [LONG, [f"anchor-name: --a; {SMALL}"]]], [f"{BOX}; position-area: bottom right{shown}", CHILD]], {"1": [x, y]})
    case(f"scroll-inside-{name}", [BLOCK, [f"{SCROLLER}; position: relative", [LONG, [f"anchor-name: --a; {SMALL}"]], [f"{BOX}; position-area: bottom right", CHILD]]], {"1": [x, y]})
    case(f"scroll-fixed-{name}", [BLOCK, [SCROLLER, [LONG, [f"anchor-name: --a; {SMALL}"]]], [f"{BOX}; position: fixed; top: anchor(bottom); left: anchor(right)", CHILD]], {"1": [x, y]})
    case(f"scroll-one-axis-{name}", [BLOCK, [SCROLLER, [LONG, [f"anchor-name: --a; {SMALL}"]]], [f"{BOX}; top: anchor(bottom); left: 10px", CHILD]], {"1": [x, y]})
    case(f"scroll-other-anchor-{name}", [BLOCK, [SCROLLER, [LONG, [f"anchor-name: --a; {SMALL}"]]], ["position: absolute; top: anchor(--a bottom); left: 10px", CHILD]], {"1": [x, y]})
    case(f"scroll-try-{name}", [BLOCK, [SCROLLER, [LONG, [f"anchor-name: --a; {SMALL}"]]], [f"{BOX}; position-area: top; position-try-fallbacks: flip-block", ["width: 60px; height: 50px"]]], {"1": [x, y]})
# A fallback in use stays while it fits.
for name, fallbacks in {"flip": "flip-block", "two": "right, flip-block", "none": "none", "order": "flip-block; position-try-order: most-height"}.items():
    for area in ["top", "bottom"]:
        for order, (first, *rest) in {"down": (0, 75, 150, 190), "up": (190, 150, 75, 0), "back": (75, 0, 75, 190, 75)}.items():
            case(f"steps-{name}-{area}-{order}", [
                BLOCK, ["overflow: hidden; width: 200px; height: 200px",
                        ["height: 600px; padding: 190px 0 0 80px; box-sizing: border-box", [f"anchor-name: --a; {SMALL}"]]],
                [f"{BOX}; position-area: {area}; position-try-fallbacks: {fallbacks}", ["width: 60px; height: 60px"]],
            ], {"1": [0, first]}, [{"1": [0, y]} for y in rest])
for name, style in {
    "no-overflow-fits": "position-area: bottom; position-visibility: no-overflow",
    "no-overflow-wide": "position-area: right; position-visibility: no-overflow; width: 250px; height: 20px",
    "no-overflow-try": "position-area: right; position-visibility: no-overflow; width: 150px; height: 20px; position-try-fallbacks: bottom",
    "valid-missing": "position-anchor: --missing; position-visibility: anchors-valid; top: 5px; left: 5px",
    "visible-missing": "position-anchor: --missing; position-visibility: anchors-visible; top: 5px; left: 5px",
}.items():
    add(f"shown-{name}", style)
    add(f"shown-{name}-edge", style, anchor="margin: 190px 0 0 280px")

# What Chromium keeps of a declaration.
VALUES = {
    "position-area": ["none", *ONE, *TWO, "left top", "top top", "left right", "top start", "center center", "start start",
                      "block-start block-end", "x-start inline-end", "span-all span-all", "left span-all", "span-all top", "auto"],
    "position-anchor": ["auto", "none", "normal", "--x", "x", "--x --y"],
    "anchor-name": ["none", "--x", "--x, --y", "--x --y", "x"],
    "anchor-scope": ["none", "all", "--x", "--x, --y", "auto", "all, --x"],
    "position-visibility": ["always", "anchors-valid", "anchors-visible", "no-overflow", "anchors-valid anchors-visible",
                            "no-overflow anchors-visible", "always no-overflow", "auto"],
    "position-try-order": ["normal", "most-width", "most-height", "most-block-size", "most-inline-size", "none"],
    "position-try-fallbacks": ["none", "flip-block", "flip-inline", "flip-start", "flip-x", "flip-y", "flip-inline flip-block", "--x",
                               "flip-block --x", "--x flip-start flip-block", "top", "bottom left", "top, --x, flip-block",
                               "flip-block flip-block", "--x --y", "top flip-block", "none, --x", "start end"],
    "position-try": ["none", "flip-block", "most-width flip-block", "normal --x, top", "most-width", "flip-block most-width"],
    "top": ["anchor(top)", "anchor(--x top)", "anchor(top --x)", "anchor(top, 5px)", "anchor()", "anchor(top, )", "anchor(10px)",
            "anchor(25%)", "anchor(calc(10% + 5%))", "anchor-size(width)", "anchor-size()", "calc(anchor(top) + 5px)", "anchor(left)",
            "anchor(--x)", "anchor(top, anchor(bottom))", "anchor(inside)", "max(anchor(top), 5px)", "anchor(top top)"],
    "width": ["anchor-size(width)", "anchor-size(--x width)", "anchor-size(width, 5px)", "anchor-size(--x)", "anchor(top)", "anchor-size(top)",
              "anchor-size(--x, 5px)", "calc(2 * anchor-size(self-inline))"],
    "margin-left": ["anchor-size(width)", "anchor(left)"],
    "padding-left": ["anchor-size(width)"],
    "font-size": ["anchor-size(width)"],
    "justify-self": ["anchor-center", "safe anchor-center"],
    "align-self": ["anchor-center"],
    "align-items": ["anchor-center"],
    "justify-content": ["anchor-center"],
}

SCRIPT = """(async (tree, scroll, then) => {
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
  build(tree, wrapper);
  const boxes = [...wrapper.querySelectorAll('div')];
  const frame = () => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
  const move = async offsets => {
    for (const [index, [x, y]] of Object.entries(offsets)) boxes[index].scrollTo(x, y);
    await frame();
  };
  const rects = () => boxes.map(element => {
    const box = element.getBoundingClientRect();
    return [box.x, box.y, box.width, box.height];
  });
  await move(scroll);
  const found = {
    rects: rects(),
    hits: rects().map(([x, y, width, height]) => boxes.indexOf(document.elementFromPoint(x + width / 2, y + height / 2))),
  };
  if (then.length) found.later = [];
  for (const offsets of then) {
    await move(offsets);
    found.later.push(rects());
  }
  return JSON.stringify(found);
})(%s, %s, %s)"""

VALUES_SCRIPT = """(values => {
  const element = document.createElement('div');
  document.body.append(element);
  return JSON.stringify(Object.fromEntries(Object.entries(values).map(([property, list]) => [
    property, Object.fromEntries(list.map(value => {
      element.style.cssText = '';
      element.style.setProperty(property, value);
      return [value, element.style.getPropertyValue(property) === '' ? null
        : [element.style.getPropertyValue(property), getComputedStyle(element).getPropertyValue(property)]];
    })),
  ])));
})(%s)"""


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
    with tempfile.TemporaryDirectory(prefix="div-anchor-pages-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(f"<!DOCTYPE html><html><head><style>{SHEET}</style></head><body></body></html>", encoding="utf-8")
        with base.LinuxChrome(args.chrome) as chrome:
            chrome.load(page)
            values = json.loads(chrome.evaluate(VALUES_SCRIPT % json.dumps(VALUES)))
            for name, case in CASES.items():
                chrome.load(page)
                found = chrome.evaluate(SCRIPT % tuple(
                    json.dumps(part) for part in (case["tree"], case.get("scroll", {}), case.get("then", []))), await_promise=True)
                results[name] = case | json.loads(found)
    lines = [f" {json.dumps(name)}: {json.dumps(value, separators=(',', ':'))}" for name, value in results.items()]
    head = json.dumps({"chromium": base.CHROMIUM_VERSION, "platform": "linux", "viewport": [WIDTH, HEIGHT],
                       "sheet": SHEET, "values": values})[:-1]
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with open(args.output, "x", encoding="utf-8", newline="\n") as output:
        output.write(f"{head}, \"cases\": {{\n" + ",\n".join(lines) + "\n}}\n")
    print(f"{len(results)} cases")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
