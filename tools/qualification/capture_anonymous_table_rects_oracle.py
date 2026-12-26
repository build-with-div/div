#!/usr/bin/env python3
"""Capture the boxes of table parts outside a table in pinned Chromium 147.

Rows, row groups and cells whose parent is a block get an anonymous table
(CSS Tables 3, section 2.2). For each case, `getBoundingClientRect()` of every
element. `crates/divui/tests/anonymous_table_rects.rs` builds the same boxes in
Div. Text is Ahem at whole pixels, so font rasterization plays no part.

Run it where the pinned Linux Chrome has no network:
`unshare --user --map-root-user --net`, then bring `lo` up. Each capture runs
twice and must match.
"""

from __future__ import annotations

import argparse
import base64
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
AHEM = ROOT / "crates/div-text/fonts/Ahem.ttf"
FIXTURE = ROOT / "tests/fidelity/fixtures/anonymous-table-rects-v1/chromium-linux.json"
BASE = "font-family:Ahem;font-size:10px;line-height:16px;width:300px;margin:0 0 4px 0"
CELL = "display:table-cell;"
ROW = "display:table-row;"
GROUP = "display:table-row-group;"


def cell(text: str, style: str = "") -> list:
    return ["div", CELL + style, [text]]


def row(*cells: list, style: str = "") -> list:
    return ["div", ROW + style, list(cells)]


HEAD = ["thead", "", [["tr", "", [["th", "", ["ab"]], ["th", "", ["cdef"]]]]]]
BODY = ["tbody", "", [["tr", "", [["td", "", ["abcdef"]], ["td", "", ["c"]]]],
                      ["tr", "", [["td", "", ["a"]], ["td", "", ["b cd ef"]]]]]]
TABLE = ["table", "", [["tr", "", [["td", "vertical-align:baseline", ["ab"]]]]]]
INLINE = "display:inline-block;"
MARK = ["i", "display:inline-block;width:4px;height:4px", []]
BLOCK = ["p", "margin:5px 0", ["block"]]

# A box's style and its content: text, or [tag, style, content].
BOXES = {
    "block-table": ["", [["table", "display:block", [HEAD, BODY]]]],
    "block-table-spaces": ["", [["table", "display:block", ["\n", HEAD, "\n ", BODY, "\n"]]]],
    "collapsed": ["", [["table", "display:block;border-collapse:collapse;border:1px solid", [
        ["tr", "", [["td", "border:1px solid;padding:3px 5px", ["ab"]], ["td", "border:3px solid", ["c"]]]],
        ["tr", "", [["td", "border:1px solid", ["abc"]], ["td", "border:1px solid", ["d"]]]]]]]],
    "no-spacing": ["", [["table", "display:block;border-spacing:0", [HEAD, BODY]]]],
    "max-content": ["", [["table", "display:block;width:max-content;max-width:100%;overflow:auto", [HEAD, BODY]]]],
    "too-wide": ["width:90px", [["table", "display:block;width:max-content;max-width:100%;overflow:auto", [
        ["tr", "", [["td", "", ["abcdefgh"]], ["td", "", ["ijklmnop"]]]]]]]],
    "wraps": ["width:90px", [["table", "display:block", [
        ["tr", "", [["td", "", ["abc def"]], ["td", "", ["ij kl mn op"]]]]]]]],
    "inline-block": ["", ["x", ["div", "display:inline-block;border:1px solid", [row(cell("ab"), cell("cd"))]], "y"]],
    "table-in-inline-block": ["", [["div", INLINE + "border:1px solid", [TABLE]], MARK]],
    "line-and-table": ["", [["div", INLINE, ["a", TABLE]], MARK]],
    "table-and-line": ["", [["div", INLINE, [TABLE, "a"]], MARK]],
    "rows-in-inline-block": ["", [["div", INLINE, [row(cell("ab"))]], MARK]],
    "line-and-rows": ["", [["div", INLINE, ["a", row(cell("ab"))]], MARK]],
    "inner-block": ["", [["div", INLINE, ["a", ["div", "", [row(cell("ab"))]]]], MARK]],
    "only-inner-block": ["", [["div", INLINE, [["div", "", [row(cell("ab"))]]]], MARK]],
    "inner-line-and-rows": ["", [["div", INLINE, [["div", "", ["a", row(cell("ab"))]], BLOCK,
                                                 row(cell("c"))]], MARK]],
    "two-lines": ["", [["div", INLINE, ["a", ["br", "", []], "b"]], MARK]],
    "two-blocks": ["", [["div", INLINE, [BLOCK, BLOCK]], MARK]],
    "block-and-table": ["", [["div", INLINE, [BLOCK, BLOCK, TABLE]], MARK]],
    "inner-flex": ["", [["div", INLINE, [["div", "display:flex", [["div", "", [row(cell("ab"))]]]]]], MARK]],
    "inline-table": ["", [["div", "display:inline-table", [row(cell("ab")), row(cell("cd"))]], MARK]],
    "flex-baseline": ["display:flex;align-items:baseline", [["div", "", [row(cell("ab", "padding-top:9px"))]], MARK]],
    "float": ["", [["div", "float:left;padding:3px", [row(cell("ab"), cell("cd ef"))]], "beside"]],
    "min-content": ["", [["div", "width:min-content;border:1px solid", [row(cell("ab cde"), cell("f gh"))]]]],
    "flex-item": ["display:flex", [["div", "border:1px solid", [row(cell("ab"), cell("cd"))]], ["div", "", ["e"]]]],
    "rows": ["", [row(cell("ab"), cell("c")), row(cell("d"), cell("efgh"))]],
    "cells": ["", [cell("ab"), cell("cd ef", "padding:4px"), cell("g", "vertical-align:bottom")]],
    "one-cell": ["", [cell("ab", "padding:4px")]],
    "cell-width": ["", [cell("ab", "width:50%"), cell("cd", "width:60px")]],
    "between-blocks": ["", [BLOCK, row(cell("ab"), cell("c")), row(cell("d"), cell("ef")), BLOCK]],
    "two-runs": ["", [row(cell("ab"), cell("c")), BLOCK, row(cell("d"), cell("efgh"))]],
    "beside-text": ["", ["text", row(cell("ab"), cell("c")), "more"]],
    "none-between": ["", [row(cell("ab"), cell("c")), ["div", "display:none", []], row(cell("d"), cell("efgh"))]],
    "caption": ["", [["div", "display:table-caption", ["top"]], row(cell("abc"), cell("defg"))]],
    "column": ["", [["div", "display:table-column;width:80px", []], row(cell("ab"), cell("c"))]],
    "group": ["", [["div", GROUP, [row(cell("ab"), cell("c"))]], ["div", "display:table-header-group", [
        row(cell("head"), cell("x"))]]]],
    "row-height": ["", [row(cell("ab"), cell("c", "vertical-align:middle"), style="height:50px")]],
    "rowspan-like": ["", [cell("ab"), row(cell("cd"), cell("ef"))]],
    "spacing": ["border-spacing:7px 3px", [row(cell("ab"), cell("c")), row(cell("d"), cell("efgh"))]],
    "nested": ["", [row(["div", CELL + "padding:2px", [row(cell("ab"), cell("c"))]], cell("d"))]],
    "in-cell": ["", [["table", "", [["tr", "", [["td", "", [row(cell("ab"), cell("c"))]], ["td", "", ["d"]]]]]]]],
    "right-to-left": ["direction:rtl", [row(cell("ab"), cell("c")), row(cell("d"), cell("efgh"))]],
    "center": ["text-align:center", [row(cell("ab"), cell("c", "width:60px"))]],
    "margins": ["border:1px solid", [["div", "display:table-row;margin:20px", [cell("ab", "margin:9px")]]]],
    "in-list-item": ["", [["li", "margin-left:20px", [row(cell("ab"), cell("c"))]]]],
    "blocks-in-cell": ["", [row(["div", CELL, [BLOCK, BLOCK]], cell("a"))]],
    "positioned": ["position:relative", [row(["div", CELL + "position:relative;padding:5px", [
        "ab", ["i", "position:absolute;right:0;bottom:0;width:4px;height:4px", []]]], cell("c"))]],
    "absolute-in-cell": ["position:relative", [row(cell("ab"), ["div", CELL, [
        "ab", ["i", "position:absolute;width:4px;height:4px", []]]])]],
    "bottom-margin": ["", [["div", "margin-bottom:10px", [row(cell("ab"))]], BLOCK]],
}
MEASURE = """
Array.from(document.querySelectorAll("[data-box]"), box => {
  const rect = r => [r.left, r.top, r.width, r.height];
  return [box.dataset.box, [box, ...box.querySelectorAll("*")].map(e => rect(e.getBoundingClientRect()))];
})
"""


# Built element by element: an HTML parser moves table parts around.
BUILD = """
(boxes => {
  const fill = (parent, content) => {
    for (const part of content) {
      if (typeof part === "string") { parent.append(part); continue; }
      const element = document.createElement(part[0]);
      element.style.cssText = part[1];
      parent.append(element);
      fill(element, part[2]);
    }
  };
  for (const [name, [style, content]] of Object.entries(boxes)) {
    const box = document.createElement("div");
    box.dataset.box = name;
    box.style.cssText = BASE + ";" + style;
    document.body.append(box);
    fill(box, content);
  }
})(BOXES)
"""


def record(chrome: Path, directory: Path) -> list:
    page = directory / "page.html"
    font = base64.b64encode(AHEM.read_bytes()).decode()
    page.write_text(
        "<!DOCTYPE html><meta charset=utf-8><style>@font-face{font-family:Ahem;src:url("
        f"data:font/ttf;base64,{font})}}body{{margin:0}}</style><body>", encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(page)
        if not browser.evaluate("document.fonts.load('10px Ahem').then(f => f.length === 1)", await_promise=True):
            raise RuntimeError("Ahem did not load")
        browser.evaluate(BUILD.replace("BASE", json.dumps(BASE)).replace("(BOXES)", f"({json.dumps(BOXES)})"))
        return browser.evaluate(MEASURE)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-anonymous-table-") as name:
        runs = [record(args.chrome, Path(name)) for _ in range(2)]
    if runs[0] != runs[1]:
        raise RuntimeError("two captures differ")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    rows = ",\n".join(
        f'  {{"box": {json.dumps(name)}, "style": {json.dumps(BOXES[name][0])}, '
        f'"content": {json.dumps(BOXES[name][1])},\n   "rects": {json.dumps(rects)}}}'
        for name, rects in runs[0])
    args.output.write_text(
        f'{{\n "chromium": "{offsets.CHROMIUM_VERSION}",\n "platform": "linux",\n "base": {json.dumps(BASE)},\n'
        ' "rects": "left, top, width, height of the box and each element in it, in tree order",\n'
        f' "boxes": [\n{rows}\n ]\n}}\n', encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
