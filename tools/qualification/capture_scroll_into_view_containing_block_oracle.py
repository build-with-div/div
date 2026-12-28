#!/usr/bin/env python3
"""Capture pinned Chromium 147's scrollIntoView for out-of-flow targets with unusual containing blocks.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_scroll_into_view_containing_block_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300,
at device scales 1 and 1.25 (real zoom, `--force-device-scale-factor`),
through `scaled_capture.Browser`. There is no input and no text (inline
content is empty inline-blocks with `font-size: 0`).

The page body is 1200x1500 px, so the root scrolls. In it `#s1` is a
300x200 px scroll container at (20, 30) with 900x1100 px of content; 150 px
into it sits `#s2`, a 200x120 px scroll container with 500x900 px of
content. Neither shows scrollbars (`scrollbar-width: none`). Each case puts
the target `#t` (an absolutely positioned 30x30 px box) inside `#s2`:

- inside a `position: relative` span that wraps over three lines (its
  containing block is the span), with insets, without insets (static
  position), and with `right`/`bottom` insets; `#s2` positioned or not;
- under a `display: contents; position: relative` element (no box, so no
  containing block), with `#s2` positioned, only `#s1` positioned (so the
  target escapes `#s2`; `#s1` is absolutely positioned unless a case sets
  it `static`), or neither (then the relatively positioned body).

Before each call every scroller is reset to the same offsets (root 13, 7;
`#s1` 5, 37; `#s2` 3, 11 as [scrollLeft, scrollTop]); then the page calls
`#t.scrollIntoView(options)` for each entry of `OPTIONS`, waits two
animation frames and records `[scrollLeft, scrollTop]` of the root
(`document.scrollingElement`), `#s1` and `#s2`, plus the target's and the
containing span's `getBoundingClientRect()` (viewport CSS px). The capture
runs twice, each run with fresh browsers, and the two runs must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import scaled_capture  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/scroll-into-view-containing-block-v1/chromium-linux.json"
WIDTH, HEIGHT = 400, 300
SCALES = (1.0, 1.25)
OPTIONS = (None, {"block": "center"}, {"block": "center", "inline": "center"},
           {"block": "end", "inline": "nearest"})
RESET = {"root": [13, 7], "s1": [5, 37], "s2": [3, 11]}

PAGE = """<!doctype html><meta charset=utf-8><style>
html, body { margin: 0 }
body { width: 1200px; height: 1500px; position: relative }
#s1 { position: absolute; left: 20px; top: 30px; width: 300px; height: 200px; overflow: auto;
      scrollbar-width: none }
#s2 { margin: 150px 0 0 40px; width: 200px; height: 120px; overflow: auto; scrollbar-width: none }
.ib { display: inline-block; width: 50px; height: 20px; background: rgba(0, 0, 0, 0.2) }
#t { position: absolute; width: 30px; height: 30px; background: green }
</style><body><div id=host></div><script>
const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
const settle = () => frame().then(frame);
const rect = e => { const r = e.getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; };
window.setup = async html => {
  document.getElementById('host').innerHTML = html;
  await settle();
};
window.run = async options => {
  const root = document.scrollingElement, s1 = document.getElementById('s1'),
        s2 = document.getElementById('s2'), t = document.getElementById('t');
  const reset = RESET;
  for (const [e, [x, y]] of [[root, reset.root], [s1, reset.s1], [s2, reset.s2]]) {
    e.scrollLeft = x; e.scrollTop = y;
  }
  await settle();
  const before = [root, s1, s2].map(e => [e.scrollLeft, e.scrollTop]);
  if (options === null) t.scrollIntoView(); else t.scrollIntoView(options);
  await settle();
  const cb = document.getElementById('cb');
  return {
    before,
    root: [root.scrollLeft, root.scrollTop],
    s1: [s1.scrollLeft, s1.scrollTop],
    s2: [s2.scrollLeft, s2.scrollTop],
    t: rect(t),
    cb: cb ? Array.from(cb.getClientRects(), r => [r.left, r.top, r.width, r.height]) : null,
  };
};
</script>"""

IB3 = '<span class=ib></span><span class=ib></span><span class=ib></span>'


def tree(inner: str, s2_style: str = "", s1_style: str = "") -> str:
    return (f'<div id=s1 style="{s1_style}"><div style="width:900px">'
            f'<div id=s2 style="{s2_style}"><div style="width:500px;height:900px">'
            '<div style="height:300px"></div>'
            f'<div id=line style="width:120px;font-size:0;line-height:0;margin-left:60px">{inner}</div>'
            '</div></div><div style="height:800px"></div></div></div>')


def span(target_style: str) -> str:
    return (f'<span id=cb style="position:relative">{IB3}'
            f'<span id=t style="{target_style}"></span>{IB3}</span>')


def contents(target_style: str) -> str:
    return (f'<div id=dc style="display:contents;position:relative">'
            f'<div id=t style="{target_style}"></div></div>')


CASES = [
    ("span-insets", tree(span("left:10px;top:20px"))),
    ("span-insets-s2-positioned", tree(span("left:10px;top:20px"), "position:relative")),
    ("span-static", tree(span(""))),
    ("span-right-bottom", tree(span("right:5px;bottom:7px"))),
    ("span-far-insets", tree(span("left:250px;top:200px"))),
    ("span-fractional-insets", tree(span("left:10.5px;top:20.3px"))),
    ("contents-s2-positioned", tree(contents("left:250px;top:400px"), "position:relative")),
    ("contents-s1-positioned", tree(contents("left:250px;top:400px"), "", "position:relative")),
    ("contents-s1-static-position", tree(contents(""), "", "position:relative")),
    ("contents-no-positioned-scroller", tree(contents("left:600px;top:700px"),
                                             "", "position:static")),
    ("contents-static-in-s2", tree(contents(""), "position:relative")),
]


def capture(chrome: Path, directory: Path) -> dict:
    page = directory / "page.html"
    page.write_text(PAGE.replace("const reset = RESET;", f"const reset = {json.dumps(RESET)};"),
                    encoding="utf-8")
    result = {}
    for scale in SCALES:
        with scaled_capture.Browser(chrome, WIDTH, HEIGHT, scale) as browser:
            browser.load(page)
            cases = []
            for _, html in CASES:
                browser.evaluate(f"setup({json.dumps(html)})")
                cases.append([browser.evaluate(f"run({json.dumps(options)})") for options in OPTIONS])
            result[f"{scale:g}"] = cases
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
                  "network; each case set as the innerHTML of #host, scrollers reset, then "
                  "#t.scrollIntoView(options) and two animation frames",
        "page": PAGE,
        "reset": RESET,
        "options": list(OPTIONS),
        "record": "per call: before = [[scrollLeft, scrollTop]] of root, #s1, #s2 after the "
                  "reset; root, s1, s2 = [scrollLeft, scrollTop] after the call; t = #t "
                  "getBoundingClientRect [x, y, w, h]; cb = #cb getClientRects (null if none)",
        "scales": {
            scale: [{"case": name, "html": html,
                     "calls": [{"options": o, **r} for o, r in zip(OPTIONS, calls)]}
                    for (name, html), calls in zip(CASES, cases)]
            for scale, cases in scales.items()
        },
    }
    scaled_capture.write_fixture(args.output, document)
    print(f"wrote {args.output} ({len(CASES)} cases x {len(OPTIONS)} calls x {len(SCALES)} scales)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
