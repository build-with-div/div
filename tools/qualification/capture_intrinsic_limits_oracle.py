#!/usr/bin/env python3
"""Record how sizes and limits change flex containers in pinned Chromium.

`intrinsic-limits-v1` holds three sets of cases. `column-*` cases are wrapping
flex columns that are as wide as their contents: a fixed `height` and
`max-height` of the container decide where the column wraps, so they decide
how many lines its width covers. `item-*` cases are containers as wide as an
item that has a fixed size, a limit or both along the axis that is measured.
`limits-*` cases are flex containers 100px wide whose height has limits: their
items flex, and resolve percentages, in the limited height. The
`limits-stretched-lines-*` cases stretch lines over room that their number
doesn't divide.

It runs the pinned Windows Chrome headless through the DevTools protocol, with
no input, at 1x. Every case is one 400px square stage at the page's origin,
without text. Each record is `getBoundingClientRect()` as
`[x, y, width, height]`, by id. The capture runs twice and must match. The
test `crates/divui/tests/box_layout_oracle.rs` reads the JSON.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests/fidelity/fixtures/intrinsic-limits-v1/chromium-windows.json"

PAGE = """<!DOCTYPE html><html><head><style>
html, body { margin: 0; padding: 0 }
</style></head><body>{body}</body></html>"""
STAGE = ("position:absolute;left:0px;top:0px;width:400px;height:400px;"
         "font-size:0px;line-height:0")
WIDTHS = {"min": "width:min-content;", "max": "width:max-content;", "float": "float:left;"}


def element(name: str, style: str, content: str = "") -> str:
    return f'<div id="{name}" style="{style}">{content}</div>'


# ── Wrapping columns ────────────────────────────────────────────────────

BOXES = "".join(element(f"i{index}", f"width:{width}px;height:30px;")
                for index, width in enumerate((20, 35, 10, 25, 15)))
COLUMNS = {
    "none": "",
    "h100": "height:100px;",
    "h90-exact": "height:90px;",
    "h89": "height:89px;",
    "h10-below-an-item": "height:10px;",
    "h0": "height:0px;",
    "h-fraction": "height:59.99px;",
    "maxh100": "max-height:100px;",
    "maxh60": "max-height:60px;",
    "maxh0": "max-height:0px;",
    "h100-maxh60": "height:100px;max-height:60px;",
    "h60-maxh100": "height:60px;max-height:100px;",
    "minh60": "min-height:60px;",
    "h30-minh60": "height:30px;min-height:60px;",
    "h100-minh60": "height:100px;min-height:60px;",
    "maxh30-minh60": "max-height:30px;min-height:60px;",
    "h100-maxh30-minh60": "height:100px;max-height:30px;min-height:60px;",
    "h100-content-box": "height:100px;padding:10px 3px;border:1px solid black;",
    "h100-border-box": "box-sizing:border-box;height:100px;padding:10px 3px;border:1px solid black;",
    "maxh100-border-box": ("box-sizing:border-box;max-height:100px;padding:10px 3px;"
                           "border:1px solid black;"),
    "h10-border-box-below-padding": "box-sizing:border-box;height:10px;padding:10px 3px;",
    "h100-gap": "height:100px;gap:10px 4px;",
    "h70-gap": "height:70px;gap:10px 4px;",
    "h-percent": "height:25%;",
    "maxh-percent": "max-height:25%;",
    "h-calc": "height:calc(20px + 40px);",
    "h100-reverse": "height:100px;flex-direction:column-reverse;",
    "h100-wrap-reverse": "height:100px;flex-wrap:wrap-reverse;",
    "h100-nowrap": "height:100px;flex-wrap:nowrap;",
}
COLUMN_ITEMS = {
    "margins": "margin:5px 2px;",
    "maxh": "max-height:20px;",
    "minh": "min-height:45px;",
    "maxh-minh": "max-height:20px;min-height:25px;",
    "maxw": "max-width:18px;",
    "minw": "min-width:22px;",
    "padding": "padding:4px 1px;",
    "basis": "flex-basis:50px;",
    "basis-maxh": "flex-basis:50px;max-height:25px;",
}

# ── Items ───────────────────────────────────────────────────────────────

ITEMS = {
    "auto": "",
    "w80": "width:80px;",
    "maxw50": "max-width:50px;",
    "w80-maxw50": "width:80px;max-width:50px;",
    "w50-maxw80": "width:50px;max-width:80px;",
    "maxw100": "max-width:100px;",
    "maxw30": "max-width:30px;",
    "maxw0": "max-width:0px;",
    "minw70": "min-width:70px;",
    "minw70-maxw50": "min-width:70px;max-width:50px;",
    "w80-minw90-maxw50": "width:80px;min-width:90px;max-width:50px;",
    "w80-maxw50-padding": "width:80px;max-width:50px;padding:0px 7px;",
    "w80-maxw50-border-box": "width:80px;max-width:50px;padding:0px 7px;box-sizing:border-box;",
    "maxw10-border-box": "max-width:10px;padding:0px 7px;box-sizing:border-box;",
    "w80-maxw50-margin": "width:80px;max-width:50px;margin:0px 3px 0px 5px;",
    "maxw50-negative-margin": "max-width:50px;margin:0px -20px 0px 0px;",
    "maxw-percent": "max-width:50%;",
    "w80-maxw-percent": "width:80px;max-width:50%;",
    "maxw-min": "max-width:min-content;",
    "w-max-maxw50": "width:max-content;max-width:50px;",
}
PARENTS = {
    "block": "",
    "row": "display:flex;",
    "row-wrap": "display:flex;flex-wrap:wrap;",
    "column": "display:flex;flex-direction:column;align-items:flex-start;",
    "column-wrap": "display:flex;flex-flow:column wrap;align-items:flex-start;height:15px;",
}
# Two unbreakable pieces: 40px at least, 65px on one line.
WORDS = ('<div style="display:inline-block;width:40px;height:10px;"></div>'
         '<div style="display:inline-block;width:25px;height:10px;"></div>')


# ── Heights within limits ───────────────────────────────────────────────

PADDING = "padding:5px 0px 8px;"
LIMITS = {
    "none": "",
    "h100": "height:100px;",
    "h100-maxh60": "height:100px;max-height:60px;",
    "h30-minh60": "height:30px;min-height:60px;",
    "h100-maxh30-minh60": "height:100px;max-height:30px;min-height:60px;",
    "maxh60": "max-height:60px;",
    "maxh30-minh60": "max-height:30px;min-height:60px;",
    "maxh0": "max-height:0px;",
    "minh150": "min-height:150px;",
    "h100-maxh-percent": "height:100px;max-height:15%;",
    "h100-minh-percent": "height:100px;min-height:30%;",
    "h-percent-maxh60": "height:50%;max-height:60px;",
    "h100-maxh60-content-box": "height:100px;max-height:60px;" + PADDING,
    "h100-maxh60-border-box": "box-sizing:border-box;height:100px;max-height:60px;" + PADDING,
    "h30-minh60-border-box": "box-sizing:border-box;height:30px;min-height:60px;" + PADDING,
    "ratio": "aspect-ratio:2/1;",
    "ratio-maxh40": "aspect-ratio:2/1;max-height:40px;",
    "ratio-minh80": "aspect-ratio:2/1;min-height:80px;",
    "ratio-minh80-maxh40": "aspect-ratio:2/1;min-height:80px;max-height:40px;",
    "h5-border-box": "box-sizing:border-box;height:5px;" + PADDING,
    "maxh5-border-box": "box-sizing:border-box;max-height:5px;" + PADDING,
    "maxh0-content-box": "max-height:0px;" + PADDING,
    "h0-border": "box-sizing:border-box;height:0px;border:3px solid black;" + PADDING,
}
DIRECTIONS = {
    "column": "flex-direction:column;",
    "column-reverse": "flex-direction:column-reverse;",
    "column-wrap": "flex-flow:column wrap;",
    "row": "flex-direction:row;",
    "row-wrap": "flex-flow:row wrap;",
}
LIMITED_ITEMS = {
    "shrink": "".join(element(f"i{index}", "width:20px;height:30px;") for index in range(3)),
    "grow": "".join(element(f"i{index}", "width:20px;height:10px;flex-grow:1;")
                    for index in range(2)),
    "percent": (element("p", "width:20px;height:50%;flex-shrink:0;")
                + element("i0", "width:20px;height:10px;")),
    # `flex: 1` is a basis of 0%, which counts from a definite height only.
    "basis": (element("i0", "width:20px;height:12px;flex:none;")
              + element("p", "width:20px;flex:1;min-height:0px;", element("c", "height:90px;"))),
}


def cases() -> dict[str, str]:
    result = {}
    column = "display:flex;flex-flow:column wrap;align-items:flex-start;align-content:flex-start;"
    for width, sizing in WIDTHS.items():
        for name, style in COLUMNS.items():
            result[f"column-{name}/{width}"] = element("w", column + sizing + style, BOXES)
        for name, style in COLUMN_ITEMS.items():
            items = "".join(element(f"i{index}", f"flex-shrink:0;width:{size}px;height:30px;{style}")
                            for index, size in enumerate((20, 35, 10, 25, 15)))
            result[f"column-items-{name}/{width}"] = element(
                "w", column + sizing + "height:100px;", items)
        for parent, display in PARENTS.items():
            for name, style in ITEMS.items():
                result[f"item-{parent}-{name}/{width}"] = element(
                    "w", display + sizing,
                    element("a", style, WORDS) + element("b", "width:12px;height:10px;"))
    for direction, flow in DIRECTIONS.items():
        for name, style in LIMITS.items():
            for kind, items in LIMITED_ITEMS.items():
                result[f"limits-{direction}-{name}/{kind}"] = element(
                    "w", "display:flex;width:100px;" + flow + style, items)
    # The room beside three or seven lines doesn't divide by their number.
    for direction, across in (("column", "height"), ("row", "width")):
        for wrap, count in ((wrap, count) for wrap in ("wrap", "wrap-reverse") for count in (3, 7)):
            reverse = "-reverse" if wrap == "wrap-reverse" else ""
            for kind, along in (("fixed", f"{'width' if across == 'height' else 'height'}:10px;"),
                                ("stretched", "")):
                items = "".join(element(f"i{index}", f"{across}:30px;{along}")
                                for index in range(count))
                result[f"limits-stretched-lines-{direction}{reverse}-{count}/{kind}"] = element(
                    "w", f"display:flex;flex-flow:{direction} {wrap};width:100px;height:100px;"
                    + f"{across}:30px;", items)
    return result


SCRIPT = """(() => {
  const out = {};
  for (const stage of document.querySelectorAll("[data-case]")) {
    const records = {};
    for (const e of stage.querySelectorAll("[id]")) {
      const r = e.getBoundingClientRect();
      records[e.id] = [r.x, r.y, r.width, r.height];
    }
    out[stage.dataset.case] = records;
  }
  return out;
})()"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import windows_chrome

    markup = cases()
    body = "".join(f'<div data-case="{name}" style="{STAGE}">{content}</div>'
                   for name, content in markup.items())
    runs = []
    with tempfile.TemporaryDirectory(prefix="div-intrinsic-limits-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(PAGE.replace("{body}", body), encoding="utf-8")
        for _ in range(2):
            with windows_chrome.WindowsChrome(
                args.chrome or windows_chrome.DEFAULT_CHROME, 800, 600, 1.0
            ) as browser:
                browser.load(page)
                runs.append(browser.evaluate(SCRIPT))
    if runs[0] != runs[1]:
        raise RuntimeError("the two captures differ")
    header = {
        "chromium": windows_chrome.CHROMIUM_VERSION,
        "chrome_sha256": windows_chrome.CHROME_SHA256,
        "platform": "windows",
        "method": "headless CDP, no input, 1x",
        "page": PAGE,
        "stage": STAGE,
        "record": "getBoundingClientRect() as [x, y, width, height], by id",
    }
    lines = [json.dumps({"name": name, "markup": content, "boxes": runs[0][name]})
             for name, content in markup.items()]
    text = json.dumps(header, indent=1)[:-2] + ',\n "cases": [\n' + ",\n".join(lines) + "\n ]\n}\n"
    json.loads(text)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(text, encoding="utf-8", newline="\n")
    print(f"{len(lines)} cases")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
