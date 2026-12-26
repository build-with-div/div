#!/usr/bin/env python3
"""Capture how pinned Chromium 147 resolves and draws collapsed table borders
of style `inset` and `outset`, and collapsed tables without cells.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_collapsed_borders_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 1x, with
no input, reads layout values by script and colours from screenshots. The
capture runs twice and the two runs must match. It records three things:

- `conflict`: two adjacent cells with `border-collapse: collapse` share one
  edge of equal width (12px and 3px), side by side and stacked, in both
  orders, for each pair of `inset`, `outset`, `ridge`, `groove`, `solid`,
  `double`, `dashed` and `dotted` below. The first cell's border is red, the
  second's blue; the record is which colour the shared edge shows.
- `drawing`: a one-cell collapsed table whose own border has one of `inset`,
  `outset`, `ridge` and `groove`, at 12px and 3px: the colours from the outer
  edge inwards at the middle of each side.
- `without_cells`: a collapsed table with a 10px solid red border and no
  cells (empty, an empty `tbody`, an empty `tr`, a caption only, `colgroup`
  and `col` only), and with one empty cell, at auto size and at 100×50; the
  separated model for comparison. The record is the box's offset and client
  sizes, the computed border widths, the cell's box and how many red pixels
  are painted inwards from the middle of each side.

The unit tests `equal_widths_are_decided_by_style_in_the_specified_order`,
`inset_and_outset_compete_as_ridge_and_groove`,
`the_table_uses_half_of_the_widest_border_on_each_side` and
`a_table_without_cells_has_no_collapsed_borders` in
`crates/div-layout/src/resolved_table_borders.rs`, and
`collapsed_table_without_cells_has_no_border` in
`crates/div-layout/src/table.rs`, hold these values.
"""

from __future__ import annotations

import argparse
import base64
import json
from pathlib import Path
import struct
import sys
import tempfile
import zlib

# `python -I` leaves the script's directory off the path; the CDP browser
# comes from the offset-metrics capture.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/collapsed-borders-v1/chromium-linux.json"

RED = (200, 0, 0)
BLUE = (0, 0, 200)
HEAD = ("<!doctype html><meta charset=utf-8><style>html,body{margin:0;padding:0;background:#fff}"
        "td{padding:0}</style>")
PAIRS = (
    ("inset", "ridge"), ("inset", "groove"), ("inset", "outset"),
    ("outset", "ridge"), ("outset", "groove"),
    ("inset", "solid"), ("inset", "double"), ("inset", "dashed"), ("inset", "dotted"),
    ("outset", "solid"), ("outset", "double"), ("outset", "dashed"), ("outset", "dotted"),
    ("ridge", "groove"), ("ridge", "solid"), ("groove", "solid"),
)
WIDTHS = (12, 3)
CONTENTS = {
    "empty": "",
    "empty-tbody": "<tbody></tbody>",
    "empty-tr": "<tr></tr>",
    "caption-only": '<caption><div style="width:40px;height:19px"></div></caption>',
    "colgroup-col": "<colgroup><col></colgroup>",
    "one-empty-cell": "<tr><td></td></tr>",
}
SIZES = {"auto": "", "100x50": "width:100px;height:50px;"}
BOX = """(id => { const e = document.getElementById(id), r = e.getBoundingClientRect(), s = getComputedStyle(e);
  return {rect: [r.x, r.y, r.width, r.height], offset: [e.offsetWidth, e.offsetHeight],
          client: [e.clientLeft, e.clientTop, e.clientWidth, e.clientHeight],
          computed: [s.borderTopWidth, s.borderRightWidth, s.borderBottomWidth, s.borderLeftWidth]}; })"""


def css(color: tuple[int, int, int]) -> str:
    return "rgb(%d,%d,%d)" % color


def read_png(data: bytes):
    """Width, height and a pixel function for an 8-bit RGB or RGBA PNG."""
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise RuntimeError("not a PNG")
    pos, idat, width = 8, b"", 0
    while pos < len(data):
        length, kind = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + length]
        if kind == b"IHDR":
            width, height, depth, colour = struct.unpack(">IIBB", body[:10])
            if depth != 8 or colour not in (2, 6):
                raise RuntimeError(f"unsupported PNG: depth {depth}, colour type {colour}")
            channels = 3 if colour == 2 else 4
        elif kind == b"IDAT":
            idat += body
        pos += 12 + length
    raw = zlib.decompress(idat)
    stride = width * channels
    rows, previous, offset = [], bytearray(stride), 0
    for _ in range(height):
        kind, line = raw[offset], bytearray(raw[offset + 1:offset + 1 + stride])
        offset += 1 + stride
        for i in range(stride):
            left = line[i - channels] if i >= channels else 0
            up = previous[i]
            corner = previous[i - channels] if i >= channels else 0
            if kind == 1:
                line[i] = (line[i] + left) & 255
            elif kind == 2:
                line[i] = (line[i] + up) & 255
            elif kind == 3:
                line[i] = (line[i] + (left + up) // 2) & 255
            elif kind == 4:
                p = left + up - corner
                pa, pb, pc = abs(p - left), abs(p - up), abs(p - corner)
                line[i] = (line[i] + (left if pa <= pb and pa <= pc else up if pb <= pc else corner)) & 255
        rows.append(bytes(line))
        previous = line

    def pixel(x: int, y: int) -> tuple[int, int, int]:
        row = rows[y]
        return tuple(row[x * channels:x * channels + 3])
    return width, height, pixel


def screenshot(browser):
    data = browser.client.command("Page.captureScreenshot", {"format": "png"})["data"]
    return read_png(base64.b64decode(data))


def hue(colour: tuple[int, int, int]) -> str | None:
    r, _, b = colour
    if r > b + 40:
        return "first"
    if b > r + 40:
        return "second"
    return None


def load(browser, directory: Path, name: str, body: str) -> None:
    html = directory / f"{name}.html"
    html.write_text(HEAD + body, encoding="utf-8")
    browser.load(html)


def conflict(browser, directory: Path, orient: str, width: int, first: str, second: str) -> str:
    side = "right" if orient == "side-by-side" else "bottom"
    other = "left" if orient == "side-by-side" else "top"
    a = f'<td id=a style="width:40px;height:40px;border-{side}:{width}px {first} {css(RED)}"></td>'
    b = f'<td id=b style="width:40px;height:40px;border-{other}:{width}px {second} {css(BLUE)}"></td>'
    rows = f"<tr>{a}{b}</tr>" if orient == "side-by-side" else f"<tr>{a}</tr><tr>{b}</tr>"
    load(browser, directory, "conflict", f'<table style="border-collapse:collapse;margin:20px">{rows}</table>')
    box = browser.evaluate(BOX + "('a')")["rect"]
    _, _, pixel = screenshot(browser)
    x, y, w, h = (round(v) for v in box)
    seen = set()
    if orient == "side-by-side":
        edge = x + w
        points = [(i, j) for i in range(edge - 10, edge + 10) for j in range(y + 2, y + h - 2)]
    else:
        edge = y + h
        points = [(i, j) for j in range(edge - 10, edge + 10) for i in range(x + 2, x + w - 2)]
    for i, j in points:
        colour = pixel(i, j)
        if colour != (255, 255, 255) and hue(colour):
            seen.add(hue(colour))
    return seen.pop() if len(seen) == 1 else "mixed" if seen else "none"


def drawing(browser, directory: Path, style: str, width: int) -> dict:
    load(browser, directory, "drawing",
         f'<table id=t style="border-collapse:collapse;margin:20px;border:{width}px {style} {css(RED)}">'
         '<tr><td style="width:60px;height:60px"></td></tr></table>')
    x, y, w, h = (round(v) for v in browser.evaluate(BOX + "('t')")["rect"])
    _, _, pixel = screenshot(browser)
    mx, my = x + w // 2, y + h // 2
    lines = {
        "top": [pixel(mx, j) for j in range(y, y + width)],
        "right": [pixel(i, my) for i in range(x + w - 1, x + w - 1 - width, -1)],
        "bottom": [pixel(mx, j) for j in range(y + h - 1, y + h - 1 - width, -1)],
        "left": [pixel(i, my) for i in range(x, x + width)],
    }
    return {side: [list(colour) for colour in colours] for side, colours in lines.items()}


def without_cells(browser, directory: Path, model: str, content: str, size: str) -> dict:
    load(browser, directory, "without-cells",
         f'<table id=t style="border-collapse:{model};{SIZES[size]}margin:20px;border:10px solid {css(RED)}">'
         f"{CONTENTS[content]}</table>")
    record = browser.evaluate(BOX + "('t')")
    if browser.evaluate("!!document.querySelector('td')"):
        record["cell"] = browser.evaluate(
            "(() => { const r = document.querySelector('td').getBoundingClientRect();"
            " return [r.x, r.y, r.width, r.height]; })()")
    _, _, pixel = screenshot(browser)
    x, y, w, h = (round(v) for v in record["rect"])

    def run(points) -> int:
        count = 0
        for i, j in points:
            if pixel(i, j) != RED:
                break
            count += 1
        return count
    mx, my = x + w // 2, y + h // 2
    record["painted"] = {
        "top": run((mx, j) for j in range(y, y + h)) if w and h else 0,
        "right": run((i, my) for i in range(x + w - 1, x - 1, -1)) if w and h else 0,
        "bottom": run((mx, j) for j in range(y + h - 1, y - 1, -1)) if w and h else 0,
        "left": run((i, my) for i in range(x, x + w)) if w and h else 0,
    }
    return record


def capture(chrome: Path, directory: Path) -> dict:
    result = {"conflict": {}, "drawing": {}, "without_cells": {}}
    with offsets.LinuxChrome(chrome) as browser:
        for orient in ("side-by-side", "stacked"):
            for width in WIDTHS:
                for a, b in PAIRS:
                    for first, second in ((a, b), (b, a)):
                        key = f"{orient}/{width}px/{first}-{second}"
                        result["conflict"][key] = conflict(browser, directory, orient, width, first, second)
        for style in ("inset", "ridge", "outset", "groove"):
            for width in WIDTHS:
                result["drawing"][f"{style}/{width}px"] = drawing(browser, directory, style, width)
        for model in ("collapse", "separate"):
            for content in CONTENTS:
                for size in SIZES:
                    key = f"{model}/{content}/{size}"
                    result["without_cells"][key] = without_cells(browser, directory, model, content, size)
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-collapsed-borders-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 1x, no input, no network; colours from screenshots",
        "page": {"head": HEAD, "first_colour": list(RED), "second_colour": list(BLUE),
                 "contents": CONTENTS, "sizes": SIZES},
        "conflict": {
            "record": "the cell whose colour the shared edge shows: first (red, left or top cell), second (blue), "
                      "mixed or none; key: orientation/width/first style-second style",
            "cases": first["conflict"],
        },
        "drawing": {
            "record": "RGB of each pixel from the outer edge of the table's own border inwards, at the middle of "
                      "each side; key: style/width",
            "cases": first["drawing"],
        },
        "without_cells": {
            "record": "rect [x, y, width, height], offset [width, height], client [left, top, width, height], "
                      "computed border widths [top, right, bottom, left], cell rect if any, and red pixels painted "
                      "inwards from the middle of each side; key: border-collapse/content/size",
            "cases": first["without_cells"],
        },
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
