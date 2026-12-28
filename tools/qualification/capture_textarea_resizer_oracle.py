#!/usr/bin/env python3
"""Capture pinned Chromium 147 frames of resizer corners on textareas and divs.

Linux, in a network namespace whose only interface is loopback:

    unshare --user --map-root-user --net bash -c "ip link set lo up && \\
        python3 tools/qualification/capture_textarea_resizer_oracle.py \\
        --chrome ~/openui-oracle/chrome/linux-147.0.7727.50/chrome-linux64/chrome \\
        --profile-root DIR"

Windows, with the pinned Chrome-for-Testing 147.0.7727.50:

    python tools/qualification/capture_textarea_resizer_oracle.py --chrome PATH\\chrome.exe \\
        --profile-root DIR

Frames: one element per case, empty, absolutely positioned in a 64x64 CSS px
cell with `right: 8px; bottom: 8px`, so every element's border box ends at
cell (56, 56); cell origins are multiples of 4 CSS px. A case is a tag
(`textarea`, or `div` with `border: 1px solid #999; background: #eee`) x
`resize` (none, both, horizontal, vertical, block, inline) x `overflow`
(visible, hidden, auto, scroll, clip) x size (`width` and `height` both 0,
10, 20 or 40 px, content box; the textarea keeps its UA padding and border).
Scale 1 has all 240 cases. Scale 2 (real zoom, RFC 0010) has the subset of
SCALE2_OVERFLOWS x SCALE2_SIZES, every tag and resize value. Each frame is
the 40x40 CSS px square whose bottom-right corner is the border box's
bottom-right corner, in device px (40x40 at 1x, 80x80 at 2x). The record
gives per case and scale the rect (`getBoundingClientRect`), `clientWidth`
and `clientHeight`, the crop box (device px in the viewport frame) and the
SHA-256 of the crop's RGBA pixels.

Drags, at scale 1 only, each on a new element at left 20, top 20 (size 40):
CDP `Input.dispatchMouseEvent` moves to PRESS_INSET px inside the border
box's bottom-right corner (or the case's own point), presses the left
button, moves in DRAG_STEPS equal steps by DRAG, and releases. The record is
the rect and the inline `style` before and after, two frames after the
release.

Nothing else is focused or hovered. The capture runs twice and the two runs
must match.
"""

from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import element_frames as ef  # noqa: E402

FIXTURE = ef.ROOT / "tests/fidelity/fixtures/textarea-resizer-v1"
TAGS = ["textarea", "div"]
RESIZES = ["none", "both", "horizontal", "vertical", "block", "inline"]
OVERFLOWS = ["visible", "hidden", "auto", "scroll", "clip"]
SIZES = [0, 10, 20, 40]
SCALE2_OVERFLOWS = ["visible", "hidden", "scroll"]
SCALE2_SIZES = [10, 40]
CELL, COLUMNS, INSET, CORNER = 64, 16, 8, 40
DIV_STYLE = "border:1px solid #999;background:#eee"
PRESS_INSET = 2
DRAG = (30, 20)
DRAG_STEPS = 5

# (name, tag, declarations, press point relative to the border box's bottom-right
# corner, or None for PRESS_INSET inside it)
DRAGS = [
    ("textarea-both", "textarea", "resize:both", None),
    ("textarea-none", "textarea", "resize:none", None),
    ("textarea-horizontal", "textarea", "resize:horizontal", None),
    ("textarea-vertical", "textarea", "resize:vertical", None),
    ("textarea-block", "textarea", "resize:block", None),
    ("textarea-inline", "textarea", "resize:inline", None),
    ("textarea-both-hidden", "textarea", "resize:both;overflow:hidden", None),
    ("textarea-both-off-corner", "textarea", "resize:both", (-20, -20)),
    ("div-both-visible", "div", "resize:both;overflow:visible", None),
    ("div-both-hidden", "div", "resize:both;overflow:hidden", None),
    ("div-both-auto", "div", "resize:both;overflow:auto", None),
    ("div-both-scroll", "div", "resize:both;overflow:scroll", None),
    ("div-both-clip", "div", "resize:both;overflow:clip", None),
    ("div-vertical-scroll", "div", "resize:vertical;overflow:scroll", None),
    ("div-inline-auto", "div", "resize:inline;overflow:auto", None),
]
DRAG_VIEWPORT = (400, 300)


def cases(scale: str) -> list[tuple[str, str, str, str, int]]:
    """(name, tag, resize, overflow, size)."""
    out = []
    for tag in TAGS:
        for resize in RESIZES:
            for overflow in OVERFLOWS:
                for size in SIZES:
                    if scale != "1" and (overflow not in SCALE2_OVERFLOWS
                                         or size not in SCALE2_SIZES):
                        continue
                    out.append((f"{tag}-{resize}-{overflow}-{size}", tag, resize, overflow, size))
    return out


def style(tag: str, resize: str, overflow: str, size: int) -> str:
    base = (f"position:absolute;right:{INSET}px;bottom:{INSET}px;margin:0;"
            f"width:{size}px;height:{size}px;resize:{resize};overflow:{overflow}")
    return base + (";" + DIV_STYLE if tag == "div" else "")


def viewport(scale: str) -> tuple[int, int]:
    return CELL * COLUMNS, CELL * math.ceil(len(cases(scale)) / COLUMNS)


def page(scale: str) -> str:
    parts = []
    for i, (_name, tag, resize, overflow, size) in enumerate(cases(scale)):
        left, top = (i % COLUMNS) * CELL, (i // COLUMNS) * CELL
        parts.append(f'<div style="position:absolute;left:{left}px;top:{top}px;width:{CELL}px;'
                     f'height:{CELL}px"><{tag} id=c{i} style="{style(tag, resize, overflow, size)}">'
                     f'</{tag}></div>')
    return ("<!DOCTYPE html><html><head><meta charset=utf-8><style>"
            "html,body{margin:0;overflow:hidden;background:white}"
            "</style></head><body>" + "".join(parts) + "</body></html>")


DRAG_PAGE = ("<!DOCTYPE html><html><head><meta charset=utf-8><style>"
             "html,body{margin:0;overflow:hidden;background:white}"
             "</style></head><body><script>" + ef.SETTLE + """
const read = () => { const t = document.getElementById('t'); const r = t.getBoundingClientRect();
  return {rect: [r.x, r.y, r.width, r.height], style: t.getAttribute('style')}; };
window.setup = (tag, declarations) => {
  document.body.querySelectorAll('#t').forEach(e => e.remove());
  const t = document.createElement(tag);
  t.id = 't';
  t.setAttribute('style', 'position:absolute;left:20px;top:20px;margin:0;width:40px;height:40px;'
                 + (tag === 'div' ? '""" + DIV_STYLE + """;' : '') + declarations);
  document.body.appendChild(t);
  return settle().then(read);
};
window.after = () => settle().then(read);
</script></body></html>""")

READ = ("Array.from({length: %d}, (_, i) => { const e = document.getElementById('c' + i);"
        " const r = e.getBoundingClientRect();"
        " return [[r.x, r.y, r.width, r.height], e.clientWidth, e.clientHeight]; })")


def mouse(browser: ef.Browser, kind: str, x: float, y: float, buttons: int) -> None:
    params = {"type": kind, "x": x, "y": y, "buttons": buttons,
              "button": "left" if kind != "mouseMoved" or buttons else "none"}
    if kind in ("mousePressed", "mouseReleased"):
        params["clickCount"] = 1
    browser.command("Input.dispatchMouseEvent", params)


def drags(chrome: Path, root: ef.ProfileRoot) -> list[dict]:
    path = root.page("textarea-resizer-drag.html", DRAG_PAGE)
    out = []
    with ef.Browser(chrome, *DRAG_VIEWPORT, 1.0, root.profile()) as browser:
        browser.load(path)
        for name, tag, declarations, point in DRAGS:
            before = browser.evaluate(f"setup({json.dumps(tag)}, {json.dumps(declarations)})",
                                      await_promise=True)
            x, y, w, h = before["rect"]
            dx, dy = point if point is not None else (-PRESS_INSET, -PRESS_INSET)
            px, py = x + w + dx, y + h + dy
            mouse(browser, "mouseMoved", px, py, 0)
            mouse(browser, "mousePressed", px, py, 1)
            for step in range(1, DRAG_STEPS + 1):
                mouse(browser, "mouseMoved", px + DRAG[0] * step / DRAG_STEPS,
                      py + DRAG[1] * step / DRAG_STEPS, 1)
            mouse(browser, "mouseReleased", px + DRAG[0], py + DRAG[1], 0)
            mouse(browser, "mouseMoved", 390, 290, 0)
            after = browser.evaluate("after()", await_promise=True)
            out.append({"name": name, "tag": tag, "declarations": declarations,
                        "press": [px, py], "release": [px + DRAG[0], py + DRAG[1]],
                        "before": before, "after": after})
    return out


def capture(chrome: Path, root: ef.ProfileRoot) -> tuple[dict, dict]:
    frames: dict[str, bytes] = {}
    records: dict[str, dict] = {}
    for scale in ("1", "2"):
        width, height = viewport(scale)
        path = root.page(f"textarea-resizer-{scale}.html", page(scale))
        with ef.Browser(chrome, width, height, float(scale), root.profile()) as browser:
            browser.load(path)
            reads = browser.evaluate(READ % len(cases(scale)))
            shot = browser.screenshot()
        for (name, *_rest), ((x, y, w, h), client_w, client_h) in zip(cases(scale), reads):
            right, bottom = x + w, y + h
            box = ef.device_box(right - CORNER, bottom - CORNER, right, bottom, float(scale))
            file = f"{name}-{scale}.png"
            frames[file] = ef.crop(shot, box)
            records.setdefault(name, {})[scale] = {
                "file": file, "rect": [x, y, w, h], "client": [client_w, client_h],
                "crop": box, "pixels_sha256": ef.pixels_sha256(frames[file]),
            }
    return frames, {"frames": records, "drags": drags(chrome, root)}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ef.common_arguments(parser, FIXTURE)
    args = parser.parse_args()
    root = ef.ProfileRoot(args.profile_root)
    frames, records = ef.run_twice(lambda: capture(args.chrome, root))
    document = {
        "chromium": ef.CHROMIUM_VERSION,
        **ef.environment(),
        "method": "headless CDP, local file only; real zoom at scale 2 "
                  "(--force-device-scale-factor, RFC 0010); tools/qualification/element_frames.py",
        "viewports": {scale: list(viewport(scale)) for scale in ("1", "2")},
        "cell": {"size": CELL, "columns": COLUMNS,
                 "element": f"position:absolute;right:{INSET}px;bottom:{INSET}px in the cell"},
        "crop": f"the {CORNER}x{CORNER} CSS px square ending at the border box's bottom-right "
                "corner, rounded outward to device px; crop = [left, top, right, bottom] in "
                "the viewport frame",
        "div_style": DIV_STYLE,
        "pages": {scale: page(scale) for scale in ("1", "2")},
        "cases": [{"name": name, "tag": tag, "resize": resize, "overflow": overflow,
                   "size": size, "style": style(tag, resize, overflow, size),
                   "frames": records["frames"][name]}
                  for name, tag, resize, overflow, size in cases("1")],
        "drag_method": f"scale 1, viewport {DRAG_VIEWPORT[0]}x{DRAG_VIEWPORT[1]}; element at "
                       "left 20 top 20, width and height 40; CDP Input.dispatchMouseEvent: move "
                       f"to press, press left, {DRAG_STEPS} moves with the button down to press + "
                       f"{list(DRAG)}, release there, move away to (390, 290); read after two "
                       "frames",
        "drag_page": DRAG_PAGE,
        "drags": records["drags"],
    }
    ef.write_fixture(args.output, ef.host(), frames, document)
    print(f"wrote {args.output} ({len(cases('1'))} cases at 1x, {len(cases('2'))} at 2x, "
          f"{len(frames)} frames, {len(DRAGS)} drags, {ef.host()})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
