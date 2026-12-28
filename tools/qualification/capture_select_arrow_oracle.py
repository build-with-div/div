#!/usr/bin/env python3
"""Capture pinned Chromium 147 frames of closed drop-down selects and their arrows.

Linux, in a network namespace whose only interface is loopback:

    unshare --user --map-root-user --net bash -c "ip link set lo up && \\
        python3 tools/qualification/capture_select_arrow_oracle.py \\
        --chrome ~/openui-oracle/chrome/linux-147.0.7727.50/chrome-linux64/chrome \\
        --profile-root DIR"

Windows, with the pinned Chrome-for-Testing 147.0.7727.50:

    python tools/qualification/capture_select_arrow_oracle.py --chrome PATH\\chrome.exe \\
        --profile-root DIR

The page holds one `<select><option></option></select>` per case (an empty
option, so no text is painted), absolutely positioned with `margin: 0` in a
grid of 160x48 CSS px cells, at cell x 8 plus the case's left offset and cell
y 12. Cell origins are multiples of 4 CSS px, so they fall on whole device
pixels at every scale. The cases vary the width (fractional right edges),
the left offset, the height, `border-right-width` (which also makes the
border author-styled), widths too small for the arrow, `color`, `opacity`,
`color-scheme: dark`, `direction: rtl`, a whole author border and an author
background. Nothing is focused or hovered.

The page is captured at device scales 1, 1.25, 1.5 and 2 (real zoom above
1, RFC 0010; `element_frames`). Each frame is cropped to the select's
`getBoundingClientRect` grown by MARGIN CSS px on every side and rounded
outward to device pixels. The record gives, per case and scale, the frame's
file, the rect (CSS px), the crop box (device px, in the viewport frame) and
the SHA-256 of the crop's RGBA pixels, which compares across platforms where
the PNG encoders differ. The capture runs twice and the two runs must match.
"""

from __future__ import annotations

import argparse
import math
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import element_frames as ef  # noqa: E402

FIXTURE = ef.ROOT / "tests/fidelity/fixtures/select-arrow-v1"
SCALES = ["1", "1.25", "1.5", "2"]
CELL_W, CELL_H, COLUMNS = 160, 48, 5
CELL_X, CELL_Y = 8, 12
MARGIN = 8


def cases() -> list[tuple[str, str, float]]:
    """(name, declarations, left offset in CSS px)."""
    out: list[tuple[str, str, float]] = []

    def add(name: str, style: str, dx: float = 0.0) -> None:
        out.append((name, style, dx))

    for width in ("100", "100.3", "100.5", "100.7"):
        for dx in (0.0, 0.3, 0.5):
            add(f"w{width}-x{dx:g}", f"width:{width}px", dx)
    for height in (19, 20, 24, 25):
        for width in ("100", "100.5"):
            add(f"h{height}-w{width}", f"width:{width}px;height:{height}px")
    add("h19-x0.5", "width:100px;height:19px", 0.5)
    add("h25-x0.3", "width:100px;height:25px", 0.3)
    for border in ("0", "1", "2.5", "3"):
        add(f"brw{border}-w100", f"width:100px;border-right-width:{border}px")
        add(f"brw{border}-w100.5", f"width:100.5px;border-right-width:{border}px")
        add(f"brw{border}-h25", f"width:100px;height:25px;border-right-width:{border}px")
    add("brw2.5-x0.3", "width:100px;border-right-width:2.5px", 0.3)
    add("brw2.5-x0.5", "width:100px;border-right-width:2.5px", 0.5)
    add("border-w100", "width:100px;border:1px solid #767676")
    add("border-w100.5", "width:100.5px;border:1px solid #767676")
    add("bg-white-w100", "width:100px;background-color:white")
    add("bg-white-w100.5", "width:100.5px;background-color:white")
    add("bg-white-x0.5", "width:100px;background-color:white", 0.5)
    for width in (10, 4):
        add(f"w{width}", f"width:{width}px")
        add(f"w{width}-h19", f"width:{width}px;height:19px")
        add(f"w{width}-x0.5", f"width:{width}px", 0.5)
    add("auto", "")
    variants = {"red": "color:red", "opacity": "opacity:0.5", "dark": "color-scheme:dark",
                "rtl": "direction:rtl"}
    for key, declaration in variants.items():
        add(f"{key}-w100", f"width:100px;{declaration}")
        add(f"{key}-w100.5", f"width:100.5px;{declaration}")
        add(f"{key}-h24", f"width:100px;height:24px;{declaration}")
    add("red-brw3", "width:100px;border-right-width:3px;color:red")
    add("opacity-dark", "width:100px;opacity:0.5;color-scheme:dark")
    add("dark-w10", "width:10px;color-scheme:dark")
    add("rtl-x0.3", "width:100px;direction:rtl", 0.3)
    add("rtl-brw3", "width:100px;border-right-width:3px;direction:rtl")
    add("rtl-blw3", "width:100px;border-left-width:3px;direction:rtl")
    add("rtl-w10", "width:10px;direction:rtl")
    add("rtl-w4", "width:4px;direction:rtl")
    add("rtl-dark", "width:100px;direction:rtl;color-scheme:dark")
    names = [name for name, _, _ in out]
    if len(set(names)) != len(names):
        raise SystemExit("case names repeat")
    return out


def viewport() -> tuple[int, int]:
    return CELL_W * COLUMNS, CELL_H * math.ceil(len(cases()) / COLUMNS)


def position(index: int, dx: float) -> tuple[float, int]:
    return (round((index % COLUMNS) * CELL_W + CELL_X + dx, 3),
            (index // COLUMNS) * CELL_H + CELL_Y)


def page() -> str:
    parts = []
    for i, (_name, style, dx) in enumerate(cases()):
        left, top = position(i, dx)
        parts.append(f'<select id=c{i} style="position:absolute;left:{left:g}px;top:{top}px;'
                     f'margin:0;{style}"><option></option></select>')
    return ("<!DOCTYPE html><html><head><meta charset=utf-8><style>"
            "html,body{margin:0;overflow:hidden;background:white}"
            "</style></head><body>" + "".join(parts) + "</body></html>")


RECTS = ("Array.from({length: %d}, (_, i) => { const r = document.getElementById('c' + i)"
         ".getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; })")


def capture(chrome: Path, root: ef.ProfileRoot) -> tuple[dict, dict]:
    width, height = viewport()
    path = root.page("select-arrow.html", page())
    frames: dict[str, bytes] = {}
    records: dict[str, dict] = {}
    for scale in SCALES:
        with ef.Browser(chrome, width, height, float(scale), root.profile()) as browser:
            browser.load(path)
            rects = browser.evaluate(RECTS % len(cases()))
            shot = browser.screenshot()
        for (name, _style, _dx), (x, y, w, h) in zip(cases(), rects):
            box = ef.device_box(x - MARGIN, y - MARGIN, x + w + MARGIN, y + h + MARGIN,
                                float(scale))
            file = f"{name}-{scale}.png"
            frames[file] = ef.crop(shot, box)
            records.setdefault(name, {})[scale] = {
                "file": file, "rect": [x, y, w, h], "crop": box,
                "pixels_sha256": ef.pixels_sha256(frames[file]),
            }
    return frames, records


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ef.common_arguments(parser, FIXTURE)
    args = parser.parse_args()
    root = ef.ProfileRoot(args.profile_root)
    frames, records = ef.run_twice(lambda: capture(args.chrome, root))
    width, height = viewport()
    document = {
        "chromium": ef.CHROMIUM_VERSION,
        **ef.environment(),
        "method": "headless CDP, no input, local file only; real zoom above scale 1 "
                  "(--force-device-scale-factor, RFC 0010); tools/qualification/element_frames.py",
        "viewport": [width, height],
        "scales": SCALES,
        "cell": {"size": [CELL_W, CELL_H], "columns": COLUMNS, "select_at": [CELL_X, CELL_Y]},
        "crop": f"getBoundingClientRect grown by {MARGIN} CSS px on each side, rounded "
                "outward to device px; crop = [left, top, right, bottom] in the viewport frame",
        "markup": "<select id=cN style=\"position:absolute;left:..px;top:..px;margin:0;"
                  "DECLARATIONS\"><option></option></select>",
        "page": page(),
        "cases": [{"name": name, "declarations": style, "left_offset": dx,
                   "left": position(i, dx)[0], "top": position(i, dx)[1],
                   "frames": records[name]}
                  for i, (name, style, dx) in enumerate(cases())],
    }
    ef.write_fixture(args.output, ef.host(), frames, document)
    print(f"wrote {args.output} ({len(cases())} cases, {len(frames)} frames, {ef.host()})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
