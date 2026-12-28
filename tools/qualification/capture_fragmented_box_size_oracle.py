#!/usr/bin/env python3
"""Capture the sizes pinned Chromium 147 reports for boxes broken across columns.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_fragmented_box_size_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300
and 1x, through the browser of the offset-metrics capture. There is no
input and no text. Every case is put into `#mc`, a multi-column container
at left 10 px, top 10 px, 320 px wide and 120 px tall, with `columns: 3`,
`column-gap: 10px` and `column-fill: auto`, so each column is 100 px wide
and 120 px tall and the columns start at x 0, 110 and 220 inside `#mc`.

Cases break a block taller than one column (auto and fixed heights, more
content than three columns hold, content overflowing a fixed height),
borders and padding with `box-decoration-break: slice` and `clone`, nested
blocks, `break-inside: avoid` on a block that fits a column and one that
does not, a table, column and row flex boxes and a grid spanning columns,
a block starting in the middle of a column, a margin at a break, and
`min-height` and percentage heights.

For every element with an id the page records, in px relative to the
border-box origin of `#mc`:

- `bounding`: `getBoundingClientRect()` as [x, y, width, height];
- `client_rects`: `getClientRects()`, one rect per fragment;
- `offset`: [offsetLeft, offsetTop, offsetWidth, offsetHeight] (the
  offset parent is `#mc`, which is absolutely positioned);
- `client`: [clientLeft, clientTop, clientWidth, clientHeight];
- `scroll`: [scrollWidth, scrollHeight];
- `height` and `width`: `getComputedStyle()` values.

`offset-metrics-v1` has one box split across two columns and records only
its offset metrics; `multicol-sizes-v1` records container sizes, not
fragments. The capture runs twice and the two runs must match.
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
FIXTURE = ROOT / "tests/fidelity/fixtures/fragmented-box-size-v1/chromium-linux.json"

PAGE = """<!doctype html><meta charset=utf-8><style>
html, body { margin: 0 }
#mc { position: absolute; left: 10px; top: 10px; width: 320px; height: 120px;
      columns: 3; column-gap: 10px; column-fill: auto }
#mc div, #mc table { background: rgba(0, 0, 0, 0.1) }
</style><body><div id=mc></div><script>
const rect = (r, o) => [r.left - o.left, r.top - o.top, r.width, r.height];
window.measure = (html) => {
  const mc = document.getElementById('mc');
  mc.innerHTML = html;
  const o = mc.getBoundingClientRect();
  const out = {};
  for (const e of mc.querySelectorAll('[id]')) {
    const cs = getComputedStyle(e);
    out[e.id] = {
      bounding: rect(e.getBoundingClientRect(), o),
      client_rects: Array.from(e.getClientRects(), r => rect(r, o)),
      offset: [e.offsetLeft, e.offsetTop, e.offsetWidth, e.offsetHeight],
      client: [e.clientLeft, e.clientTop, e.clientWidth, e.clientHeight],
      scroll: [e.scrollWidth, e.scrollHeight],
      height: cs.height,
      width: cs.width,
    };
  }
  return out;
};
</script>"""

BORDERED = "border:5px solid black;padding:7px"


def rows(count: int, height: int, prefix: str = "r") -> str:
    return "".join(
        f'<tr id={prefix}{i}><td style="width:60px;height:{height}px;padding:0"></td></tr>' for i in range(count)
    )


def items(count: int, style: str) -> str:
    return "".join(f'<div id=i{i} style="{style}"></div>' for i in range(count))


CASES = [
    ("tall-auto", '<div id=t><div id=c style="height:300px"></div></div>'),
    ("tall-fixed", '<div id=t style="height:300px"></div>'),
    ("two-columns-exact", '<div id=t><div id=c style="height:240px"></div></div>'),
    ("beyond-three-columns-auto", '<div id=t><div id=c style="height:500px"></div></div>'),
    ("beyond-three-columns-fixed", '<div id=t style="height:500px"></div>'),
    ("fixed-overflowing-content",
     '<div id=t style="height:150px"><div id=c style="height:300px"></div></div>'),
    ("fixed-overflow-hidden",
     '<div id=t style="height:150px;overflow:hidden"><div id=c style="height:300px"></div></div>'),
    ("slice-auto", f'<div id=t style="{BORDERED};box-decoration-break:slice">'
                   '<div id=c style="height:250px"></div></div>'),
    ("clone-auto", f'<div id=t style="{BORDERED};box-decoration-break:clone">'
                   '<div id=c style="height:250px"></div></div>'),
    ("slice-fixed", f'<div id=t style="{BORDERED};box-decoration-break:slice;height:250px"></div>'),
    ("clone-fixed", f'<div id=t style="{BORDERED};box-decoration-break:clone;height:250px"></div>'),
    ("slice-border-box", f'<div id=t style="{BORDERED};box-decoration-break:slice;'
                         'box-sizing:border-box;height:250px"></div>'),
    ("clone-border-box", f'<div id=t style="{BORDERED};box-decoration-break:clone;'
                         'box-sizing:border-box;height:250px"></div>'),
    ("clone-short", f'<div id=t style="{BORDERED};box-decoration-break:clone">'
                    '<div id=c style="height:60px"></div></div>'),
    ("nested-slice", '<div id=a style="padding:4px;border:2px solid black">'
                     '<div id=b style="margin:6px 0;border:3px solid black">'
                     '<div id=c style="height:200px"></div></div></div>'),
    ("nested-clone", '<div id=a style="padding:4px;border:2px solid black;box-decoration-break:clone">'
                     '<div id=b style="margin:6px 0;border:3px solid black;box-decoration-break:clone">'
                     '<div id=c style="height:200px"></div></div></div>'),
    ("nested-fixed", '<div id=a style="height:260px"><div id=b style="height:50%">'
                     '<div id=c style="height:100px"></div></div></div>'),
    ("avoid-fits", '<div id=p style="height:80px"></div>'
                   '<div id=t style="height:60px;break-inside:avoid"></div>'
                   '<div id=q style="height:20px"></div>'),
    ("avoid-auto-content", '<div id=p style="height:80px"></div>'
                           '<div id=t style="break-inside:avoid"><div id=c style="height:60px"></div></div>'
                           '<div id=q style="height:20px"></div>'),
    ("avoid-too-tall", '<div id=p style="height:80px"></div>'
                       '<div id=t style="height:200px;break-inside:avoid"></div>'),
    ("avoid-bordered", '<div id=p style="height:80px"></div>'
                       f'<div id=t style="{BORDERED};height:40px;break-inside:avoid"></div>'),
    ("table", '<table id=t style="border-spacing:0;border:2px solid black">'
              + rows(8, 30) + "</table>"),
    ("table-spacing", '<table id=t style="border-spacing:4px;border:2px solid black">'
                      + rows(8, 30) + "</table>"),
    ("table-collapse", '<table id=t style="border-collapse:collapse;border:2px solid black">'
                       + rows(8, 30) + "</table>"),
    ("flex-column", '<div id=t style="display:flex;flex-direction:column">'
                    + items(7, "height:40px;flex:none") + "</div>"),
    ("flex-column-bordered", f'<div id=t style="display:flex;flex-direction:column;{BORDERED}">'
                             + items(7, "height:40px;flex:none") + "</div>"),
    ("flex-row", '<div id=t style="display:flex"><div id=i0 style="flex:1;height:250px"></div>'
                 '<div id=i1 style="flex:1;height:100px"></div></div>'),
    ("flex-row-stretch", '<div id=t style="display:flex"><div id=i0 style="flex:1;height:250px"></div>'
                         '<div id=i1 style="flex:1"></div></div>'),
    ("grid", '<div id=t style="display:grid;grid-template-rows:repeat(5,50px);row-gap:5px">'
             + items(5, "") + "</div>"),
    ("mid-column", '<div id=p style="height:50px"></div><div id=t style="height:200px"></div>'),
    ("mid-column-bordered", '<div id=p style="height:50px"></div>'
                            f'<div id=t style="{BORDERED}"><div id=c style="height:200px"></div></div>'),
    ("mid-column-clone", '<div id=p style="height:50px"></div>'
                         f'<div id=t style="{BORDERED};box-decoration-break:clone">'
                         '<div id=c style="height:200px"></div></div>'),
    ("margin-at-break", '<div id=p style="height:100px"></div>'
                        '<div id=t style="margin-top:30px;height:100px"></div>'),
    ("margin-inside-break", '<div id=p style="height:100px"></div>'
                            '<div id=t style="margin-top:10px;height:100px"></div>'),
    ("min-height", '<div id=t style="min-height:300px"></div>'),
    ("percent-height", '<div id=t style="height:150%"></div>'),
    ("percent-height-child", '<div id=t style="height:300px"><div id=c style="height:50%"></div></div>'),
    ("padding-only", '<div id=t style="padding:100px 0"></div>'),
]


def capture(chrome: Path, directory: Path) -> list:
    path = directory / "page.html"
    path.write_text(PAGE, encoding="utf-8")
    out = []
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(path)
        for _, html in CASES:
            out.append(browser.evaluate(f"measure({json.dumps(html)})"))
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-fragmented-box-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network; each case set as the "
                  "innerHTML of #mc (320x120 at 10,10; columns 3; column-gap 10px; column-fill auto)",
        "page": PAGE,
        "record": "per element id, px relative to #mc's border box: bounding = getBoundingClientRect "
                  "[x, y, w, h]; client_rects = getClientRects; offset = [offsetLeft, offsetTop, "
                  "offsetWidth, offsetHeight]; client = [clientLeft, clientTop, clientWidth, "
                  "clientHeight]; scroll = [scrollWidth, scrollHeight]; height/width = getComputedStyle",
        "results": [{"case": name, "html": html, "elements": r} for (name, html), r in zip(CASES, first)],
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output} ({len(CASES)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
