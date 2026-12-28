#!/usr/bin/env python3
"""Capture where pinned Chromium 147 places sticky boxes for each inset form.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_sticky_inset_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300
and 1x, through the browser of the offset-metrics capture. There is no
input and no text. The scroll container `#sc` is 333x217 px at the
viewport origin with `overflow: scroll` and `scrollbar-width: none`, so its
scrollport is the whole box and percentages of it give fractional pixels.

Layouts (`LAYOUTS`):

- `flex`: `#sc` holds a 150 px padded wrapper around `#cb`, a 1200x1200 px
  flex container that centres the 50x40 px sticky box `#s`. Its static
  place is (725, 730) in the scrolled content, with room to move in every
  direction inside its containing block (`#cb`).
- `block`: `#cb` is a 1200x1200 px block; a 580 px spacer comes before `#s`,
  which takes `margin-left: 47.9%` (574.8 px), so the margins limit the
  horizontal room.
- `padded`: as `flex`, but `#sc` also has `padding: 13px` and a 3 px border.

Each case sets `#s`'s inline style (insets, and margins in px or %), then
for each scroll offset in `SCROLLS` sets `scrollLeft`/`scrollTop`, waits two
animation frames and records:

- `scroll`: the scroll offsets read back;
- `rect`: `#s.getBoundingClientRect()` minus `#sc`'s border-box origin, as
  [x, y, width, height];
- `top`, `right`, `bottom`, `left`: `getComputedStyle(#s)`.

`offset-metrics-v1` has one sticky box with `top: 0` that does not move.
The capture runs twice and the two runs must match.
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
FIXTURE = ROOT / "tests/fidelity/fixtures/sticky-inset-v1/chromium-linux.json"

SCROLLER = ("position:absolute;left:0;top:0;width:333px;height:217px;overflow:scroll;"
            "scrollbar-width:none")
STICKY = "position:sticky;width:50px;height:40px;flex:none;background:green"
LAYOUTS = {
    "flex": (f'<div id=sc style="{SCROLLER}"><div style="padding:150px;width:1200px">'
             '<div id=cb style="display:flex;align-items:center;justify-content:center;'
             'width:1200px;height:1200px"><div id=s></div></div></div></div>'),
    "block": (f'<div id=sc style="{SCROLLER}"><div style="padding:150px;width:1200px">'
              '<div id=cb style="width:1200px;height:1200px"><div style="height:580px"></div>'
              '<div id=s></div></div></div></div>'),
    "padded": (f'<div id=sc style="{SCROLLER};padding:13px;border:3px solid black">'
               '<div style="padding:150px;width:1200px">'
               '<div id=cb style="display:flex;align-items:center;justify-content:center;'
               'width:1200px;height:1200px"><div id=s></div></div></div></div>'),
}

SCROLLS = [(0, 0), (400, 450), (700, 700), (760, 771), (1000, 1100), (1167, 1283)]

VALUES = ["0", "10px", "-10px", "10%", "33.3%", "-5%", "calc(10% + 5px)", "calc(50% - 30px)",
          "calc(7.7% - 0.5px)", "auto"]


def cases() -> list[tuple[str, str]]:
    out = []
    for side in ("top", "bottom", "left", "right"):
        for value in VALUES:
            out.append(("flex", f"{side}:{value}"))
    for style in (
        "top:10px;bottom:10px", "top:10%;bottom:20%", "top:calc(50% - 30px);bottom:calc(50% - 30px)",
        "top:60%;bottom:60%", "left:10px;right:10px", "left:10%;right:20%",
        "left:calc(50% - 30px);right:calc(50% - 30px)", "left:60%;right:60%",
        "top:10%;right:10%;bottom:10%;left:10%", "top:-10px;left:-10px",
        "top:33.3%;left:33.3%", "bottom:33.3%;right:33.3%",
        "top:10px;left:10px;margin:5%", "top:10px;left:10px;margin-top:7.7%;margin-left:-3.3%",
        "bottom:10px;right:10px;margin:5%", "bottom:10px;right:10px;margin-bottom:7.7%;margin-right:3.3%",
        "top:10%;margin-top:10px", "bottom:10%;margin-bottom:-10px",
    ):
        out.append(("flex", style))
    for style in ("top:10px", "bottom:10px", "left:10px", "right:10px", "top:10%;left:10%",
                  "bottom:10%;right:10%", "left:10px;margin-right:5%", "right:10px;margin-right:5%"):
        out.append(("block", "margin-left:47.9%;" + style))
    for style in ("top:0", "top:10px", "bottom:10px", "left:10px", "right:10px", "top:10%",
                  "bottom:10%", "left:10%", "right:10%"):
        out.append(("padded", style))
    return out


PAGE = """<!doctype html><meta charset=utf-8><style>
html, body { margin: 0 }
</style><body><div id=slot></div><script>
const frames = () => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
window.measure = async (layout, base, style, scrolls) => {
  const slot = document.getElementById('slot');
  slot.innerHTML = layout;
  const sc = document.getElementById('sc'), s = document.getElementById('s');
  s.style.cssText = base + ';' + style;
  const out = [];
  for (const [x, y] of scrolls) {
    sc.scrollLeft = x; sc.scrollTop = y;
    await frames();
    const o = sc.getBoundingClientRect(), r = s.getBoundingClientRect();
    const cs = getComputedStyle(s);
    out.push({scroll: [sc.scrollLeft, sc.scrollTop],
              rect: [r.left - o.left, r.top - o.top, r.width, r.height],
              top: cs.top, right: cs.right, bottom: cs.bottom, left: cs.left});
  }
  return out;
};
</script>"""


def capture(chrome: Path, directory: Path) -> list:
    path = directory / "page.html"
    path.write_text(PAGE, encoding="utf-8")
    out = []
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(path)
        for layout, style in cases():
            out.append(browser.evaluate(
                f"measure({json.dumps(LAYOUTS[layout])}, {json.dumps(STICKY)}, {json.dumps(style)}, "
                f"{json.dumps(SCROLLS)})", await_promise=True))
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-sticky-inset-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    all_cases = cases()
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network; #sc 333x217 at 0,0 with "
                  "overflow scroll and scrollbar-width none; scroll set by script, then two frames",
        "page": PAGE,
        "layouts": LAYOUTS,
        "sticky_base_style": STICKY,
        "scrolls": SCROLLS,
        "record": "per scroll offset: scroll = [scrollLeft, scrollTop] read back; rect = #s "
                  "getBoundingClientRect minus #sc's border-box origin [x, y, w, h]; top/right/"
                  "bottom/left = getComputedStyle(#s)",
        "results": [{"layout": layout, "style": style, "steps": r}
                    for (layout, style), r in zip(all_cases, first)],
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output} ({len(all_cases)} cases x {len(SCROLLS)} scroll offsets)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
