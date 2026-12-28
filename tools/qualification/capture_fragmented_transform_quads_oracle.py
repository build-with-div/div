#!/usr/bin/env python3
"""Capture pinned Chromium 147's client rects of transformed boxes split across columns.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_fragmented_transform_quads_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300,
at device scales 1 and 1.25 (real zoom, `--force-device-scale-factor`),
through `scaled_capture.Browser`. There is no input and no text. Every case
is put into `#mc`, a multi-column container at left 10 px, top 10 px,
320 px wide and 120 px tall, with `columns: 3`, `column-gap: 10px` and
`column-fill: auto`, as in `fragmented-box-size-v1`; a case may add its own
style to `#mc` (`mc`), for example a transform on the multicol container.

Cases transform the split box itself (rotate, rotate about its corner,
translate plus scale, a fractional scale), an ancestor that is split with it
(rotate, translate plus scale), the multicol container, a `preserve-3d`
parent with a 3D-transformed child against the same parent flattened (and
with perspective), and a split box inside a split, transformed ancestor,
including an unsplit transformed child there.

For every element with an id the page records, in CSS px in viewport
coordinates (not relative to `#mc`, whose own box may be transformed):

- `bounding`: `getBoundingClientRect()` as [x, y, width, height];
- `client_rects`: `getClientRects()`, one rect per fragment;
- `offset`: [offsetLeft, offsetTop, offsetWidth, offsetHeight].

`fragmented-box-size-v1` has the same multicol container without
transforms. The capture runs twice, each run with fresh browsers, and the
two runs must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import scaled_capture  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/fragmented-transform-quads-v1/chromium-linux.json"
WIDTH, HEIGHT = 400, 300
SCALES = (1.0, 1.25)
MC = ("position:absolute;left:10px;top:10px;width:320px;height:120px;columns:3;"
      "column-gap:10px;column-fill:auto")

PAGE = """<!doctype html><meta charset=utf-8><style>
html, body { margin: 0 }
#mc div { background: rgba(0, 0, 0, 0.1) }
</style><body><div id=mc></div><script>
const rect = r => [r.left, r.top, r.width, r.height];
window.measure = (html, style) => {
  const mc = document.getElementById('mc');
  mc.setAttribute('style', style);
  mc.innerHTML = html;
  const out = {mc: {bounding: rect(mc.getBoundingClientRect()),
                    client_rects: Array.from(mc.getClientRects(), rect),
                    offset: [mc.offsetLeft, mc.offsetTop, mc.offsetWidth, mc.offsetHeight]}};
  for (const e of mc.querySelectorAll('[id]')) {
    out[e.id] = {
      bounding: rect(e.getBoundingClientRect()),
      client_rects: Array.from(e.getClientRects(), rect),
      offset: [e.offsetLeft, e.offsetTop, e.offsetWidth, e.offsetHeight],
    };
  }
  return out;
};
</script>"""

TALL = '<div id=t style="height:250px;{}"></div>'
CASES = [
    ("plain", "", TALL.format("")),
    ("rotate", "", TALL.format("transform:rotate(30deg)")),
    ("rotate-origin-corner", "", TALL.format("transform:rotate(30deg);transform-origin:0 0")),
    ("rotate-45", "", TALL.format("transform:rotate(45deg)")),
    ("translate-scale", "", TALL.format("transform:translate(5px,7px) scale(1.5)")),
    ("scale-fractional", "", TALL.format("transform:scale(1.25)")),
    ("translate-fractional", "", TALL.format("transform:translate(0.3px,0.5px)")),
    ("rotate-mid-column", "",
     '<div id=p style="height:50px"></div>' + TALL.format("transform:rotate(20deg)")),
    ("rotate-bordered", "",
     '<div id=t style="border:5px solid black;padding:7px;transform:rotate(15deg)">'
     '<div id=c style="height:250px"></div></div>'),
    ("rotate-clone", "",
     '<div id=t style="border:5px solid black;padding:7px;box-decoration-break:clone;'
     'transform:rotate(15deg)"><div id=c style="height:250px"></div></div>'),
    ("ancestor-rotate", "",
     '<div id=a style="transform:rotate(15deg)"><div id=t style="height:250px"></div></div>'),
    ("ancestor-translate-scale", "",
     '<div id=a style="transform:translate(4px,6px) scale(0.8)">'
     '<div id=p style="height:60px"></div><div id=t style="height:200px"></div></div>'),
    ("multicol-rotate", MC + ";transform:rotate(10deg)", TALL.format("")),
    ("multicol-translate-scale", MC + ";transform:translate(3px,2px) scale(1.2)",
     TALL.format("")),
    ("preserve-3d", "",
     '<div id=a style="transform-style:preserve-3d;transform:rotateY(20deg)">'
     '<div id=t style="height:250px;transform:rotateX(30deg)"></div></div>'),
    ("flat", "",
     '<div id=a style="transform-style:flat;transform:rotateY(20deg)">'
     '<div id=t style="height:250px;transform:rotateX(30deg)"></div></div>'),
    ("preserve-3d-perspective", "",
     '<div id=a style="transform-style:preserve-3d;perspective:200px;transform:rotateY(20deg)">'
     '<div id=t style="height:250px;transform:rotateX(30deg)"></div></div>'),
    ("flat-perspective", "",
     '<div id=a style="transform-style:flat;perspective:200px;transform:rotateY(20deg)">'
     '<div id=t style="height:250px;transform:rotateX(30deg)"></div></div>'),
    ("preserve-3d-translate-z", "",
     '<div id=a style="transform-style:preserve-3d;perspective:300px">'
     '<div id=t style="height:250px;transform:translateZ(40px)"></div></div>'),
    ("flat-translate-z", "",
     '<div id=a style="transform-style:flat;perspective:300px">'
     '<div id=t style="height:250px;transform:translateZ(40px)"></div></div>'),
    ("split-in-split-ancestor", "",
     '<div id=a style="transform:translate(3px,4px) rotate(10deg);padding:5px">'
     '<div id=b style="height:150px"></div><div id=t style="height:120px"></div></div>'),
    ("split-transformed-in-split-ancestor", "",
     '<div id=a style="transform:rotate(-8deg);padding:5px">'
     '<div id=b style="height:90px"></div>'
     '<div id=t style="height:120px;transform:translate(2.5px,0) scale(1.1)"></div></div>'),
    ("unsplit-transformed-in-split-ancestor", "",
     '<div id=a style="transform:rotate(12deg)"><div id=b style="height:100px"></div>'
     '<div id=t style="height:60px;transform:rotate(30deg)"></div>'
     '<div id=q style="height:100px"></div></div>'),
    ("nested-split-ancestors", "",
     '<div id=a style="transform:scale(0.9);border:2px solid black">'
     '<div id=b style="transform:rotate(5deg);padding:3px">'
     '<div id=t style="height:260px"></div></div></div>'),
]


def capture(chrome: Path, directory: Path) -> dict:
    page = directory / "page.html"
    page.write_text(PAGE, encoding="utf-8")
    result = {}
    for scale in SCALES:
        with scaled_capture.Browser(chrome, WIDTH, HEIGHT, scale) as browser:
            browser.load(page)
            result[f"{scale:g}"] = [
                browser.evaluate(f"measure({json.dumps(html)}, {json.dumps(mc or MC)})")
                for _, mc, html in CASES
            ]
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    scales = scaled_capture.run_twice(lambda directory: capture(args.chrome, directory))
    document = {
        "chromium": scaled_capture.CHROMIUM_VERSION,
        "platform": "linux",
        "sha256": {"chrome": scaled_capture.sha256(args.chrome)},
        "method": "headless CDP at 400x300, --force-device-scale-factor above 1, no input, no "
                  "network; each case sets #mc's style (default below) and innerHTML",
        "multicol": MC,
        "page": PAGE,
        "record": "per element id (and mc), CSS px in viewport coordinates: bounding = "
                  "getBoundingClientRect [x, y, w, h]; client_rects = getClientRects; offset = "
                  "[offsetLeft, offsetTop, offsetWidth, offsetHeight]",
        "scales": {
            scale: [{"case": name, "mc": mc or MC, "html": html, "elements": r}
                    for (name, mc, html), r in zip(CASES, results)]
            for scale, results in scales.items()
        },
    }
    scaled_capture.write_fixture(args.output, document)
    print(f"wrote {args.output} ({len(CASES)} cases x {len(SCALES)} scales)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
