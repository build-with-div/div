#!/usr/bin/env python3
"""Capture how the margins of its children lengthen a scroll box in pinned Chromium 147.

Each case is a box of 100x60 px, with one kind of content. It scrolls, except
the ones whose name starts with `visible` or `clip`. The
record holds its scrollWidth and scrollHeight, and scrollLeft and scrollTop
after setting both to -1e6 and to 1e6.
`crates/divui/tests/scroll_child_margins.rs` replays it.

Run it where the pinned Linux Chrome has no network:
`unshare --user --map-root-user --net`, then bring `lo` up. Each capture runs
twice and must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/scroll-child-margins-v1/chromium-linux.json"

MARGINS = "margin:10px 20px 30px 15px"
# An element is [style, children].
CONTENT = {
    "large": [[f"width:120px;height:80px;{MARGINS}", []]],
    "small": [["width:30px;height:20px;margin-bottom:100px;margin-right:110px", []]],
    "small-start": [["width:30px;height:20px;margin-top:100px;margin-left:110px", []]],
    "auto": [["height:80px;" + MARGINS, []]],
    "auto-width-only": [["width:auto;height:80px;margin-right:20px", []]],
    "nested": [["", [[f"width:120px;height:80px;{MARGINS}", []]]]],
    "nested-border": [["border:1px solid", [[f"width:120px;height:80px;{MARGINS}", []]]]],
    "two": [["width:40px;height:50px;" + MARGINS, []], ["width:40px;height:50px;" + MARGINS, []]],
    "earlier-is-longer": [["width:120px;height:80px;margin:0 20px 50px 0", []],
                          ["width:40px;height:10px;margin-top:-90px", []]],
    "empty-last": [["width:40px;height:80px", []], ["margin-top:70px", []]],
    "empty-last-end": [["width:40px;height:80px;margin-bottom:10px", []], ["margin-bottom:70px", []]],
    "negative": [["width:140px;height:90px;margin:-5px -20px -25px -5px", []]],
    "relative": [["width:120px;height:80px;position:relative;left:9px;top:11px;" + MARGINS, []]],
    "relative-back": [["width:120px;height:80px;position:relative;left:-9px;top:-11px;" + MARGINS, []]],
    "sticky": [["width:120px;height:80px;position:sticky;top:3px;" + MARGINS, []]],
    "absolute": [["width:120px;height:80px;position:absolute;" + MARGINS, []]],
    "float": [["float:left;width:120px;height:80px;" + MARGINS, []]],
    "float-right": [["float:right;width:40px;height:80px;" + MARGINS, []]],
    "float-in-block": [["", [["float:left;width:120px;height:80px;" + MARGINS, []]]]],
    "percent": [["width:120px;height:80px;margin:10%", []]],
    "scroller": [[f"width:120px;height:80px;overflow:hidden;{MARGINS}", [["height:200px", []]]]],
    "overflowing": [[f"width:40px;height:40px;{MARGINS}", [["width:120px;height:80px;margin:0 9px 9px 0", []]]]],
    "transformed": [[f"width:120px;height:80px;transform:translate(20px,20px);{MARGINS}", []]],
    "fraction": [["width:120.3px;height:80.3px;margin:0 20.4px 30.4px 0", []]],
    "auto-margins": [["width:40px;height:20px;margin:auto", []], ["width:130px;height:70px;margin:0 auto 9px", []]],
    "empty-box": [["width:40px;height:50px", []], ["height:0;overflow:hidden;margin:20px 0 40px", []]],
    "empty-nested": [["width:40px;height:50px", []], ["margin-bottom:20px", [["margin:15px 0 45px", []]]]],
    "end-of-two": [["margin-bottom:-10px", [["width:40px;height:70px;margin-bottom:40px", []]]]],
    "tall-parent": [["height:20px;margin-bottom:10px", [["width:40px;height:70px;margin-bottom:40px", []]]]],
    "table": [["display:table;width:120px;height:80px;" + MARGINS, []]],
    "flex-child": [["display:flex;width:120px;height:80px;" + MARGINS, []]],
    "contents": [["display:contents", [["width:120px;height:80px;" + MARGINS, []]]]],
    "cleared": [["float:left;width:40px;height:50px;margin-bottom:30px", []], ["clear:left;width:40px;height:10px;margin:5px 0 25px", []]],
    "absolute-point": [["position:absolute;left:300px;top:200px", []]],
    "absolute-line": [["position:absolute;left:0;top:200px;width:300px", []]],
    "absolute-above": [["position:absolute;left:300px;top:-50px;width:20px;height:20px", []]],
    "absolute-touching": [["position:absolute;left:300px;top:-20px;width:20px;height:20px", []]],
    "relative-left-below": [["position:relative;left:-200px;top:150px;width:10px;height:10px", []]],
    "relative-right-above": [["position:relative;left:300px;top:-80px;width:10px;height:10px", []]],
    "holds-left-below": [["height:10px", [["position:relative;left:-200px;top:150px;width:10px;height:10px", []]]]],
    "absolute-left-below": [["position:absolute;left:-200px;top:150px;width:10px;height:10px", []]],
    "relative-point": [["position:relative;left:300px;top:200px;width:0", []]],
    "holds-point": [["height:10px", [["margin-left:200px;width:0;height:90px", []]]]],
    "vertical-child": [["writing-mode:vertical-rl;width:120px;height:80px;" + MARGINS, []]],
}
DISPLAYS = {
    "block": "display:block", "flex": "display:flex", "column": "display:flex;flex-direction:column",
    "reverse": "display:flex;flex-direction:row-reverse", "grid": "display:grid",
    "wrap": "display:flex;flex-wrap:wrap",
    "wrap-reverse": "display:flex;flex-wrap:wrap-reverse;gap:12px",
    "column-reverse": "display:flex;flex-direction:column-reverse",
    "flex-centred": "display:flex;justify-content:center;align-items:center",
    "tracks": "display:grid;grid-template:90px 40px / 130px 30px;gap:5px",
    "tracks-end": "display:grid;grid-template:150px / 30px 170px;place-items:end",
    "tracks-centred": "display:grid;grid-template:90px / 130px;place-content:center",
    "narrow-tracks": "display:grid;grid-template:30px / 40px",
    "flow-root": "display:flow-root",
    "columns": "columns:2;column-gap:10px",
    "visible": "overflow:visible",
    "visible-grid": "overflow:visible;display:grid",
    "visible-flex": "overflow:visible;display:flex",
    "clip": "overflow:clip",
}
MODES = {"ltr": "", "rtl": "direction:rtl", "vertical-rl": "writing-mode:vertical-rl",
         "vertical-lr": "writing-mode:vertical-lr"}
PADDINGS = {"": "", "/padding": "padding:7px 8px 9px 6px"}


def cases() -> dict:
    found = {}
    for display, shown in DISPLAYS.items():
        for mode, written in MODES.items():
            for padding, padded in PADDINGS.items():
                for name, content in CONTENT.items():
                    style = ";".join(part for part in (
                        "position:relative;width:100px;height:60px;overflow:auto;scrollbar-width:none",
                        shown, written, padded) if part)
                    found[f"{display}/{mode}/{name}{padding}"] = [style, content]
    return found


BUILD = """cases => {
  const build = ([style, children]) => {
    const e = document.createElement("div");
    e.setAttribute("style", style);
    for (const child of children) e.append(build(child));
    return e;
  };
  document.body.replaceChildren();
  return Object.fromEntries(Object.entries(cases).map(([name, made]) => {
    const e = build(made);
    document.body.append(e);
    e.scrollTo(-1e6, -1e6);
    const least = [e.scrollLeft, e.scrollTop];
    e.scrollTo(1e6, 1e6);
    const record = [e.scrollWidth, e.scrollHeight, ...least, e.scrollLeft, e.scrollTop];
    e.remove();
    return [name, record];
  }));
}"""


def record(chrome: Path, directory: Path, scenario: dict) -> dict:
    page = directory / "page.html"
    page.write_text("<!DOCTYPE html><style>body{margin:0}</style><body></body>", encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(page)
        return browser.evaluate(f"({BUILD})({json.dumps(scenario)})")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    scenario = cases()
    with tempfile.TemporaryDirectory(prefix="div-child-margins-") as name:
        runs = [record(args.chrome, Path(name), scenario) for _ in range(2)]
    if runs[0] != runs[1] or set(runs[0]) != set(scenario):
        raise RuntimeError("two captures differ")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    lines = [f"  {json.dumps(key)}: {json.dumps([*made, runs[0][key]])}" for key, made in scenario.items()]
    args.output.write_text(
        f'{{\n "chromium": "{offsets.CHROMIUM_VERSION}",\n "platform": "linux",\n'
        ' "case": "the box\'s style, its content as [style, children], and [scrollWidth, scrollHeight,'
        ' least scrollLeft and scrollTop, greatest scrollLeft and scrollTop]",\n "cases": {\n'
        + ",\n".join(lines) + "\n }\n}\n", encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
