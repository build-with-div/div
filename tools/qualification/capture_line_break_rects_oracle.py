#!/usr/bin/env python3
"""Capture the client rectangles of `br` elements in pinned Chromium 147.

`crates/divui/tests/line_break_rects.rs` builds the same boxes in Div. The text
is set in Ahem, whose glyphs are squares.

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
FIXTURE = ROOT / "tests/fidelity/fixtures/line-break-rects-v1/chromium-linux.json"
BASE = "font-family:Ahem;font-size:10px;line-height:16px;width:200px;margin:0 0 4px 0"

# A box's style and its content: text, or [tag, style, content].
BR = ["br", "", []]
TALL = ["br", "font-size:40px;line-height:40px", []]
BOXES = {
    "alone": ["", [BR]],
    "after-text": ["", ["abc", BR]],
    "lines": ["", ["ab", BR, "cde", BR, BR, "f"]],
    "space-before": ["", ["ab ", BR, " c"]],
    "wrapped": ["width:60px", ["ab cd efghi jk", BR, "l"]],
    "center": ["text-align:center", ["ab", BR, BR, "cd"]],
    "right": ["text-align:right", ["ab", BR, BR, "cd"]],
    "indent": ["text-indent:30px", [BR, "ab", BR]],
    "padded": ["padding:5px 7px;border:1px solid", ["ab", BR, "c"]],
    "pre": ["white-space:pre", ["ab \n", BR, "c", BR]],
    "own-font": ["", ["ab", ["br", "font-size:20px", []], "c"]],
    "own-line-height": ["", ["ab", ["br", "line-height:40px", []], "c"]],
    "line-height-normal": ["line-height:normal", ["ab", BR, "c"]],
    "size-13": ["font-size:13px", ["ab", BR, BR, "c"]],
    "size-12.5": ["font-size:12.5px", ["ab", BR, BR, "c"]],
    "in-span": ["", ["x", ["span", "padding:2px 5px;border:1px solid", ["ab", BR, "cd"]], "y"]],
    "ends-span": ["", [["span", "padding:0 5px", ["ab", BR]], "y"]],
    "big-span": ["", ["x", ["span", "font-size:20px", ["ab", BR, "cd"]], "y"]],
    "raised": ["", ["x", ["span", "vertical-align:6px", ["ab", BR, "cd"]], "y"]],
    "super": ["", ["x", ["span", "vertical-align:super;font-size:8px", ["ab", BR]], "y"]],
    "beside-block": ["", [["span", "display:inline-block;width:20px;height:40px", []], BR, "a"]],
    "hidden": ["", ["ab", ["br", "display:none", []], "cd"]],
    "clear": ["", [["span", "float:left;width:30px;height:30px", []], "ab", ["br", "clear:both", []], "c"]],
    "styled": ["", ["ab", ["br", "border:3px solid;padding:4px;margin:5px;width:50px;height:50px", []], "c"]],
    "positioned": ["position:relative;left:9px", ["ab", ["br", "position:relative;left:3px", []], "c"]],
    "scaled": ["transform:scale(2);transform-origin:0 0;width:60px", ["ab", BR, BR]],
    "tall-after-text": ["", ["a", TALL]],
    "tall-alone": ["", [TALL]],
    "tall-twice": ["", [TALL, TALL]],
    "tall-before-text": ["", [TALL, "a"]],
}
MEASURE = """
Array.from(document.querySelectorAll("[data-box]"), box => {
  const rect = r => [r.left, r.top, r.width, r.height];
  return [box.dataset.box, rect(box.getBoundingClientRect()),
          Array.from(box.querySelectorAll("br"), br =>
            [rect(br.getBoundingClientRect()), Array.from(br.getClientRects(), rect)])];
})
"""


def markup(content: list) -> str:
    out = ""
    for part in content:
        if isinstance(part, str):
            out += part
        else:
            tag, style, inner = part
            given = f' style="{style}"' if style else ""
            out += f"<{tag}{given}>" + ("" if tag == "br" else f"{markup(inner)}</{tag}>")
    return out


def record(chrome: Path, directory: Path) -> list:
    page = directory / "page.html"
    font = base64.b64encode(AHEM.read_bytes()).decode()
    boxes = "".join(f'<div data-box="{name}" style="{BASE};{style}">{markup(content)}</div>'
                    for name, (style, content) in BOXES.items())
    page.write_text(
        "<!DOCTYPE html><meta charset=utf-8><style>@font-face{font-family:Ahem;src:url("
        f"data:font/ttf;base64,{font})}}body{{margin:0}}</style>{boxes}", encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(page)
        if not browser.evaluate("document.fonts.load('10px Ahem').then(f => f.length === 1)", await_promise=True):
            raise RuntimeError("Ahem did not load")
        return browser.evaluate(MEASURE)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-line-break-") as name:
        runs = [record(args.chrome, Path(name)) for _ in range(2)]
    if runs[0] != runs[1]:
        raise RuntimeError("two captures differ")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    rows = ",\n".join(
        f'  {{"box": {json.dumps(name)}, "style": {json.dumps(BOXES[name][0])}, '
        f'"content": {json.dumps(BOXES[name][1])},\n   "rect": {json.dumps(rect)}, "breaks": {json.dumps(breaks)}}}'
        for name, rect, breaks in runs[0])
    args.output.write_text(
        f'{{\n "chromium": "{offsets.CHROMIUM_VERSION}",\n "platform": "linux",\n "base": {json.dumps(BASE)},\n'
        ' "rects": "left, top, width, height; each br: getBoundingClientRect(), then getClientRects()",\n'
        f' "boxes": [\n{rows}\n ]\n}}\n', encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
