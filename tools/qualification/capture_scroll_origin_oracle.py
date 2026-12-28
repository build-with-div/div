#!/usr/bin/env python3
"""Capture pinned Chromium 147's scroll range when overflow starts before the scrollport.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_scroll_origin_oracle.py [--chrome PATH]

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 600x400
and 1x (`oracle_browsers.LinuxBrowser`), with no input and no text. Linux
headless Chrome draws classic scrollbars: 15 px for `scrollbar-width: auto`
(the capture records `clientWidth`/`clientHeight`, which show it), so no
Windows recording is needed for the scrollbar's place.

`origin` cases: the scroller `#sc` is 200x150 px with a 3 px border at
(10, 10), with `overflow` of `auto`, `hidden` or `scroll`, in each `MODES`
writing mode and direction. Its only child `#ch` is 400x300 px and starts a
fractional distance before the scrollport: by a negative margin (`left`,
`top`, both, `right`, `bottom`), by `position: relative` with negative
`left`/`top`, or absolutely positioned at negative `left`/`top`, for each
distance in `DISTANCES`. Each case reads the state after load, then after
each `STEPS` assignment to `scrollLeft`/`scrollTop` and two animation frames:

- `scroll`: [scrollLeft, scrollTop] read back;
- `scroll_size`: [scrollWidth, scrollHeight];
- `client`: [clientLeft, clientTop, clientWidth, clientHeight];
- `child`: `#ch.getBoundingClientRect()` minus `#sc`'s border-box origin,
  [x, y, width, height].

`sticky` cases: a 300x200 px scroller with a 2 px border and
`overflow: scroll` (both classic scrollbars shown), in each writing mode and
direction of `MODES`. It holds a 200 px padded wrapper around `#cb`, a
1000x900 px block whose first child is a 400 px (block-size) spacer, then the
40x30 px sticky box `#s` with `margin-inline-start: 400px`, so its static
place is 600 px into the content on both axes and it has room in every
direction. `#s` takes each `STICKY` inset style. For each fraction in
`FRACTIONS` the script sets both scroll offsets to that fraction of the
scroll range, toward the negative end on an axis whose offsets are negative
(found by setting -1e9 first), rounded to an integer, waits two frames and
records the scroll offsets read back and `#s.getBoundingClientRect()` minus
`#sc`'s border-box origin. The scroller's `client` box is recorded once.

The capture runs twice and the two runs must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import oracle_browsers as ob  # noqa: E402

NAME = "scroll-origin-v1"
WIDTH, HEIGHT = 600, 400

MODES = {
    "ltr": "writing-mode:horizontal-tb;direction:ltr",
    "rtl": "writing-mode:horizontal-tb;direction:rtl",
    "vertical-rl": "writing-mode:vertical-rl;direction:ltr",
    "vertical-rl-rtl": "writing-mode:vertical-rl;direction:rtl",
    "vertical-lr": "writing-mode:vertical-lr;direction:ltr",
    "vertical-lr-rtl": "writing-mode:vertical-lr;direction:rtl",
}
ORIGIN_MODES = ("ltr", "rtl", "vertical-rl", "vertical-lr")
OVERFLOWS = ("auto", "hidden", "scroll")
DISTANCES = ("100.3px", "100.5px", "100.7px")
PLACEMENTS = {
    "margin-left": "margin-left:-{d}",
    "margin-top": "margin-top:-{d}",
    "margin-left-top": "margin-left:-{d};margin-top:-{d}",
    "margin-right": "margin-right:-{d}",
    "margin-bottom": "margin-bottom:-{d}",
    "relative": "position:relative;left:-{d};top:-{d}",
    "absolute": "position:absolute;left:-{d};top:-{d}",
}
STEPS = [["min", -1e6, -1e6], ["max", 1e6, 1e6], ["fraction", 50.5, 50.6],
         ["negative-fraction", -50.5, -50.6], ["min-again", -1e6, -1e6]]

STICKY = ["top:10px", "left:10px", "bottom:10px", "right:10px", "top:10%", "left:10%", "bottom:10%",
          "right:10%", "top:10px;left:10px", "bottom:10%;right:10%", "top:33.3%;left:33.3%",
          "top:-10px;left:-10px"]
FRACTIONS = [0, 0.2, 0.4, 0.5, 0.6, 0.8, 1]


def origin_cases() -> list[dict]:
    out = []
    for mode in ORIGIN_MODES:
        for overflow in OVERFLOWS:
            for placement, template in PLACEMENTS.items():
                for distance in DISTANCES:
                    child = template.format(d=distance) + ";width:400px;height:300px;background:green"
                    html = (f'<div id=sc style="position:absolute;left:10px;top:10px;width:200px;'
                            f'height:150px;border:3px solid black;overflow:{overflow};{MODES[mode]}">'
                            f'<div id=ch style="{child}"></div></div>')
                    out.append({"mode": mode, "overflow": overflow, "placement": placement,
                                "distance": distance, "html": html})
    return out


def sticky_cases() -> list[dict]:
    out = []
    for mode, style in MODES.items():
        for inset in STICKY:
            html = (f'<div id=sc style="position:absolute;left:10px;top:10px;width:300px;height:200px;'
                    f'border:2px solid black;overflow:scroll;{style}"><div style="padding:200px">'
                    '<div id=cb style="width:1000px;height:900px"><div style="block-size:400px"></div>'
                    '<div id=s style="position:sticky;width:40px;height:30px;'
                    f'margin-inline-start:400px;background:green;{inset}"></div></div></div></div>')
            out.append({"mode": mode, "inset": inset, "html": html})
    return out


PAGE = """<!doctype html><meta charset=utf-8><style>
html, body { margin: 0 }
</style><body><div id=slot></div><script>
const frames = () => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
const box = (sc, e) => { const o = sc.getBoundingClientRect(), r = e.getBoundingClientRect();
  return [r.left - o.left, r.top - o.top, r.width, r.height]; };
window.origin = async (html, steps) => {
  const slot = document.getElementById('slot');
  slot.innerHTML = html;
  await frames();
  const sc = document.getElementById('sc'), ch = document.getElementById('ch');
  const read = () => ({scroll: [sc.scrollLeft, sc.scrollTop],
    scroll_size: [sc.scrollWidth, sc.scrollHeight],
    client: [sc.clientLeft, sc.clientTop, sc.clientWidth, sc.clientHeight], child: box(sc, ch)});
  const out = [{step: 'initial', ...read()}];
  for (const [name, x, y] of steps) {
    sc.scrollLeft = x; sc.scrollTop = y;
    await frames();
    out.push({step: name, set: [x, y], ...read()});
  }
  return out;
};
window.sticky = async (html, fractions) => {
  const slot = document.getElementById('slot');
  slot.innerHTML = html;
  await frames();
  const sc = document.getElementById('sc'), s = document.getElementById('s');
  const extreme = (prop) => { sc[prop] = -1e9; const low = sc[prop]; sc[prop] = 1e9;
    const high = sc[prop]; sc[prop] = 0; return low < 0 ? low : high; };
  const ex = extreme('scrollLeft'), ey = extreme('scrollTop');
  const steps = [];
  for (const f of fractions) {
    const x = Math.round(f * ex), y = Math.round(f * ey);
    sc.scrollLeft = x; sc.scrollTop = y;
    await frames();
    steps.push({fraction: f, set: [x, y], scroll: [sc.scrollLeft, sc.scrollTop], rect: box(sc, s)});
  }
  return {client: [sc.clientLeft, sc.clientTop, sc.clientWidth, sc.clientHeight],
          scroll_size: [sc.scrollWidth, sc.scrollHeight], extremes: [ex, ey], steps};
};
</script>"""


def measure(browser) -> dict:
    origin = [browser.evaluate(f"origin({json.dumps(c['html'])}, {json.dumps(STEPS)})",
                               await_promise=True) for c in origin_cases()]
    sticky = [browser.evaluate(f"sticky({json.dumps(c['html'])}, {json.dumps(FRACTIONS)})",
                               await_promise=True) for c in sticky_cases()]
    return {"origin": origin, "sticky": sticky}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ob.add_arguments(parser, NAME)
    args = parser.parse_args()
    result = ob.run_twice(args, PAGE, WIDTH, HEIGHT, measure)
    data = result["data"]
    document = {
        **ob.platform_fields(args, result["version"]),
        "method": f"headless CDP at {WIDTH}x{HEIGHT} and 1x, no input, no network; scroll offsets "
                  "set by script, then two animation frames",
        "page": PAGE,
        "modes": MODES,
        "origin_steps": STEPS,
        "origin_record": "per step: scroll = [scrollLeft, scrollTop]; scroll_size = [scrollWidth, "
                         "scrollHeight]; client = [clientLeft, clientTop, clientWidth, clientHeight]; "
                         "child = #ch rect minus #sc border-box origin [x, y, w, h]",
        "origin": [{**c, "steps": r} for c, r in zip(origin_cases(), data["origin"])],
        "sticky_fractions": FRACTIONS,
        "sticky_record": "extremes = most negative offset if the axis goes negative, else the "
                         "largest; per step: set = offsets assigned, scroll = read back, rect = #s "
                         "rect minus #sc border-box origin [x, y, w, h]",
        "sticky": [{**c, **r} for c, r in zip(sticky_cases(), data["sticky"])],
    }
    output = ob.output_path(args, NAME)
    ob.write_fixture(output, document)
    print(f"wrote {output} ({len(document['origin'])} origin cases x {len(STEPS) + 1} states, "
          f"{len(document['sticky'])} sticky cases x {len(FRACTIONS)} offsets)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
