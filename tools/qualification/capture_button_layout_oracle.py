#!/usr/bin/env python3
"""Capture where pinned Chromium 147 puts the content of a `<button>`.

The HTML Standard's button layout (Rendering, "Button layout") wraps a
button's content in an anonymous box and centres that box in the block
direction, unless the button's own `display` is a flex or grid one. This
oracle records the boxes Chrome-for-Testing 147.0.7727.50 gives a set of
small cases, each with `appearance: auto` and `appearance: none`. It runs
headless Linux Chrome through CDP, with no input, at 1x; run it in a network
namespace that has only loopback, as `capture_offset_metrics_oracle.py`,
whose browser launcher it uses, describes.

Every case is one 200px square stage at the page's origin. No case has text,
so no font takes part; baselines come from flex containers. Every property
that a user-agent sheet sets on a button is set by `BUTTON`, in the markup.

Each record is `getBoundingClientRect()` as `[x, y, width, height]`, by id.
Each capture runs twice and must match. The test
`crates/divui/tests/button_layout_oracle.rs` reads the JSON.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
from pathlib import Path
import tempfile

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/button-layout-v1/chromium-linux.json"
LAUNCHER = ROOT / "tools/qualification/capture_offset_metrics_oracle.py"

PAGE = """<!DOCTYPE html><html><head><style>
html, body { margin: 0; padding: 0 }
</style></head><body>{body}</body></html>"""
STAGE = "position:absolute;left:0px;top:0px;width:200px;height:200px"
BUTTON = ("display:block;box-sizing:border-box;margin:0px;padding:0px;border:0px solid black;"
          "font-size:0px;line-height:0;text-align:center;width:60px;")


def box(name: str, style: str = "", content: str = "") -> str:
    return f'<div id="{name}" style="width:20px;height:10px;{style}">{content}</div>'


def button(style: str, content: str) -> str:
    return f'<button id="button" style="{BUTTON}{style}">{content}</button>'


def parent(style: str, content: str) -> str:
    return f'<div id="parent" style="{style}">{content}</div>'


A = box("a")
TALL = box("a", "height:70px;")
EDGES = "padding:4px 0px 20px 0px;border-width:1px 0px 3px 0px;"
ABS = "position:absolute;width:6px;height:6px;"
# A flex box with one item: its baseline is the item's bottom edge.
LINE = '<div id="line" style="display:flex">' + A + "</div>"
PEER = '<div id="peer" style="width:10px;height:30px"></div>'


def cases() -> dict[str, str]:
    result = {
        "auto-height": button(EDGES, A),
        "height": button("height:50px;", A),
        "height-odd": button("height:41px;", A),
        "height-fraction": button("height:40.3px;", A),
        "content-box": button("box-sizing:content-box;height:50px;" + EDGES, A),
        "min-height": button("min-height:50px;" + EDGES, A),
        "max-height": button("max-height:30px;", TALL),
        "percentage-height": button("height:50%;", A),
        "aspect-ratio": button("aspect-ratio:1 / 1;", A),
        "stretch-flex": parent("display:flex;height:80px", button(EDGES, A)),
        "stretch-grid": parent("display:grid;height:80px", button(EDGES, A)),
        "grow-column": parent("display:flex;flex-direction:column;height:90px",
                              button("flex-grow:1;", A)),
        "padding-unequal": button("height:60px;" + EDGES, A),
        "padding-tight": button("height:36px;" + EDGES, A),
        "padding-overflow": button("height:32px;" + EDGES, A),
        "content-taller": button("height:50px;", TALL),
        "child-margins": button("height:60px;", box("a", "margin:12px 0px 2px 0px;")),
        "margins-between": button("height:80px;", box("a", "margin-bottom:12px;")
                                  + box("b", "margin-top:5px;margin-bottom:7px;")),
        "margin-negative": button("height:60px;", box("a", "margin-top:-6px;")),
        "margins-overflow": button("height:30px;", box("a", "margin:15px 0px 15px 0px;")),
        "child-relative": button("height:60px;", box("a", "position:relative;top:7px;")),
        "child-float": button("height:60px;", box("a", "float:left;")),
        "child-float-and-block": button("height:60px;", box("a", "float:left;height:30px;") + box("b")),
        "child-percentage": button("height:60px;", box("a", "height:100%;")),
        "child-half": button("height:60px;" + EDGES, box("a", "height:50%;")),
        "child-empty": button("height:60px;", box("a", "height:0px;")),
        "absolute-after": button("height:60px;" + EDGES, A + box("b", ABS)),
        "absolute-before": button("height:60px;" + EDGES, box("b", ABS) + A),
        "absolute-only": button("height:60px;" + EDGES, box("b", ABS)),
        "absolute-only-relative": button("position:relative;height:60px;" + EDGES, box("b", ABS)),
        "absolute-relative": button("position:relative;height:60px;" + EDGES, A + box("b", ABS)),
        "absolute-insets": button("position:relative;height:60px;" + EDGES,
                                  A + box("b", ABS + "left:2px;bottom:3px;")),
        "absolute-nested": button("height:60px;", box("a", "", box("b", ABS))),
        "absolute-nested-relative": button("position:relative;height:60px;",
                                           box("a", "", box("b", ABS))),
        "fixed-after": button("position:relative;height:60px;",
                              A + box("b", ABS + "position:fixed;")),
        "overflow-hidden": button("overflow:hidden;height:50px;", A),
        "overflow-hidden-taller": button("overflow:hidden;height:50px;", TALL),
        "columns": button("column-count:2;height:60px;", A),
        "baseline": parent("display:flex;align-items:baseline;height:100px",
                           button("height:50px;" + EDGES, LINE) + PEER),
        "baseline-overflow": parent("display:flex;align-items:baseline;height:100px",
                                    button("height:6px;", LINE) + PEER),
        "baseline-empty": parent("display:flex;align-items:baseline;height:100px",
                                 button("height:50px;" + EDGES, "") + PEER),
        "baseline-block": parent("display:flex;align-items:baseline;height:100px",
                                 button("height:50px;" + EDGES, A) + PEER),
        "vertical-lr": button("writing-mode:vertical-lr;height:50px;"
                              "padding:0px 12px 0px 2px;", A),
        "vertical-rl": button("writing-mode:vertical-rl;height:50px;"
                              "padding:0px 12px 0px 2px;", A),
        "vertical-rl-absolute": button("writing-mode:vertical-rl;position:relative;height:50px;",
                                       A + box("b", ABS)),
    }
    for value in ("normal", "start", "center", "end", "flex-start", "flex-end", "stretch",
                  "space-between", "space-around", "space-evenly"):
        result[f"align-content-{value}"] = button(
            f"align-content:{value};height:60px;" + EDGES, A + box("b"))
    for value in ("start", "center", "end"):
        result[f"align-content-{value}-taller"] = button(
            f"align-content:{value};height:50px;", TALL)
    result["align-content-end-absolute"] = button(
        "align-content:end;height:60px;", A + box("b", ABS))
    # Beside a float, a formatting context root doesn't overlap it.
    result["beside-float"] = parent("width:100px", box("b", "float:left;") + button("", A))
    # The same static positions in an ordinary block with `align-content`.
    for name, style in (("", ""), ("-relative", "position:relative;")):
        result[f"block-align-content-end-absolute{name}"] = parent(
            f"{style}align-content:end;width:60px;height:60px", A + box("b", ABS))
    for value in ("inline-block", "flow-root", "inline-flex", "flex", "inline-grid", "grid"):
        for align in ("normal", "center", "end"):
            result[f"display-{value}-{align}"] = parent(
                "display:flex;align-items:flex-start",
                button(f"display:{value};align-items:{align};height:60px;" + EDGES, A))
    return result


SCRIPT = """
(() => {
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
})()
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    spec = importlib.util.spec_from_file_location("offset_metrics_oracle", LAUNCHER)
    launcher = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(launcher)

    markup = cases()
    results = {}
    with tempfile.TemporaryDirectory(prefix="div-button-layout-") as directory:
        for appearance in ("auto", "none"):
            body = "".join(
                f'<div data-case="{name}" style="{STAGE}">'
                + content.replace('<button id="button" style="',
                                  f'<button id="button" style="appearance:{appearance};')
                + "</div>"
                for name, content in markup.items()
            )
            page = Path(directory) / f"{appearance}.html"
            page.write_text(PAGE.replace("{body}", body), encoding="utf-8")
            runs = []
            for _ in range(2):
                with launcher.LinuxChrome(args.chrome) as browser:
                    browser.load(page)
                    runs.append(browser.evaluate(SCRIPT))
            if runs[0] != runs[1]:
                raise RuntimeError("the two captures differ")
            results[appearance] = runs[0]
    lines = [
        json.dumps({"name": name, "markup": content,
                    "auto": results["auto"][name], "none": results["none"][name]})
        for name, content in markup.items()
    ]
    header = {
        "chromium": launcher.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP, no input, 1x, no network",
        "page": PAGE,
        "stage": STAGE,
        "record": "getBoundingClientRect() as [x, y, width, height], by id",
    }
    text = json.dumps(header, indent=1)[:-2] + ',\n "cases": [\n' + ",\n".join(lines) + "\n ]\n}\n"
    json.loads(text)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(text, encoding="utf-8", newline="\n")
    print(f"{len(lines)} cases")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
