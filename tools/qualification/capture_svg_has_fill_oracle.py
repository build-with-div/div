#!/usr/bin/env python3
"""Capture whether pinned Chromium 147 treats an SVG shape as having a fill.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_svg_has_fill_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300
and 1x, through the browser of the offset-metrics capture. There is no
input and no text. The page has a hidden `<svg>` of shared definitions
(`#grad`, a horizontal linear gradient from rgb(0,0,255) to
rgb(255,255,0), and `#notpaint`, a `<rect>` that is not a paint server),
then one 60x60 `<svg>` per case, placed absolutely on a 64 px grid on a
white page. The shape under test, `.s`, is centred at (30, 30) in its
`<svg>`; it has no stroke.

Cases (`CASES`) set `fill` to `none`, a colour, `url(#missing)` with and
without a fallback, `url(#grad)`, a reference to a non-paint-server
element, `context-fill` outside and inside a marker (where the shape is the
marker's `<rect>` and the referencing path has a coloured fill or `fill:
none`), `currentColor`, and colours made invisible with `fill-opacity: 0`,
`transparent`, a zero-alpha colour, `visibility: hidden` and `opacity: 0`.

Each case records:

- `computed_fill`: `getComputedStyle(shape).fill`;
- `pixel`: the screenshot's [r, g, b] at the shape's centre;
- `in_fill` and `out_fill`: `shape.isPointInFill()` at the shape's centre
  and at a point outside it, in the shape's user space;
- `hit`: for each `pointer-events` value in `POINTER_EVENTS` set on the
  shape, the id of `document.elementFromPoint()` at the shape's centre
  (`svg-N` is the case's `<svg>`, `s-N` the shape, `p-N` a marker's path);
- `path_hit`: for the marker cases, the same with `pointer-events` set on
  the referencing path instead (the shape keeps its default); null
  otherwise.

The default `pointer-events` of SVG shapes is `visiblePainted`. The
`svg-paint-*` fixtures record painted pixels only, not hit testing or
`isPointInFill`. The capture runs twice and the two runs must match.
"""

from __future__ import annotations

import argparse
import base64
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402
from capture_collapsed_borders_oracle import read_png  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/svg-has-fill-v1/chromium-linux.json"

POINTER_EVENTS = ["visiblePainted", "visibleFill", "painted", "fill", "visible", "all"]

RECT = '<rect id=s-{n} class=s x="10" y="10" width="40" height="40" style="{style}"/>'

# name, style on the shape, extra markup kind
CASES = [
    ("none", "fill:none", "rect"),
    ("red", "fill:red", "rect"),
    ("url-missing", "fill:url(#missing)", "rect"),
    ("url-missing-none", "fill:url(#missing) none", "rect"),
    ("url-missing-red", "fill:url(#missing) red", "rect"),
    ("url-grad", "fill:url(#grad)", "rect"),
    ("url-grad-none", "fill:url(#grad) none", "rect"),
    ("url-not-paint-server", "fill:url(#notpaint)", "rect"),
    ("url-not-paint-server-red", "fill:url(#notpaint) red", "rect"),
    ("context-fill-outside-marker", "fill:context-fill", "rect"),
    ("context-fill-in-marker", "fill:context-fill", "marker:rgb(0,128,255)"),
    ("context-fill-in-marker-none", "fill:context-fill", "marker:none"),
    ("current-color", "fill:currentColor;color:blue", "rect"),
    ("fill-opacity-0", "fill:red;fill-opacity:0", "rect"),
    ("transparent", "fill:transparent", "rect"),
    ("zero-alpha", "fill:rgba(255,0,0,0)", "rect"),
    ("visibility-hidden", "fill:red;visibility:hidden", "rect"),
    ("opacity-0", "fill:red;opacity:0", "rect"),
]
COLUMNS = 6
CELL = 64


def case_markup(n: int, style: str, kind: str) -> tuple[str, list[float], list[float]]:
    """The case's <svg>, the shape's centre and an outside point in its user space."""
    x, y = (n % COLUMNS) * CELL, (n // COLUMNS) * CELL
    head = (f'<svg id=svg-{n} width="60" height="60" '
            f'style="position:absolute;left:{x}px;top:{y}px">')
    if kind == "rect":
        return head + RECT.format(n=n, style=style) + "</svg>", [30, 30], [5, 5]
    fill = kind.split(":", 1)[1]
    marker = (f'<defs><marker id=m-{n} markerUnits="userSpaceOnUse" markerWidth="20" '
              f'markerHeight="20" refX="10" refY="10" overflow="visible">'
              f'<rect id=s-{n} class=s x="0" y="0" width="20" height="20" style="{style}"/>'
              f'</marker></defs>')
    path = (f'<path id=p-{n} d="M30,30 L50,30" style="fill:{fill};stroke:none" '
            f'marker-start="url(#m-{n})"/>')
    return head + marker + path + "</svg>", [10, 10], [-5, -5]


def page() -> tuple[str, list]:
    defs = ('<svg width="0" height="0" style="position:absolute"><defs>'
            '<linearGradient id=grad><stop offset="0" stop-color="rgb(0,0,255)"/>'
            '<stop offset="1" stop-color="rgb(255,255,0)"/></linearGradient>'
            '<rect id=notpaint width="1" height="1"/></defs></svg>')
    parts, points = [defs], []
    for n, (_, style, kind) in enumerate(CASES):
        markup, inside, outside = case_markup(n, style, kind)
        parts.append(markup)
        points.append((inside, outside))
    html = ("<!doctype html><meta charset=utf-8><style>html, body { margin: 0; background: white }"
            "</style><body>" + "".join(parts) + "</body>")
    return html, points


MEASURE = """
((n, inside, outside, values) => {
  const s = document.getElementById('s-' + n);
  const svg = document.getElementById('svg-' + n);
  const b = svg.getBoundingClientRect();
  const cx = b.left + 30, cy = b.top + 30;
  const hit = {};
  const before = s.style.pointerEvents;
  for (const v of values) {
    s.style.pointerEvents = v;
    const e = document.elementFromPoint(cx, cy);
    hit[v] = e === null ? null : (e.id || e.tagName.toLowerCase());
  }
  s.style.pointerEvents = before;
  const p = document.getElementById('p-' + n);
  let path_hit = null;
  if (p !== null) {
    path_hit = {};
    for (const v of values) {
      p.style.pointerEvents = v;
      const e = document.elementFromPoint(cx, cy);
      path_hit[v] = e === null ? null : (e.id || e.tagName.toLowerCase());
    }
    p.style.pointerEvents = '';
  }
  return {path_hit,
    computed_fill: getComputedStyle(s).fill,
    in_fill: s.isPointInFill({x: inside[0], y: inside[1]}),
    out_fill: s.isPointInFill({x: outside[0], y: outside[1]}),
    hit, centre: [cx, cy],
  };
})
"""


def capture(chrome: Path, directory: Path) -> list:
    html, points = page()
    path = directory / "page.html"
    path.write_text(html, encoding="utf-8")
    out = []
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(path)
        data = browser.client.command("Page.captureScreenshot", {"format": "png"})["data"]
        _, _, pixel = read_png(base64.b64decode(data))
        for n in range(len(CASES)):
            inside, outside = points[n]
            record = browser.evaluate(
                f"{MEASURE}({n}, {json.dumps(inside)}, {json.dumps(outside)}, "
                f"{json.dumps(POINTER_EVENTS)})")
            cx, cy = record.pop("centre")
            record["pixel"] = list(pixel(int(cx), int(cy)))
            out.append(record)
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-svg-has-fill-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    html, points = page()
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network; one screenshot of the page; "
                  "hit tests with document.elementFromPoint at each shape's centre",
        "page": html,
        "pointer_events": POINTER_EVENTS,
        "record": "computed_fill = getComputedStyle(shape).fill; pixel = screenshot [r, g, b] at the "
                  "shape's centre; in_fill/out_fill = isPointInFill at inside/outside (user space); "
                  "hit = id of elementFromPoint at the centre per pointer-events value on the shape; "
                  "path_hit = the same with pointer-events on a marker's referencing path",
        "results": [{"case": name, "style": style, "kind": kind, "inside": points[n][0],
                     "outside": points[n][1], **r}
                    for n, ((name, style, kind), r) in enumerate(zip(CASES, first))],
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output} ({len(CASES)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
