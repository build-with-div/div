#!/usr/bin/env python3
"""Capture how pinned Chromium 147 selects page text with mouse and keyboard.

Each page is a small tree written below, laid out with the repository's Ahem
font at 20px, so every character is a 20px square and the coordinates of the
steps mean the same in Chromium and in Div. A scenario sends mouse and key
input through CDP (`Input.dispatchMouseEvent`, `Input.dispatchKeyEvent`) and
records after every step the selection's ends, its type, its text and the
events the page saw. `copied` is the clipboard's plain text after Ctrl+C,
read by pasting it into a new text area.

Paint scenarios set a selection from script and record the screenshot as rows
of colour runs.

Each capture runs twice and must match. The browser is headless with one CSS
pixel per device pixel. The test is `crates/divui/tests/text_selection_oracle.rs`.
"""

from __future__ import annotations

import argparse
import base64
from collections import Counter
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import zlib

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/text-selection-v1"
HARNESS = ROOT / "tools/accountability/run_all_pixel_comparisons.py"
AHEM = ROOT / "crates/div-text/fonts/Ahem.ttf"
CHROMIUM_VERSION = "147.0.7727.50"
WIDTH, HEIGHT = 480, 320


# A 1x1 green PNG.
PIXEL = ("data:image/png;base64,"
         "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgaGAAAAEEAIFw9selAAAAAElFTkSuQmCC")


def el(id_, style="", *children, tag="div", **attributes):
    node = {"tag": tag, "id": id_, "style": style, "children": list(children)}
    if attributes:
        node["attributes"] = attributes
    return node


PAGES = {
    # 0-20 a, 20-40 empty, 40-60 b, 60-80 c, 80-140 w (three lines), 140-160 last.
    "text": [
        el("a", "", "hello world foo"),
        el("gap", "height:20px"),
        el("b", "", "second (line), here"),
        el("c", "", "one ", el("s", "", "two", tag="span"), " three"),
        el("w", "width:200px", "alpha beta gamma delta"),
        el("last", "", "the end"),
    ],
    "spaces": [
        el("a", "", "\n    hello\n    big   world  \n  "),
        el("b", "", "\n  ", el("s", "", " one ", tag="span"), "\n  two\n"),
        el("p", "white-space:pre", "ab\n  cd\nef"),
        el("u", "text-transform:uppercase", "stra\u00dfe two"),
        el("n", "", "x\u00a0y z"),
    ],
    # 0-20, 20-40 none, 40-60, 60-80 mixed, 80-100 all, 100-120 text in none.
    "user-select": [
        el("n1", "", "before text"),
        el("none", "user-select:none", "cannot pick"),
        el("n2", "", "after text"),
        el("mix", "", "aa ", el("sn", "user-select:none", "bb", tag="span"), " cc"),
        el("all", "user-select:all", "all of ", el("as", "", "this one", tag="span")),
        el("tin", "user-select:none", "zz ",
           el("tx", "user-select:text", "yes no", tag="span"), " zz"),
        el("end", "", "the end"),
    ],
    # Only for the text of a whole-document selection.
    "blocks": [
        el("d1", "", "one"),
        el("d2", "margin:20px 0", "two"),
        el("d3", "", "br", el("br", "", tag="br"), "after"),
        el("d4", "", el("i1", "display:inline-block", "ib", tag="span"), "x",
           el("i2", "display:inline-block", "ic", tag="span")),
        el("d5", "display:none", "hidden"),
        el("d6", "visibility:hidden", "invisible"),
        el("d7", "", el("d8", "", "nested"), "tail"),
        el("d9", "display:flex", el("f1", "", "flexa"), el("f2", "", "flexb")),
        el("d10", "overflow:hidden;height:0", "clipped"),
        el("d11", "position:absolute;left:300px;top:0", "abs"),
        el("d12", "", "last"),
    ],
    "tags": [
        el("p1", "margin:20px 0", "para one", tag="p"),
        el("p2", "margin:20px 0", "para two", tag="p"),
        el("h", "font-size:20px;margin:20px 0", "head", tag="h2"),
        el("u", "margin:0;padding:0;list-style:none", el("l1", "", "item a", tag="li"),
           el("l2", "", "item b", tag="li"), tag="ul"),
        el("t", "border-spacing:0", el("tb", "",
           el("r1", "", el("c1", "padding:0", "c1", tag="td"),
              el("c2", "padding:0", "c2", tag="td"), tag="tr"),
           el("r2", "", el("c3", "padding:0", "c3", tag="td"),
              el("c4", "padding:0", "c4", tag="td"), tag="tr"), tag="tbody"), tag="table"),
        el("z", "", "end"),
    ],
    "button": [
        el("t1", "", "over it"),
        el("row", "", el("btn", "font:20px/20px Ahem;padding:0;border:0;margin:0", "press",
                         tag="button")),
        el("t2", "", "under it"),
    ],
    # A canvas under panels of text, as in a drawing app.
    "canvas": [
        el("host", "position:relative;width:480px;height:320px",
           el("scene", "position:absolute;left:0;top:0", tag="canvas", width="480", height="320"),
           el("side", "position:absolute;left:20px;top:20px;width:100px", el("p1", "", "one"),
              el("p2", "", "two")),
           el("bar", "position:absolute;left:300px;top:20px", el("p3", "", "three"))),
    ],
    # Replaced elements on a line, in a block and alone.
    "atomic": [
        el("line", "", "ab", el("ink", "", tag="canvas", width="60", height="20"), "cd"),
        el("block", "display:block", tag="canvas", width="100", height="40"),
        el("after", "", "last"),
    ],
    # A chart's drawing and an image, each between two lines.
    "pictures": [
        el("top", "", "first"),
        el("chart", "display:block",
           el("mark", "", tag="rect", x="10", y="10", width="40", height="20", fill="green"),
           tag="svg", width="100", height="40"),
        el("mid", "", "middle"),
        el("picture", "display:block;width:100px;height:40px", tag="img", src=PIXEL),
        el("low", "", "last"),
    ],
    # A scroller of twenty 20px lines, 100px high.
    "scroller": [
        el("box", "width:200px;height:100px;overflow:auto;scrollbar-width:none",
           *[el(f"r{i}", "", f"row {i:02}") for i in range(20)]),
        el("under", "", "below it"),
    ],
}

SHIFT, CTRL = 8, 2


def move(x, y, mods=0):
    return ["move", x, y, mods]


def down(x, y, count=1, mods=0, button="left"):
    return ["down", x, y, count, mods, button]


def up(x, y, count=1, mods=0, button="left"):
    return ["up", x, y, count, mods, button]


def key(name, mods=0):
    return ["key", name, mods]


def click(x, y, count=1, mods=0, button="left"):
    return [down(x, y, count, mods, button), up(x, y, count, mods, button)]


def drag(*points, count=1, mods=0):
    (x0, y0), rest = points[0], points[1:]
    return ([down(x0, y0, count, mods)] + [move(x, y) for x, y in rest]
            + [up(*points[-1], count)])


def multi(x, y, count):
    steps = []
    for n in range(1, count + 1):
        steps += click(x, y, n)
    return steps


def multi_drag(count, *points):
    x, y = points[0]
    return (multi(x, y, count - 1) + drag(*points, count=count))


SCENARIOS = {
    # Pointer selection on and around replaced elements.
    "canvas-click": ("canvas", click(200, 200)),
    "canvas-click-right": ("canvas", click(400, 200)),
    "canvas-click-line": ("canvas", click(200, 30)),
    "canvas-double": ("canvas", multi(200, 200, 2)),
    "canvas-triple": ("canvas", multi(200, 200, 3)),
    "canvas-drag": ("canvas", drag((150, 200), (180, 220), (230, 240))),
    "canvas-drag-across": ("canvas", drag((150, 200), (200, 220), (400, 260))),
    "canvas-drag-back": ("canvas", drag((400, 200), (150, 100))),
    "canvas-drag-to-text": ("canvas", drag((150, 200), (65, 30))),
    "canvas-drag-from-text": ("canvas", drag((45, 30), (150, 200), (400, 200))),
    "canvas-clears": ("canvas", drag((21, 30), (75, 30)) + click(200, 200)),
    "canvas-shift": ("canvas", click(45, 30) + click(400, 200, mods=SHIFT)),
    "canvas-select-all": ("canvas", [key("a", CTRL)]),
    "atomic-click-left": ("atomic", click(50, 10)),
    "atomic-click-right": ("atomic", click(90, 10)),
    "atomic-double": ("atomic", multi(50, 10, 2)),
    "atomic-double-text": ("atomic", multi(10, 10, 2)),
    "atomic-triple": ("atomic", multi(50, 10, 3)),
    "atomic-drag-over": ("atomic", drag((21, 10), (50, 10), (90, 10), (125, 10))),
    "atomic-drag-out": ("atomic", drag((50, 10), (21, 10), (125, 10))),
    "atomic-drag-inside": ("atomic", drag((50, 10), (90, 10))),
    "atomic-block-click": ("atomic", click(20, 40)),
    "atomic-block-right": ("atomic", click(80, 40)),
    "atomic-block-beside": ("atomic", click(300, 40)),
    "atomic-block-drag": ("atomic", drag((20, 40), (45, 70))),
    "atomic-block-drag-up": ("atomic", drag((45, 70), (80, 40), (20, 40), (21, 10))),
    "svg-click": ("pictures", click(80, 50)),
    "svg-click-mark": ("pictures", click(30, 40)),
    "svg-drag": ("pictures", drag((80, 50), (30, 40), (45, 70))),
    "svg-clears": ("pictures", drag((21, 10), (75, 10)) + click(30, 40)),
    "svg-beside": ("pictures", click(300, 40)),
    "svg-double": ("pictures", multi(30, 40, 2)),
    "svg-drag-from-text": ("pictures", drag((45, 10), (30, 40), (45, 70))),
    "image-click": ("pictures", click(20, 100)),
    "image-double": ("pictures", multi(20, 100, 2)),
    "image-clears": ("pictures", drag((21, 10), (75, 10)) + click(20, 100)),
    "image-beside": ("pictures", click(300, 100)),
    "image-drag-from-text": ("pictures", drag((45, 70), (20, 100), (45, 130))),
    "atomic-select-all": ("atomic", [key("a", CTRL)]),
    "atomic-arrows": ("atomic", click(21, 10) + [key("ArrowRight", SHIFT)] * 4),
    # Pointer selection on "text".
    "click": ("text", click(45, 10)),
    "click-second-half": ("text", click(55, 10)),
    "click-in-gap": ("text", click(100, 30)),
    "click-right-of-line": ("text", click(400, 10)),
    "click-below-all": ("text", click(100, 250)),
    "click-clears": ("text", drag((21, 10), (105, 10)) + click(205, 50)),
    "drag-word": ("text", drag((21, 10), (60, 10), (105, 10))),
    "drag-rounding": ("text", drag((28, 10), (92, 10))),
    "drag-backwards": ("text", drag((205, 10), (45, 10))),
    "drag-small": ("text", drag((25, 10), (27, 10))),
    "drag-across": ("text", drag((45, 10), (45, 30), (45, 50), (105, 70))),
    "drag-up": ("text", drag((105, 70), (45, 10))),
    "drag-to-right": ("text", drag((45, 10), (470, 10))),
    "drag-to-left-of-next": ("text", drag((45, 10), (1, 50))),
    "drag-below-all": ("text", drag((45, 10), (45, 300))),
    "drag-above-all": ("text", drag((45, 70), (45, 1))),
    "drag-from-blank": ("text", drag((400, 200), (45, 50))),
    "drag-wrapped": ("text", drag((45, 90), (45, 130))),
    "drag-wrapped-end": ("text", drag((45, 90), (195, 90))),
    "drag-wrapped-past-end": ("text", drag((45, 90), (300, 90))),
    "drag-back-to-start": ("text", drag((45, 10), (145, 10), (45, 10))),
    "double-word": ("text", multi(145, 10, 2)),
    "double-space": ("text", multi(110, 10, 2)),
    "double-punctuation": ("text", multi(150, 50, 2)),
    "double-paren-word": ("text", multi(190, 50, 2)),
    "double-comma": ("text", multi(270, 50, 2)),
    "double-last-word": ("text", multi(250, 10, 2)),
    "double-right-of-line": ("text", multi(400, 10, 2)),
    "double-in-gap": ("text", multi(100, 30, 2)),
    "double-inline": ("text", multi(90, 70, 2)),
    "double-drag": ("text", multi_drag(2, (145, 10), (250, 10))),
    "double-drag-back": ("text", multi_drag(2, (145, 10), (45, 10))),
    "double-drag-out-and-back": ("text", multi_drag(2, (145, 10), (45, 10), (250, 10),
                                                    (145, 10))),
    "double-drag-line": ("text", multi_drag(2, (145, 10), (150, 50))),
    "triple": ("text", multi(145, 10, 3)),
    "triple-inline": ("text", multi(90, 70, 3)),
    "triple-wrapped": ("text", multi(45, 110, 3)),
    "triple-last": ("text", multi(45, 150, 3)),
    "triple-drag": ("text", multi_drag(3, (145, 10), (45, 50))),
    "triple-drag-back": ("text", multi_drag(3, (145, 50), (45, 10))),
    "quadruple": ("text", multi(145, 10, 4)),
    "shift-click": ("text", click(45, 10) + click(205, 10, mods=SHIFT)),
    "shift-click-back": ("text", click(205, 10) + click(45, 10, mods=SHIFT)
                         + click(265, 10, mods=SHIFT)),
    "shift-click-none": ("text", click(45, 10, mods=SHIFT)),
    "shift-click-lines": ("text", click(45, 10) + click(105, 70, mods=SHIFT)
                          + click(105, 50, mods=SHIFT)),
    "shift-click-word": ("text", multi(145, 10, 2) + click(265, 10, mods=SHIFT)),
    "shift-click-word-back": ("text", multi(145, 10, 2) + click(25, 10, mods=SHIFT)),
    "shift-click-inside": ("text", drag((25, 10), (265, 10)) + click(105, 10, mods=SHIFT)),
    "shift-drag": ("text", click(45, 10) + drag((105, 10), (205, 10), mods=SHIFT)),
    "press-in-selection": ("text", drag((25, 10), (205, 10)) + click(105, 10)),
    "right-click-word": ("text", click(145, 10, button="right")),
    "right-click-in-selection": ("text", drag((25, 10), (205, 10))
                                 + click(105, 10, button="right")),
    "right-click-outside": ("text", drag((25, 10), (105, 10)) + click(205, 50, button="right")),
    "middle-click": ("text", drag((25, 10), (105, 10)) + click(205, 50, button="middle")),
    # The keyboard.
    "select-all": ("text", [key("a", CTRL)]),
    "select-all-click": ("text", [key("a", CTRL)] + click(45, 10)),
    "select-all-shift-click": ("text", [key("a", CTRL)] + click(45, 10, mods=SHIFT)),
    "arrow-without-selection": ("text", [key("ArrowRight", SHIFT)]),
    "caret-shift-arrows": ("text", click(45, 10) + [key("ArrowRight", SHIFT)] * 3
                           + [key("ArrowLeft", SHIFT)] * 5),
    "range-shift-arrows": ("text", drag((45, 10), (105, 10)) + [key("ArrowRight", SHIFT)] * 2
                           + [key("ArrowLeft", SHIFT)]),
    "range-shift-arrows-back": ("text", drag((105, 10), (45, 10)) + [key("ArrowRight", SHIFT)]
                                + [key("ArrowLeft", SHIFT)] * 2),
    "range-shift-ctrl-arrows": ("text", drag((45, 10), (65, 10))
                                + [key("ArrowRight", SHIFT | CTRL)] * 5
                                + [key("ArrowLeft", SHIFT | CTRL)] * 2),
    "range-shift-lines": ("text", drag((45, 10), (105, 10)) + [key("ArrowDown", SHIFT)] * 5
                          + [key("ArrowUp", SHIFT)] * 2),
    "range-shift-home-end": ("text", drag((45, 50), (105, 50)) + [key("End", SHIFT)]
                             + [key("Home", SHIFT)]),
    "range-shift-ctrl-home-end": ("text", drag((45, 50), (105, 50)) + [key("End", SHIFT | CTRL)]
                                  + [key("Home", SHIFT | CTRL)]),
    "range-shift-page": ("text", drag((45, 50), (105, 50)) + [key("PageDown", SHIFT)]
                         + [key("PageUp", SHIFT)]),
    "range-plain-arrows": ("text", drag((45, 10), (105, 10)) + [key("ArrowRight")]),
    "range-escape": ("text", drag((45, 10), (105, 10)) + [key("Escape")]),
    "arrow-over-boundary": ("text", drag((265, 10), (285, 10)) + [key("ArrowRight", SHIFT)] * 4),
    # White space and transformed text.
    "spaces-click": ("spaces", click(105, 10) + click(125, 10) + click(1, 10)),
    "spaces-drag": ("spaces", drag((85, 10), (145, 10))),
    "spaces-line-end": ("spaces", drag((45, 10), (400, 10))),
    "spaces-double": ("spaces", multi(130, 10, 2)),
    "spaces-inline": ("spaces", drag((1, 30), (105, 30))),
    "spaces-pre": ("spaces", drag((21, 50), (61, 70))),
    "spaces-pre-line-end": ("spaces", drag((21, 50), (400, 50))),
    "spaces-upper": ("spaces", drag((61, 110), (141, 110))),
    "spaces-upper-half": ("spaces", click(101, 110) + click(121, 110)),
    "spaces-nbsp": ("spaces", drag((1, 130), (101, 130))),
    "spaces-all": ("spaces", [key("a", CTRL)]),
    # user-select.
    "none-click": ("user-select", click(45, 30)),
    "none-click-keeps": ("user-select", drag((45, 10), (105, 10)) + click(45, 30)),
    "none-drag": ("user-select", drag((45, 30), (105, 50))),
    "none-double": ("user-select", multi(45, 30, 2)),
    "none-into": ("user-select", drag((45, 10), (105, 30))),
    "none-across": ("user-select", drag((45, 10), (105, 50))),
    "none-across-up": ("user-select", drag((105, 50), (45, 10))),
    "none-inline-across": ("user-select", drag((21, 70), (145, 70))),
    "none-inline-into": ("user-select", drag((21, 70), (81, 70))),
    "none-inline-start": ("user-select", drag((81, 70), (145, 70))),
    "none-shift-click": ("user-select", click(45, 10) + click(45, 30, mods=SHIFT)),
    "all-click": ("user-select", click(45, 90)),
    "all-double": ("user-select", multi(45, 90, 2)),
    "all-triple": ("user-select", multi(45, 90, 3)),
    "all-drag-inside": ("user-select", drag((45, 90), (105, 90))),
    "all-drag-out": ("user-select", drag((45, 90), (45, 50))),
    "all-drag-into": ("user-select", drag((45, 50), (45, 90))),
    "all-drag-into-back": ("user-select", drag((45, 130), (45, 90))),
    "text-in-none": ("user-select", drag((61, 110), (125, 110))),
    "text-in-none-out": ("user-select", drag((61, 110), (225, 110))),
    "text-in-none-double": ("user-select", multi(85, 110, 2)),
    "text-in-none-triple": ("user-select", multi(85, 110, 3)),
    "user-select-all-keys": ("user-select", [key("a", CTRL)]),
    # The text of blocks, lists, tables and buttons.
    "blocks-all": ("blocks", [key("a", CTRL)]),
    "tags-all": ("tags", [key("a", CTRL)]),
    "tags-drag": ("tags", drag((1, 30), (61, 70))),
    "tags-triple": ("tags", multi(45, 30, 3)),
    "button-all": ("button", [key("a", CTRL)]),
    "button-click": ("button", click(45, 30)),
    "button-click-keeps": ("button", drag((21, 10), (81, 10)) + click(45, 30)),
    "button-drag-from": ("button", drag((45, 30), (45, 50))),
    "button-drag-into": ("button", drag((45, 10), (45, 30))),
    "button-drag-across": ("button", drag((45, 10), (45, 50))),
    "button-double": ("button", multi(45, 30, 2)),
    # Where points between lines go, and which element a range's end is in.
    "margin-click": ("tags", click(45, 50)),
    "margin-drag": ("tags", drag((1, 30), (45, 50))),
    "margin-drag-up": ("tags", drag((45, 70), (45, 50))),
    "end-nested-block": ("blocks", drag((1, 10), (1, 170))),
    "end-invisible-block": ("blocks", drag((21, 10), (45, 150))),
    "end-first-block": ("text", drag((1, 50), (45, 10))),
    "from-empty-block": ("text", drag((100, 30), (65, 50))),
    "none-into-up": ("user-select", drag((45, 50), (45, 30))),
    # Cancelled defaults.
    "cancel-mousedown": ("text", drag((21, 10), (105, 10)), "mousedown"),
    "cancel-selectstart": ("text", drag((21, 10), (105, 10)), "selectstart"),
    "cancel-selectstart-double": ("text", multi(45, 10, 2), "selectstart"),
    "cancel-pointerdown": ("text", drag((21, 10), (105, 10)), "pointerdown"),
    "cancel-mousemove": ("text", drag((21, 10), (105, 10)), "mousemove"),
}

# The pointer is held outside the scroller, or outside the page, until
# scrolling ends.
AUTOSCROLL = {
    "down": [down(45, 30), move(45, 60), move(45, 130)],
    "down-inside-edge": [down(45, 30), move(45, 60), move(45, 97)],
    "up": [["scroll", "box", 200], down(45, 50), move(45, 30), move(45, -10)],
}

PAINT_STYLE = {
    "default": "",
    "author": "::selection{background:rgb(255,0,0);color:rgb(0,0,255)}",
    "author-alpha": "::selection{background:rgba(255,0,0,.5);color:rgb(0,0,255)}",
    "author-color-only": "::selection{color:rgb(0,0,255)}",
    "author-background-only": "::selection{background-color:rgb(0,160,0)}",
    "author-transparent": "::selection{background:transparent}",
    "scoped": "#s::selection{background:rgb(255,0,0);color:rgb(0,0,255)}",
    "inherited": "#c::selection{background:rgb(255,0,0);color:rgb(0,0,255)}",
}

PAINT_PAGE = [
    el("a", "", "XX  XX"),
    el("tall", "line-height:40px;background:rgb(0,0,0);color:rgb(255,255,255)", "Xp X"),
    el("c", "", "X ", el("s", "color:rgb(0,128,0)", "X X", tag="span"), " X"),
    el("w", "width:100px", "XX XX XX"),
    el("big", "", "X ", el("bs", "font-size:40px", "X", tag="span"), " X"),
    el("none", "user-select:none", "X X"),
    el("ib", "", "X", el("im", "display:inline-block;width:40px;height:30px;"
                         "background:rgb(200,200,0)", tag="span"), "X"),
    el("e", "", "X X"),
]

PAINT_SELECTIONS = {
    "part": ("a/0", 1, "a/0", 5),
    "lines": ("a/0", 3, "e/0", 1),
    "span": ("c/0", 0, "c/2", 2),
}

SCRIPT = """
window.log = [];
window.cancel = CANCEL;
const nameOf = node => {
  if (!node) return null;
  if (node === document) return '#document';
  if (node.nodeType === 1) return node.id || node.localName;
  return nameOf(node.parentNode) + '/' + [...node.parentNode.childNodes].indexOf(node);
};
const point = (node, offset) => node ? [nameOf(node), offset] : null;
window.state = () => {
  const s = getSelection();
  return {type: s.type, direction: s.direction, anchor: point(s.anchorNode, s.anchorOffset),
          focus: point(s.focusNode, s.focusOffset), text: s.toString(),
          active: nameOf(document.activeElement), events: log.splice(0)};
};
for (const type of ['selectstart', 'selectionchange', 'copy', 'mousedown', 'mouseup', 'click'])
  document.addEventListener(type, event => log.push([type, nameOf(event.target)]));
if (cancel) document.addEventListener(cancel, event => event.preventDefault(), {capture: true});
document.addEventListener('contextmenu', event => event.preventDefault());
"""

SETTLE = ("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(() =>"
          " setTimeout(r, 0))))")

VOID = {"br", "img"}


def html_of(node) -> str:
    if isinstance(node, str):
        return node.replace("&", "&amp;").replace("<", "&lt;")
    style = f' style="{node["style"]}"' if node["style"] else ""
    extra = "".join(f' {k}="{v}"' for k, v in node.get("attributes", {}).items())
    head = f'<{node["tag"]} id="{node["id"]}"{style}{extra}>'
    if node["tag"] in VOID:
        return head
    return head + "".join(map(html_of, node["children"])) + f'</{node["tag"]}>'


def html(body, style="", cancel=None, script=True) -> str:
    font = base64.b64encode(AHEM.read_bytes()).decode()
    code = SCRIPT.replace("CANCEL", json.dumps(cancel)) if script else ""
    return ("<!DOCTYPE html><html><head><meta charset=utf-8><style>"
            f"@font-face{{font-family:Ahem;src:url(data:font/ttf;base64,{font})}}"
            "body{margin:0;font:20px/20px Ahem}" + style + "</style><script>" + code
            + "</script></head><body id=body>" + "".join(map(html_of, body)) + "</body></html>")


def harness():
    spec = importlib.util.spec_from_file_location("run_all_pixel_comparisons", HARNESS)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


KEYS = {"a": ("KeyA", 65), "c": ("KeyC", 67), "v": ("KeyV", 86), "ArrowLeft": ("ArrowLeft", 37),
        "ArrowUp": ("ArrowUp", 38), "ArrowRight": ("ArrowRight", 39),
        "ArrowDown": ("ArrowDown", 40), "Home": ("Home", 36), "End": ("End", 35),
        "PageUp": ("PageUp", 33), "PageDown": ("PageDown", 34), "Escape": ("Escape", 27)}
BUTTONS = {"left": 1, "right": 2, "middle": 4}


class Browser:
    def __init__(self, chrome: Path):
        self.h = harness()
        self.profile = tempfile.mkdtemp(prefix="div-selection-oracle-")
        self.page = Path(self.profile) / "page.html"
        self.page.write_text("<!DOCTYPE html>", encoding="utf-8")
        # A Mac's graphics card rounds blended colors another way than Skia's
        # software does, which Chrome uses on the Linux machine.
        software = ["--disable-gpu"] if sys.platform == "darwin" else []
        self.process = subprocess.Popen(
            [str(chrome), *software, "--headless=new", "--no-first-run", "--no-default-browser-check",
             "--no-sandbox", "--hide-scrollbars=false", "--remote-debugging-port=0",
             f"--user-data-dir={self.profile}/profile", "--force-device-scale-factor=1",
             f"--window-size={WIDTH},{HEIGHT}", self.page.as_uri()],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        port = self.h._wait_for_devtools_endpoint(self.profile + "/profile", self.process,
                                                  timeout=30)
        self.client = self.h._CdpWebSocket(self.h._page_websocket_url(port, timeout=30))
        self.client.command("Page.enable")
        product = self.client.command("Browser.getVersion").get("product", "")
        if CHROMIUM_VERSION not in product:
            raise SystemExit(f"unexpected browser version: {product}")
        self.client.command("Emulation.setDeviceMetricsOverride", {
            "width": WIDTH, "height": HEIGHT, "deviceScaleFactor": 0, "mobile": False})
        self.loads = 0
        self.held = 0

    def evaluate(self, expression: str, wait=False):
        result = self.client.command("Runtime.evaluate", {
            "expression": expression, "awaitPromise": wait, "returnByValue": True})
        if "exceptionDetails" in result:
            raise RuntimeError(json.dumps(result["exceptionDetails"])[:500])
        return result.get("result", {}).get("value")

    def load(self, text: str) -> None:
        self.loads += 1
        self.page.write_text(text, encoding="utf-8")
        tag = f"?{self.loads}"
        self.client.command("Page.navigate", {"url": self.page.as_uri() + tag})
        for _ in range(200):
            if self.evaluate(f"location.search === '{tag}' && document.readyState === 'complete'"):
                break
            time.sleep(0.02)
        else:
            raise RuntimeError("the page did not load")
        self.evaluate("document.fonts.load('20px Ahem').then(() => " + SETTLE + ")", wait=True)
        # Park the pointer, so that no scenario starts with the last one's hover.
        self.mouse("mouseMoved", WIDTH - 1, HEIGHT - 1)
        self.evaluate(SETTLE, wait=True)

    def mouse(self, kind, x, y, count=0, mods=0, button="none"):
        self.client.command("Input.dispatchMouseEvent", {
            "type": kind, "x": x, "y": y, "modifiers": mods, "button": button,
            "buttons": self.held, "clickCount": count})

    def key(self, name, mods):
        code, vk = KEYS[name]
        for kind in ("rawKeyDown", "keyUp"):
            self.client.command("Input.dispatchKeyEvent", {
                "type": kind, "key": name, "code": code, "modifiers": mods,
                "windowsVirtualKeyCode": vk, "nativeVirtualKeyCode": vk})

    def step(self, step) -> None:
        kind = step[0]
        if kind == "move":
            self.mouse("mouseMoved", step[1], step[2], 0, step[3],
                       "left" if self.held & 1 else "none")
        elif kind == "down":
            self.held |= BUTTONS[step[5]]
            self.mouse("mousePressed", *step[1:6])
        elif kind == "up":
            self.held &= ~BUTTONS[step[5]]
            self.mouse("mouseReleased", *step[1:6])
        elif kind == "key":
            self.key(step[1], step[2])
        elif kind == "scroll":
            self.evaluate(f"document.getElementById('{step[1]}').scrollTop = {step[2]}")
        else:
            raise ValueError(kind)

    def settle(self):
        self.evaluate(SETTLE, wait=True)

    def copied(self) -> str | None:
        """What Ctrl+C puts on the clipboard, or None when it leaves it alone."""
        self.evaluate("(() => { const t = window.pasted = document.createElement('textarea');"
                      " t.value = 'UNTOUCHED'; t.style.cssText = 'position:fixed;top:0;left:0';"
                      " window.kept = (s => s.rangeCount ? [s.anchorNode, s.anchorOffset,"
                      " s.focusNode, s.focusOffset] : null)(getSelection());"
                      " document.body.append(t); t.select(); })()")
        self.key("c", CTRL)
        self.evaluate("pasted.remove(); getSelection().removeAllRanges();"
                      " if (kept) getSelection().setBaseAndExtent(...kept)")
        self.key("c", CTRL)
        self.evaluate("document.body.append(pasted); pasted.value = ''; pasted.focus()")
        self.key("v", CTRL)
        self.settle()
        text = self.evaluate("pasted.value")
        return None if text == "UNTOUCHED" else text

    def screenshot(self) -> list:
        data = self.client.command("Page.captureScreenshot", {"format": "png"})["data"]
        return rows_of(base64.b64decode(data))

    def close(self) -> None:
        try:
            self.h._close_chromium_client(self.client)
        finally:
            self.process.kill()
            self.process.wait(timeout=10)
            shutil.rmtree(self.profile, ignore_errors=True)


def rows_of(png: bytes) -> list:
    """The image as [first row, last row + 1, [[x, width, "#rrggbb"], ...]]."""
    width, height, depth, colour = struct.unpack(">IIBB", png[16:26])
    channels = {2: 3, 6: 4}[colour]
    assert depth == 8 and (width, height) == (WIDTH, HEIGHT), (width, height, depth)
    position, packed = 8, b""
    while position < len(png):
        length, name = struct.unpack(">I4s", png[position:position + 8])
        if name == b"IDAT":
            packed += png[position + 8:position + 8 + length]
        position += 12 + length
    raw, stride = zlib.decompress(packed), width * channels
    previous, rows = bytearray(stride), []
    for y in range(height):
        start = y * (stride + 1)
        kind, line = raw[start], bytearray(raw[start + 1:start + 1 + stride])
        for i in range(stride):
            a = line[i - channels] if i >= channels else 0
            b = previous[i]
            c = previous[i - channels] if i >= channels else 0
            if kind == 1:
                line[i] = (line[i] + a) & 255
            elif kind == 2:
                line[i] = (line[i] + b) & 255
            elif kind == 3:
                line[i] = (line[i] + (a + b) // 2) & 255
            elif kind == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        runs = []
        for x in range(width):
            value = "#" + bytes(line[x * channels:x * channels + 3]).hex()
            if runs and runs[-1][2] == value:
                runs[-1][1] += 1
            else:
                runs.append([x, 1, value])
        if rows and rows[-1][2] == runs:
            rows[-1][1] = y + 1
        else:
            rows.append([y, y + 1, runs])
        previous = line
    return rows


def capture(chrome: Path, only: set[str] | None) -> dict:
    browser = Browser(chrome)
    try:
        scenarios, autoscroll, paint = {}, {}, {}
        for name, (page, steps, *cancel) in SCENARIOS.items():
            if only and name not in only:
                continue
            browser.load(html(PAGES[page], cancel=cancel[0] if cancel else None))
            browser.evaluate("state()")
            states = []
            for step in steps:
                browser.step(step)
                browser.settle()
                states.append(browser.evaluate("state()"))
            scenarios[name] = {"page": page, "cancel": cancel[0] if cancel else None,
                               "steps": steps, "states": states, "copied": browser.copied()}
        for name, steps in AUTOSCROLL.items():
            if only and "autoscroll" not in only:
                continue
            browser.load(html(PAGES["scroller"]))
            browser.evaluate("window.tops = []; box.addEventListener('scroll', () =>"
                             " tops.push([box.scrollTop, performance.now()]))")
            for step in steps:
                browser.step(step)
            previous = None
            while True:
                time.sleep(0.6)
                now = browser.evaluate("box.scrollTop")
                if now == previous:
                    break
                previous = now
            final = browser.evaluate("state()")
            final.pop("events")
            tops = browser.evaluate("tops")
            deltas = Counter(b[0] - a[0] for a, b in zip(tops, tops[1:]))
            gaps = sorted(b[1] - a[1] for a, b in zip(tops, tops[1:]))
            print(f"{name}: {len(tops)} scrolls, median gap {gaps[len(gaps) // 2]:.1f} ms",
                  file=sys.stderr)
            autoscroll[name] = {"steps": steps, "scroll_top": now, "state": final,
                                "usual_delta": deltas.most_common(1)[0][0]}
            browser.step(up(45, 60))
        for style, css in PAINT_STYLE.items():
            if only and "paint" not in only:
                continue
            paint[style] = {"css": css, "selections": {}}
            browser.load(html(PAINT_PAGE, css, script=False))
            for name, (a, ao, f, fo) in PAINT_SELECTIONS.items():
                if style != "default" and name == "part":
                    continue
                node = "((p) => document.getElementById(p[0]).childNodes[p[1]])('%s'.split('/'))"
                browser.evaluate(f"getSelection().setBaseAndExtent({node % a}, {ao},"
                                 f" {node % f}, {fo})")
                browser.settle()
                paint[style]["selections"][name] = {
                    "anchor": [a, ao], "focus": [f, fo], "rows": browser.screenshot()}
        supports = {value: browser.evaluate(f"CSS.supports('user-select', '{value}')")
                    for value in ("auto", "none", "text", "all", "contain")}
        return {"supports": supports, "scenarios": scenarios, "autoscroll": autoscroll,
                "paint": paint}
    finally:
        browser.close()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--only", help="capture these comma-separated scenarios once and print")
    args = parser.parse_args()
    chrome = args.chrome.resolve()
    if args.only:
        print(json.dumps(capture(chrome, set(args.only.split(","))), indent=1))
        return 0
    # A Mac has other keys and menus for a selection. Only its colours are
    # recorded there.
    on_a_mac = sys.platform == "darwin"
    parts = {"paint"} if on_a_mac else None
    first, second = capture(chrome, parts), capture(chrome, parts)
    if first != second:
        for part in first:
            for name in first[part]:
                if first[part][name] != second[part][name]:
                    print(f"differs: {part} {name}", file=sys.stderr)
        return 1
    if on_a_mac:
        first = {"paint": first["paint"]}
    system = {"win32": "windows", "darwin": "macos"}.get(sys.platform, "linux")
    document = {
        "chromium": CHROMIUM_VERSION,
        "chrome_sha256": hashlib.sha256(chrome.read_bytes()).hexdigest(),
        "platform": system,
        "input": "CDP Input.dispatchMouseEvent and Input.dispatchKeyEvent, headless",
        "viewport": [WIDTH, HEIGHT],
        "ahem_sha256": hashlib.sha256(AHEM.read_bytes()).hexdigest(),
        **({} if on_a_mac else {"pages": PAGES}),
        "paint_page": PAINT_PAGE,
        **first,
    }
    output = args.output or FIXTURE / f"chromium-{system}.json"
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(document, indent=None, separators=(",", ":"))
                      .replace('},"', '},\n"') + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
