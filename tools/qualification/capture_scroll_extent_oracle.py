#!/usr/bin/env python3
"""Capture pinned Chromium 147's client, scroll and offset sizes for scroll-extent edge cases.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_scroll_extent_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300,
at device scales 1 and 1.25 (real zoom, `--force-device-scale-factor`),
through `scaled_capture.Browser`. There is no input and no text. Each case
is the innerHTML of `#host`, an absolutely positioned box at (10, 10).

Groups of cases:

- `vertical-columns`: multi-column containers in `vertical-rl` and
  `vertical-lr` (320 px tall, 120 px wide, three columns, 10 px gap,
  `column-fill: auto`), holding boxes split across columns, boxes whose
  content overflows them, more content than three columns hold, and the same
  container as a scroll container.
- `both-sides`: non-scroll containers in `ltr`, `rtl`, `vertical-rl`,
  `vertical-lr` and `vertical-rl` with `rtl`, whose children overflow on
  both x sides (and both y sides), through a negative margin, a relatively
  positioned child and absolutely positioned children; each also as an
  `overflow: hidden` and an `overflow: auto` scroll container, whose
  scroll range is probed by setting `scrollLeft`/`scrollTop` to -1e6 and
  1e6 and reading them back.
- `fractional`: absolutely positioned boxes with fractional sizes (100.3,
  100.5, 100.7 px) at fractional offsets (10.3, 10.5, 10.7 px), with
  borders and padding, content of fractional size overflowing them, and as
  scroll containers.

For every element with an id the page records:

- `client`: [clientLeft, clientTop, clientWidth, clientHeight];
- `scroll`: [scrollWidth, scrollHeight];
- `offset`: [offsetLeft, offsetTop, offsetWidth, offsetHeight];
- `bounding`: `getBoundingClientRect()` as [x, y, width, height];
- for scroll containers (`overflow` not `visible`/`clip`), `range`:
  [scrollLeft, scrollTop] after setting both to -1e6, then after 1e6.

`scroll-metrics-v1` covers only the root scroller; `fragmented-box-size-v1`
covers horizontal columns. The capture runs twice, each run with fresh
browsers, and the two runs must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import scaled_capture  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/scroll-extent-v1/chromium-linux.json"
WIDTH, HEIGHT = 400, 300
SCALES = (1.0, 1.25)

PAGE = """<!doctype html><meta charset=utf-8><style>
html, body { margin: 0 }
#host { position: absolute; left: 10px; top: 10px }
#host div { background: rgba(0, 0, 0, 0.1) }
</style><body><div id=host></div><script>
const rect = r => [r.left, r.top, r.width, r.height];
window.measure = async html => {
  const host = document.getElementById('host');
  host.innerHTML = html;
  await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
  const out = {};
  for (const e of host.querySelectorAll('[id]')) {
    const record = {
      client: [e.clientLeft, e.clientTop, e.clientWidth, e.clientHeight],
      scroll: [e.scrollWidth, e.scrollHeight],
      offset: [e.offsetLeft, e.offsetTop, e.offsetWidth, e.offsetHeight],
      bounding: rect(e.getBoundingClientRect()),
    };
    const overflow = getComputedStyle(e).overflowX;
    if (overflow !== 'visible' && overflow !== 'clip') {
      e.scrollLeft = -1e6; e.scrollTop = -1e6;
      const low = [e.scrollLeft, e.scrollTop];
      e.scrollLeft = 1e6; e.scrollTop = 1e6;
      record.range = [low, [e.scrollLeft, e.scrollTop]];
      e.scrollLeft = 0; e.scrollTop = 0;
    }
    out[e.id] = record;
  }
  return out;
};
</script>"""

VMC = "columns:3;column-gap:10px;column-fill:auto;width:120px;height:320px"


def vertical_columns() -> list:
    cases = []
    for mode in ("vertical-rl", "vertical-lr"):
        mc = f"writing-mode:{mode};{VMC}"
        cases += [
            (f"{mode}-split-auto", f'<div id=mc style="{mc}"><div id=t><div id=c style="width:250px">'
                                   "</div></div></div>"),
            (f"{mode}-split-fixed", f'<div id=mc style="{mc}"><div id=t style="width:250px"></div></div>'),
            (f"{mode}-split-overflowing",
             f'<div id=mc style="{mc}"><div id=t style="width:150px">'
             '<div id=c style="width:300px"></div></div></div>'),
            (f"{mode}-split-overflowing-inline",
             f'<div id=mc style="{mc}"><div id=t style="width:150px">'
             '<div id=c style="width:20px;height:160px"></div></div></div>'),
            (f"{mode}-split-bordered",
             f'<div id=mc style="{mc}"><div id=t style="border:5px solid black;padding:7px">'
             '<div id=c style="width:250px"></div></div></div>'),
            (f"{mode}-beyond-three-columns",
             f'<div id=mc style="{mc}"><div id=t style="width:500px"></div></div>'),
            (f"{mode}-scroller-beyond-three-columns",
             f'<div id=mc style="{mc};overflow:auto;scrollbar-width:none">'
             '<div id=t style="width:500px"></div></div>'),
            (f"{mode}-mid-column",
             f'<div id=mc style="{mc}"><div id=p style="width:50px"></div>'
             '<div id=t style="width:200px"></div></div>'),
        ]
    return cases


BOTH_SIDES_CHILDREN = (
    '<div id=neg style="width:150px;height:20px;margin-left:-20px;margin-top:-10px"></div>'
    '<div id=rel style="position:relative;left:-30px;top:-5px;width:40px;height:20px"></div>'
    '<div id=absl style="position:absolute;left:-25px;top:-15px;width:10px;height:10px"></div>'
    '<div id=absr style="position:absolute;right:-40px;bottom:-35px;width:10px;height:10px"></div>'
)
MODES = (
    ("ltr", "direction:ltr"),
    ("rtl", "direction:rtl"),
    ("vertical-rl", "writing-mode:vertical-rl"),
    ("vertical-lr", "writing-mode:vertical-lr"),
    ("vertical-rl-rtl", "writing-mode:vertical-rl;direction:rtl"),
    ("vertical-lr-rtl", "writing-mode:vertical-lr;direction:rtl"),
)


def both_sides() -> list:
    cases = []
    for mode, style in MODES:
        for overflow in ("visible", "hidden", "auto"):
            extra = "" if overflow == "visible" else f";overflow:{overflow};scrollbar-width:none"
            cases.append((
                f"{mode}-{overflow}",
                f'<div id=b style="position:relative;margin:60px;width:100px;height:80px;{style}{extra}">'
                + BOTH_SIDES_CHILDREN + "</div>",
            ))
    return cases


SIZES = ("100.3", "100.5", "100.7")
OFFSETS = ("10.3", "10.5", "10.7")


def fractional() -> list:
    cases = []
    for size in SIZES:
        boxes = "".join(
            f'<div id=f{i} style="position:absolute;left:{off}px;top:{20 + 130 * i}.{i}px;'
            f'width:{size}px;height:{size}px"></div>'
            for i, off in enumerate(OFFSETS[:2]))
        cases.append((f"size-{size}", boxes))
        cases.append((f"size-{size}-bordered",
                      f'<div id=f style="position:absolute;left:10.5px;top:5.3px;width:{size}px;'
                      f'height:{size}px;border:1.5px solid black;padding:2.3px"></div>'))
        cases.append((f"size-{size}-overflowing",
                      f'<div id=f style="position:absolute;left:10.7px;top:7.7px;width:{size}px;'
                      f'height:{size}px"><div id=c style="width:{size}px;height:150.4px;'
                      'margin-left:20.3px"></div></div>'))
        cases.append((f"size-{size}-scroller",
                      f'<div id=f style="position:absolute;left:10.3px;top:10.3px;width:{size}px;'
                      f'height:{size}px;overflow:auto;scrollbar-width:none;padding:1.5px">'
                      f'<div id=c style="width:{float(size) * 2:g}px;height:{float(size) * 3:g}px">'
                      "</div></div>"))
        cases.append((f"size-{size}-scroller-scrollbar",
                      f'<div id=f style="position:absolute;left:10.5px;top:10.5px;width:{size}px;'
                      f'height:{size}px;overflow:scroll"><div id=c style="width:250.5px;'
                      'height:250.5px"></div></div>'))
        cases.append((f"size-{size}-in-fractional-parent",
                      '<div id=p style="position:absolute;left:0.4px;top:0.6px;width:300.5px;'
                      f'height:200.5px;padding:0.3px"><div id=f style="margin-left:10.5px;'
                      f'width:{size}px;height:{size}px;border:0.5px solid black"></div></div>'))
    return cases


GROUPS = {"vertical-columns": vertical_columns(), "both-sides": both_sides(),
          "fractional": fractional()}


def capture(chrome: Path, directory: Path) -> dict:
    page = directory / "page.html"
    page.write_text(PAGE, encoding="utf-8")
    result = {}
    for scale in SCALES:
        with scaled_capture.Browser(chrome, WIDTH, HEIGHT, scale) as browser:
            browser.load(page)
            result[f"{scale:g}"] = {
                group: [browser.evaluate(f"measure({json.dumps(html)})") for _, html in cases]
                for group, cases in GROUPS.items()
            }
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
                  "network; each case set as the innerHTML of #host (absolute at 10,10), two "
                  "animation frames before measuring",
        "page": PAGE,
        "record": "per element id: client = [clientLeft, clientTop, clientWidth, clientHeight]; "
                  "scroll = [scrollWidth, scrollHeight]; offset = [offsetLeft, offsetTop, "
                  "offsetWidth, offsetHeight]; bounding = getBoundingClientRect [x, y, w, h] in "
                  "viewport CSS px; range (scroll containers) = [[scrollLeft, scrollTop] after "
                  "setting both to -1e6, the same after 1e6]",
        "scales": {
            scale: {
                group: [{"case": name, "html": html, "elements": r}
                        for (name, html), r in zip(GROUPS[group], records)]
                for group, records in groups.items()
            }
            for scale, groups in scales.items()
        },
    }
    scaled_capture.write_fixture(args.output, document)
    count = sum(len(cases) for cases in GROUPS.values())
    print(f"wrote {args.output} ({count} cases x {len(SCALES)} scales)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
