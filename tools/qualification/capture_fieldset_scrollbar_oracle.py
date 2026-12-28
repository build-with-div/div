#!/usr/bin/env python3
"""Capture pinned Chromium 147's scrollbars on a scrolling `<fieldset>`.

Linux: run it in a network namespace whose only interface is loopback, which
CDP needs (`unshare --user --map-root-user --net`, bring `lo` up), then

    python3 tools/qualification/capture_fieldset_scrollbar_oracle.py

Windows: with the pinned Chrome-for-Testing 147.0.7727.50 build,

    python tools/qualification/capture_fieldset_scrollbar_oracle.py --platform windows \
        --chrome PATH\\chrome.exe --profile-root DIR

It drives the browser headless through CDP at 400x300 and 1x, with no
input, loading only a local file (`oracle_browsers`). Both platforms draw
classic scrollbars headless.

Each case is one `<fieldset id=f>` at (20, 20), `width: 200px;
height: 120px; overflow: auto`, default UA border and padding, on a white
page, holding a 150x400 px light-grey block `#c` (so only the block axis
overflows), with `scrollbar-width` `auto`, `thin` or `none`, with and without
`scrollbar-color: red blue`, and with and without a `<legend>Legend</legend>`
(`CASES`). The record:

- `client`: the fieldset's [clientLeft, clientTop, clientWidth, clientHeight];
- `scroll_size`: its [scrollWidth, scrollHeight];
- `offset`: its [offsetWidth, offsetHeight];
- `rect`, `content`: `getBoundingClientRect()` of `#f` and `#c`, [x, y, w, h];
- `scroll_max`: [scrollLeft, scrollTop] read after setting both to 1e6;
  then both are set back to 0 before the screenshot;
- `pixels`: viewport screenshot samples as RGB hex. `column_N` runs from the
  fieldset's border-box top to its bottom at x = (inner right border edge)
  - N, for N in 3, 6 and 9 (inside a 15 px or thin scrollbar); `row_top` and
  `row_bottom` run across the last 24 px left of the inner right border edge
  at y = border-box top + 30 (where a thumb at scroll 0 is) and border-box
  bottom - 20 (the track). Each list starts at the lowest coordinate.

The capture runs twice and the two runs must match.
"""

from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import oracle_browsers as ob  # noqa: E402

NAME = "fieldset-scrollbar-v1"
WIDTH, HEIGHT = 400, 300
WIDTHS = ("auto", "thin", "none")
COLORS = (None, "red blue")


def cases() -> list[dict]:
    out = []
    for legend in (False, True):
        for width in WIDTHS:
            for color in COLORS:
                style = ("position:absolute;left:20px;top:20px;width:200px;height:120px;"
                         f"overflow:auto;scrollbar-width:{width}")
                if color:
                    style += f";scrollbar-color:{color}"
                html = (f'<fieldset id=f style="{style}">' + ("<legend>Legend</legend>" if legend else "")
                        + '<div id=c style="width:150px;height:400px;background:#ddd"></div></fieldset>')
                out.append({"legend": legend, "scrollbar_width": width, "scrollbar_color": color,
                            "html": html})
    return out


PAGE = """<!doctype html><meta charset=utf-8><style>
html, body { margin: 0; background: white }
</style><body><div id=slot></div><script>
const frames = () => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
const rect = e => { const r = e.getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; };
window.show = async (html) => {
  document.getElementById('slot').innerHTML = html;
  await frames();
  const f = document.getElementById('f'), c = document.getElementById('c');
  f.scrollLeft = 1e6; f.scrollTop = 1e6;
  await frames();
  const scroll_max = [f.scrollLeft, f.scrollTop];
  f.scrollLeft = 0; f.scrollTop = 0;
  await frames();
  const cs = getComputedStyle(f);
  return {client: [f.clientLeft, f.clientTop, f.clientWidth, f.clientHeight],
          scroll_size: [f.scrollWidth, f.scrollHeight], offset: [f.offsetWidth, f.offsetHeight],
          rect: rect(f), content: rect(c), scroll_max,
          border_right: cs.borderRightWidth, border_top: cs.borderTopWidth,
          border_bottom: cs.borderBottomWidth};
};
</script>"""


def samples(info: dict, png: bytes) -> dict:
    x, y, w, h = info["rect"]
    right = x + w - float(info["border_right"][:-2])
    top, bottom = math.floor(y), math.ceil(y + h)
    out = {}
    for n in (3, 6, 9):
        cx = math.floor(right) - n
        out[f"column_{n}"] = ob.pixels(png, [(cx, yy) for yy in range(top, bottom)])
    for name, yy in (("row_top", math.floor(y) + 30), ("row_bottom", math.ceil(y + h) - 20)):
        out[name] = ob.pixels(png, [(xx, yy) for xx in range(math.floor(right) - 24, math.floor(right))])
    out["geometry"] = {"inner_right": right, "top": top, "bottom": bottom,
                       "row_top_y": math.floor(y) + 30, "row_bottom_y": math.ceil(y + h) - 20}
    return out


def measure(browser) -> list:
    out = []
    for case in cases():
        info = browser.evaluate(f"show({json.dumps(case['html'])})", await_promise=True)
        info["pixels"] = samples(info, browser.screenshot())
        out.append(info)
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ob.add_arguments(parser, NAME, ("linux", "windows"))
    args = parser.parse_args()
    result = ob.run_twice(args, PAGE, WIDTH, HEIGHT, measure)
    document = {
        **ob.platform_fields(args, result["version"]),
        "method": f"headless CDP at {WIDTH}x{HEIGHT} and 1x, no input, local file only; screenshot "
                  "Page.captureScreenshot fromSurface, repeated until two match",
        "page": PAGE,
        "record": "client = [clientLeft, clientTop, clientWidth, clientHeight]; scroll_size = "
                  "[scrollWidth, scrollHeight]; offset = [offsetWidth, offsetHeight]; rect/content = "
                  "getBoundingClientRect of #f/#c; scroll_max = offsets after setting 1e6; pixels "
                  "at scroll 0: column_N at x = floor(inner right border edge) - N over the border "
                  "box rows; row_top/row_bottom over x in [floor(inner right) - 24, floor(inner right))",
        "results": [{**c, **r} for c, r in zip(cases(), result["data"])],
    }
    output = ob.output_path(args, NAME)
    ob.write_fixture(output, document)
    print(f"wrote {output} ({len(document['results'])} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
