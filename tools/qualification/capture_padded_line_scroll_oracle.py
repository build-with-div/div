#!/usr/bin/env python3
"""Capture how far padded boxes with wide lines scroll in pinned Chromium 147.

A scroll container's padding is also after the end of its lines (CSS Overflow
3, section 2.2). For each case, `scrollWidth` and `scrollHeight` of the box,
and for a box with only a text, where that starts from the box's left edge.
`crates/divui/tests/padded_line_scroll.rs` builds the same boxes in Div. Text
is Ahem at whole pixels, so font rasterization plays no part.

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
FIXTURE = ROOT / "tests/fidelity/fixtures/padded-line-scroll-v1/chromium-linux.json"
BASE = ("font-family:Ahem;font-size:10px;line-height:16px;width:100px;height:60px;margin:0 0 4px 0;"
        "padding:5px 11px 7px 13px;overflow:auto;white-space:nowrap")
LONG = "abcdefghijklmnopqrst"
WIDE = "display:inline-block;width:150px;height:10px;"

# A box's style and its content: text, or [tag, style, content].
BOXES = {
    "text": ["", [LONG]],
    "short": ["", ["abc"]],
    "just-fits": ["", ["abcdefghij"]],
    "hidden": ["overflow:hidden", [LONG]],
    "visible": ["overflow:visible", [LONG]],
    "clip": ["overflow:clip", [LONG]],
    "no-padding": ["padding:0", [LONG]],
    "span": ["", [["span", "", [LONG]]]],
    "span-in-span": ["", ["ab", ["span", "", ["c", ["span", "", [LONG]]]]]],
    "span-edges": ["", [["span", "margin:0 6px;padding:0 3px;border:solid;border-width:0 2px", [LONG]]]],
    "two-lines": ["", ["ab", ["br", "", []], LONG, ["br", "", []], "c"]],
    "pre": ["white-space:pre", [LONG + "\nab\n"]],
    "pre-spaces": ["white-space:pre", [LONG + "    "]],
    "pre-wrap-spaces": ["white-space:pre-wrap", ["abcdefgh        "]],
    "space-at-end": ["", [LONG + " "]],
    "long-word": ["white-space:normal", ["ab " + LONG + " cd"]],
    "inline-block": ["", [["span", WIDE, []]]],
    "inline-block-margin": ["", [["span", WIDE + "margin:0 9px", []]]],
    "center": ["text-align:center", [LONG]],
    "right": ["text-align:right", [LONG]],
    "end": ["text-align:end", [LONG]],
    "last-line-right": ["text-align-last:right", [LONG]],
    "rtl-left": ["direction:rtl;text-align:left", [LONG]],
    "rtl-right": ["direction:rtl;text-align:right", [LONG]],
    "rtl-center": ["direction:rtl;text-align:center", [LONG]],
    "rtl-end": ["direction:rtl;text-align:end", [LONG]],
    "right-to-left": ["direction:rtl", [LONG]],
    "indent": ["text-indent:30px", [LONG]],
    "negative-indent": ["text-indent:-30px", [LONG]],
    "block-in-it": ["", [["div", "", [LONG]]]],
    "text-and-block": ["", [LONG, ["div", "", ["ab"]]]],
    "relative-block": ["", [["div", "position:relative;left:20px;width:150px", ["ab"]]]],
    "wide-block": ["", [["div", "width:150px", ["ab"]]]],
    "relative": ["", [["span", "position:relative;left:20px", [LONG]]]],
    "relative-box": ["", [["span", WIDE + "position:relative;left:20px", []]]],
    "transformed": ["", [["span", WIDE + "transform:translate(20px)", []]]],
    "float": ["", [["span", "float:left;width:150px;height:10px", []], "ab"]],
    "absolute": ["position:relative", ["ab", ["span", "position:absolute;left:0;width:200px;height:10px", []]]],
    "tall": ["height:20px", ["ab", ["br", "", []], LONG, ["br", "", []], "c"]],
    "flex-item": ["display:flex", [["div", "flex:none", [LONG]]]],
    "vertical": ["writing-mode:vertical-rl;width:60px;height:100px", [LONG]],
    "ellipsis": ["overflow:hidden;text-overflow:ellipsis", [LONG]],
}
MEASURE = """
Array.from(document.querySelectorAll("[data-box]"), box => {
  let start = null;
  if (box.childNodes.length === 1 && box.firstChild.nodeType === 3) {
    const range = document.createRange();
    range.selectNodeContents(box.firstChild);
    start = range.getClientRects()[0].left - box.getBoundingClientRect().left;
  }
  return [box.dataset.box, [box.scrollWidth, box.scrollHeight, start]];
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
    with tempfile.TemporaryDirectory(prefix="div-padded-lines-") as name:
        runs = [record(args.chrome, Path(name)) for _ in range(2)]
    if runs[0] != runs[1]:
        raise RuntimeError("two captures differ")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    rows = ",\n".join(
        f'  {{"box": {json.dumps(name)}, "style": {json.dumps(BOXES[name][0])}, '
        f'"content": {json.dumps(BOXES[name][1])},\n   "scroll": {json.dumps(rects)}}}'
        for name, rects in runs[0])
    args.output.write_text(
        f'{{\n "chromium": "{offsets.CHROMIUM_VERSION}",\n "platform": "linux",\n "base": {json.dumps(BASE)},\n'
        ' "scroll": "scrollWidth, scrollHeight, and where the text starts if the box has only text",\n'
        f' "boxes": [\n{rows}\n ]\n}}\n', encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
