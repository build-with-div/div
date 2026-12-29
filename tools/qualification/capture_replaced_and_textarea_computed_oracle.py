#!/usr/bin/env python3
"""Capture computed overflow and display, and overflow clipping, of replaced elements in Chromium 147.

Linux, in a network namespace whose only interface is loopback:

    unshare --user --map-root-user --net bash -c "ip link set lo up && \\
        python3 tools/qualification/capture_replaced_and_textarea_computed_oracle.py \\
        --chrome ~/openui-oracle/chrome/linux-147.0.7727.50/chrome-linux64/chrome \\
        --profile-root DIR --full-output FULL"

Windows, with the pinned Chrome-for-Testing 147.0.7727.50 (from Git Bash):

    PYTHONUTF8=1 python tools/qualification/capture_replaced_and_textarea_computed_oracle.py \\
        --chrome PATH\\chrome.exe --profile-root DIR --full-output FULL

The browser is the one of `oracle_browser.py` (headless, CDP, scale 1, a new
profile `run-N` under the profile root for every browser, local file only;
on Windows the binary hash and the text raster pin are checked).

Elements (`ELEMENTS`): img, input type=image, canvas, video (poster), audio
with and without `controls`, iframe (srcdoc), embed (PNG), object with a PNG
`data` and object without `data` (its fallback content is shown), inline
svg, math, textarea, input type=text, select, button, meter, progress,
input type=range, and div and span as controls. Each has the author style
`width: 20px; height: 20px` (nothing else of the UA style is changed) and
content made to overflow that box in red (#f00):

- img, input type=image, video poster, object with data: a 40x40 red PNG
  (`red.png`, next to the page) with `object-fit: none`, so it overflows
  10 px on each side; canvas: `width=40 height=40`, filled red by script,
  `object-fit: none`; embed: the same PNG; iframe: `srcdoc` with a red
  40x40 block at (-10, -10) of its viewport, whose root has `overflow:
  hidden`;
- svg: `width=20 height=20` with a red rect at (-10, -10), 40x40; math: an
  `mspace` of 40x40 px with a red background; div, span and object without
  data: `position: relative` with an absolutely positioned red child
  `left: -10px; top: -10px; width: 40px; height: 40px`;
- textarea (`wrap=off`), input, select (one option), button: the text
  "WWWW" in red; audio, meter, progress, range: no red content (their own
  painting is still measured as non-white pixels).

Matrix per element: `OVERFLOWS` (not authored, visible, hidden, auto,
scroll, clip, and the x/y pairs listed) x `DISPLAYS` (not authored, none,
contents, block, inline, inline-block, flex) with `overflow-clip-margin`
not authored; and `OVERFLOWS` x `CLIP_MARGINS` (5px, content-box 3px) with
display not authored. Each case is a 120x100 CSS px cell (absolutely
positioned, `overflow: visible`, white) whose content box starts at
(30, 40) and holds one block `div` with `position: relative` (so that an
element with `display: contents` passes the same containing block to its
absolutely positioned child); the element is that block's only child, and a
hit on the block counts as `cell`.

Record per case:

- `computed`: `display`, `overflow-x`, `overflow-y`, `overflow-clip-margin`
  of the element (`getComputedStyle`);
- `rect`: the element's `getBoundingClientRect()` relative to its cell
  [x, y, width, height] (null when it has no box: all zero), and `child`,
  the same for the red child where there is one;
- `hits`: `document.elementFromPoint` at five points relative to the cell
  (`points`: 5 px outside the left, right, top and bottom edges of the
  element's box, mid-edge, and its centre; the box is the rect, or the
  20x20 box at (30, 40) when there is none), as `self`, `child` (any
  descendant), `cell` or the hit element's tag;
- `red`: the bounding box [left, top, right, bottom) relative to the cell
  and the count of the cell's pixels with r - max(g, b) > 60 (null box when
  none); `ink`: the same for pixels that are not pure white;
- `pixels_sha256`: SHA-256 of the cell's RGBA pixels.

Pixel data is one viewport screenshot per element page, repeated until two
consecutive captures match. The capture runs twice with new browsers and
the two runs must match.

The capture writes the full record to `--full-output` and the compact record
to `--output`, expands the compact record and checks that it equals the full
one. Both share a header (`elements`, `pages`, ...) and `settings`, the
ordered list of `[overflow, display, overflow-clip-margin]` of the cases
(an `overflow` pair is `[x, y]`; null is not authored). In the full record
`cases[element][i]` is an object for `settings[i]` with `overflow`,
`display`, `clip_margin`, `computed` ({display, overflow_x, overflow_y,
overflow_clip_margin}), `rect`, `child`, `points`, `hits`, `red` ({box,
count}), `ink` ({box, count}) and `pixels_sha256`. In the compact record
`rows[element][i]` is the list of those values for `settings[i]` in the
order of `fields`: display, overflow_x, overflow_y, overflow_clip_margin,
rect, child, points, hits, red box, red count, ink box, ink count,
pixels_sha256.
"""

from __future__ import annotations

import argparse
from io import BytesIO
from pathlib import Path
import sys

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import oracle_browser as ob  # noqa: E402

FIXTURE = ob.ROOT / "tests/fidelity/fixtures/replaced-and-textarea-computed-v1"
CELL_W, CELL_H, ORIGIN = 120, 100, (30, 40)
SIZE = "width:20px;height:20px"
RED_CHILD = ('<div class=red-child style="position:absolute;left:-10px;top:-10px;width:40px;'
             'height:40px;background:#f00"></div>')
RED_SPAN_CHILD = ('<span class=red-child style="position:absolute;left:-10px;top:-10px;'
                  'width:40px;height:40px;background:#f00"></span>')
FIT = "object-fit:none"
SRCDOC = ("<!DOCTYPE html><html style='overflow:hidden'><body style='margin:0'><div style='position:absolute;left:-10px;"
          "top:-10px;width:40px;height:40px;background:#f00'></div></body>")

# key -> (opening tag with attributes, extra author style, inner HTML, closing tag)
ELEMENTS = {
    "img": ('<img src="red.png" alt="">', FIT, "", ""),
    "input-image": ('<input type=image src="red.png" alt="">', FIT, "", ""),
    "canvas": ('<canvas width=40 height=40 class=paint></canvas>', FIT, "", ""),
    "video": ('<video poster="red.png">', FIT, "", "</video>"),
    "audio": ("<audio>", "", "", "</audio>"),
    "audio-controls": ("<audio controls>", "", "", "</audio>"),
    "iframe": ("<iframe srcdoc=\"" + SRCDOC + "\">", "", "", "</iframe>"),
    "embed": ('<embed src="red.png" type="image/png">', "", "", ""),
    "object-data": ('<object data="red.png" type="image/png">', FIT, "", "</object>"),
    "object-empty": ("<object>", "position:relative", RED_CHILD, "</object>"),
    "svg": ('<svg width=20 height=20>', "",
            '<rect x=-10 y=-10 width=40 height=40 fill="#f00"/>', "</svg>"),
    "math": ("<math>", "", '<mspace width="40px" height="40px" style="background:#f00"/>',
             "</math>"),
    "textarea": ("<textarea wrap=off>", "color:#f00", "WWWW", "</textarea>"),
    "input": ('<input value="WWWW">', "color:#f00", "", ""),
    "select": ("<select>", "color:#f00", "<option>WWWW</option>", "</select>"),
    "button": ("<button>", "color:#f00", "WWWW", "</button>"),
    "meter": ("<meter value=0.5>", "", "", "</meter>"),
    "progress": ("<progress value=0.5>", "", "", "</progress>"),
    "input-range": ("<input type=range>", "", "", ""),
    "div": ("<div>", "position:relative", RED_CHILD, "</div>"),
    "span": ("<span>", "position:relative", RED_SPAN_CHILD, "</span>"),
}
OVERFLOWS = [None, "visible", "hidden", "auto", "scroll", "clip",
             ("visible", "hidden"), ("hidden", "visible"), ("visible", "clip"),
             ("clip", "visible"), ("clip", "hidden"), ("hidden", "clip"), ("clip", "auto"),
             ("scroll", "visible")]
DISPLAYS = [None, "none", "contents", "block", "inline", "inline-block", "flex"]
CLIP_MARGINS = ["5px", "content-box 3px"]
COLUMNS = len(OVERFLOWS)
VIEWPORT = (CELL_W * COLUMNS, CELL_H * (len(DISPLAYS) + len(CLIP_MARGINS)))


def overflow_css(overflow) -> str:
    if overflow is None:
        return ""
    if isinstance(overflow, tuple):
        return f"overflow-x:{overflow[0]};overflow-y:{overflow[1]};"
    return f"overflow:{overflow};"


def overflow_key(overflow):
    return list(overflow) if isinstance(overflow, tuple) else overflow


def cases() -> list[dict]:
    """Cases of one element, in cell order (row = display or clip margin, column = overflow)."""
    out = []
    for display in DISPLAYS:
        for overflow in OVERFLOWS:
            out.append({"overflow": overflow, "display": display, "clip_margin": None})
    for margin in CLIP_MARGINS:
        for overflow in OVERFLOWS:
            out.append({"overflow": overflow, "display": None, "clip_margin": margin})
    return out


def style(key: str, c: dict) -> str:
    extra = ELEMENTS[key][1]
    return (f"{SIZE};{extra + ';' if extra else ''}{overflow_css(c['overflow'])}"
            f"{'display:' + c['display'] + ';' if c['display'] else ''}"
            f"{'overflow-clip-margin:' + c['clip_margin'] + ';' if c['clip_margin'] else ''}")


def element_html(key: str, c: dict, index: int) -> str:
    opening, _extra, inner, closing = ELEMENTS[key]
    name_end = opening.index(" ") if " " in opening else opening.index(">")
    opening = (opening[:name_end] + f' id=e{index} style="{style(key, c)}"' + opening[name_end:])
    if opening.endswith("></canvas>"):
        return opening
    return opening + inner + closing


READ = """
(() => {
  const out = [];
  for (let i = 0; ; i++) {
    const cell = document.getElementById('c' + i);
    if (!cell) break;
    const e = document.getElementById('e' + i);
    const base = cell.getBoundingClientRect();
    const rel = r => [r.x - base.x, r.y - base.y, r.width, r.height];
    const r = e.getBoundingClientRect();
    const has = r.width || r.height || r.x || r.y;
    const box = has ? rel(r) : [%d, %d, 20, 20];
    const child = e.querySelector('.red-child');
    const s = getComputedStyle(e);
    const pts = [[box[0] - 5, box[1] + box[3] / 2], [box[0] + box[2] + 5, box[1] + box[3] / 2],
                 [box[0] + box[2] / 2, box[1] - 5], [box[0] + box[2] / 2, box[1] + box[3] + 5],
                 [box[0] + box[2] / 2, box[1] + box[3] / 2]];
    const hits = pts.map(([x, y]) => {
      const h = document.elementFromPoint(base.x + x, base.y + y);
      if (h === e) return 'self';
      if (h && e.contains(h)) return 'child';
      if (h === cell || h === e.parentElement) return 'cell';
      return h ? h.localName : null;
    });
    out.push({computed: {display: s.display, overflow_x: s.overflowX, overflow_y: s.overflowY,
                         overflow_clip_margin: s.overflowClipMargin},
              rect: has ? rel(r) : null,
              child: child ? rel(child.getBoundingClientRect()) : null,
              points: pts, hits});
  }
  return out;
})()
""" % ORIGIN


def page(key: str) -> str:
    cells = []
    for i, c in enumerate(cases()):
        left, top = (i % COLUMNS) * CELL_W, (i // COLUMNS) * CELL_H
        cells.append(f'<div class=cell id=c{i} style="left:{left}px;top:{top}px">'
                     f'<div class=anchor>{element_html(key, c, i)}</div></div>')
    return ("<!DOCTYPE html><html><head><meta charset=utf-8><style>"
            "html,body{margin:0;overflow:hidden;background:white}"
            f".cell{{position:absolute;width:{CELL_W - ORIGIN[0]}px;"
            f"height:{CELL_H - ORIGIN[1]}px;padding:{ORIGIN[1]}px 0 0 {ORIGIN[0]}px;"
            "overflow:visible;font:13px/1 sans-serif}.anchor{position:relative}"
            "</style></head><body>" + "".join(cells) +
            "<script>for (const c of document.querySelectorAll('canvas.paint')) {"
            "const g = c.getContext('2d'); g.fillStyle = '#f00'; g.fillRect(0, 0, 40, 40); }"
            "</script></body></html>")


def red_png() -> bytes:
    out = BytesIO()
    Image.new("RGBA", (40, 40), (255, 0, 0, 255)).save(out, format="PNG")
    return out.getvalue()


def pixel_facts(image: Image.Image, i: int) -> dict:
    left, top = (i % COLUMNS) * CELL_W, (i // COLUMNS) * CELL_H
    cell = image.crop((left, top, left + CELL_W, top + CELL_H)).convert("RGBA")
    data = cell.tobytes()
    red, ink = [None, 0], [None, 0]
    for index in range(CELL_W * CELL_H):
        r, g, b, _a = data[4 * index:4 * index + 4]
        x, y = index % CELL_W, index // CELL_W
        for facts, hit in ((red, r - max(g, b) > 60), (ink, (r, g, b) != (255, 255, 255))):
            if hit:
                facts[1] += 1
                box = facts[0]
                facts[0] = ([x, y, x + 1, y + 1] if box is None else
                            [min(box[0], x), min(box[1], y), max(box[2], x + 1),
                             max(box[3], y + 1)])
    return {"red": {"box": red[0], "count": red[1]}, "ink": {"box": ink[0], "count": ink[1]},
            "pixels_sha256": ob.sha256(data)}


FIELDS = ["display", "overflow_x", "overflow_y", "overflow_clip_margin", "rect", "child",
          "points", "hits", "red_box", "red_count", "ink_box", "ink_count", "pixels_sha256"]


def capture(chrome: Path, root: ob.ProfileRoot) -> dict:
    root.page("red.png", red_png())
    records = {}
    with ob.Browser(chrome, *VIEWPORT, 1.0, root.profile()) as browser:
        for key in ELEMENTS:
            browser.load(root.page(f"replaced-{key}.html", page(key)))
            browser.evaluate("new Promise(r => setTimeout(r, 300))", await_promise=True)
            reads = browser.evaluate(READ)
            with Image.open(BytesIO(browser.screenshot())) as shot:
                shot.load()
                rows = []
                for i, (c, read) in enumerate(zip(cases(), reads)):
                    rows.append({"overflow": overflow_key(c["overflow"]), "display": c["display"],
                                 "clip_margin": c["clip_margin"], **read, **pixel_facts(shot, i)})
            records[key] = rows
    return records


def settings() -> list[list]:
    return [[overflow_key(c["overflow"]), c["display"], c["clip_margin"]] for c in cases()]


def compact(full: dict) -> dict:
    rows = {}
    for key, cases_ in full["cases"].items():
        out = []
        for setting, c in zip(full["settings"], cases_):
            if [c["overflow"], c["display"], c["clip_margin"]] != setting:
                raise RuntimeError(f"case order differs: {key}")
            flat = {**c["computed"], **{k: c[k] for k in ("rect", "child", "points", "hits")},
                    "red_box": c["red"]["box"], "red_count": c["red"]["count"],
                    "ink_box": c["ink"]["box"], "ink_count": c["ink"]["count"],
                    "pixels_sha256": c["pixels_sha256"]}
            out.append([flat[f] for f in FIELDS])
        rows[key] = out
    return {**{k: v for k, v in full.items() if k != "cases"}, "fields": FIELDS, "rows": rows}


def expand(small: dict) -> dict:
    cases_ = {}
    for key, rows in small["rows"].items():
        out = []
        for (overflow, display, margin), row in zip(small["settings"], rows):
            v = dict(zip(small["fields"], row))
            out.append({"overflow": overflow, "display": display, "clip_margin": margin,
                        "computed": {k: v[k] for k in ("display", "overflow_x", "overflow_y",
                                                       "overflow_clip_margin")},
                        "rect": v["rect"], "child": v["child"], "points": v["points"],
                        "hits": v["hits"],
                        "red": {"box": v["red_box"], "count": v["red_count"]},
                        "ink": {"box": v["ink_box"], "count": v["ink_count"]},
                        "pixels_sha256": v["pixels_sha256"]})
        cases_[key] = out
    return {**{k: v for k, v in small.items() if k not in ("fields", "rows")}, "cases": cases_}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ob.common_arguments(parser, FIXTURE)
    args = parser.parse_args()
    root = ob.ProfileRoot(args.profile_root)
    records = ob.run_twice(lambda: capture(args.chrome, root))
    full = ob.round_trip({
        "chromium": ob.CHROMIUM_VERSION,
        **ob.environment(),
        "method": "headless CDP, local file only, scale 1; tools/qualification/oracle_browser.py",
        "viewport": list(VIEWPORT),
        "cell": {"size": [CELL_W, CELL_H], "content_origin": list(ORIGIN),
                 "columns": COLUMNS},
        "author_size": SIZE,
        "elements": {key: {"markup": element_html(key, {"overflow": None, "display": None,
                                                        "clip_margin": None}, 0),
                           "style": style(key, {"overflow": None, "display": None,
                                                "clip_margin": None})}
                     for key in ELEMENTS},
        "red_png_sha256": ob.sha256(red_png()),
        "pages": {key: page(key) for key in ELEMENTS},
        "settings": settings(),
        "cases": records,
    })
    small = ob.round_trip(compact(full))
    if expand(small) != full:
        raise RuntimeError("the compact record does not expand to the full record")
    name = f"chromium-{ob.host()}.json"
    full_size = ob.write_json(args.full_output / name, full)
    size = ob.write_json(args.output / name, small)
    print(f"{ob.host()}: {len(ELEMENTS)} elements x {len(cases())} cases = "
          f"{len(ELEMENTS) * len(cases())}; the compact record expands to the full record; "
          f"compact {size} bytes, full {full_size} bytes")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
