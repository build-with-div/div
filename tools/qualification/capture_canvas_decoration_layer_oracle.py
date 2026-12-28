#!/usr/bin/env python3
"""Capture pinned Chromium 147 frames of solid-filled canvases with one CSS decoration each.

Linux, in a network namespace whose only interface is loopback:

    unshare --user --map-root-user --net bash -c "ip link set lo up && \\
        python3 tools/qualification/capture_canvas_decoration_layer_oracle.py \\
        --chrome ~/openui-oracle/chrome/linux-147.0.7727.50/chrome-linux64/chrome \\
        --profile-root DIR"

Each case is a `<canvas width=60 height=40>` (no CSS size, so 60x40 CSS px),
absolutely positioned at (CANVAS_X, CANVAS_Y) in a CELL_W x CELL_H CSS px cell
(cell origins are multiples of 4 CSS px, whole device pixels at both scales).
A script fills each canvas's whole bitmap with FILL through
`getContext('2d').fillRect` before the page loads. Each canvas has exactly
one decoration from DECORATIONS (or none), with and without `transform:
translate(0.3px, 0.7px)`. Decorations are set by class in a style sheet so
that the data: URL needs no attribute quoting.

The page is captured at device scales 1 and 1.5 (real zoom at 1.5, RFC 0010;
`element_frames`). Each frame is the canvas's whole cell, so a case and its
translated twin share a crop and the shadow and border fit. The record gives
per case and scale the canvas's `getBoundingClientRect` (after the
transform), the crop box (device px in the viewport frame) and the SHA-256 of
the crop's RGBA pixels. The capture runs twice and the two runs must match.
"""

from __future__ import annotations

import argparse
import math
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import element_frames as ef  # noqa: E402

FIXTURE = ef.ROOT / "tests/fidelity/fixtures/canvas-decoration-layer-v1"
SCALES = ["1", "1.5"]
CELL_W, CELL_H, COLUMNS = 128, 96, 6
CANVAS_X, CANVAS_Y = 24, 24
CANVAS_SIZE = (60, 40)
FILL = "#3366cc"
TRANSLATE = "translate(0.3px, 0.7px)"
IMAGE = ("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='8' height='8'%3E"
         "%3Crect width='4' height='4' fill='%23f80'/%3E%3C/svg%3E")

DECORATIONS = {
    "none": "",
    "radius": "border-radius:8px",
    "border": "border:2px solid #cc3300",
    "border-none": "border-width:4px;border-style:none;border-color:#cc3300",
    "border-hidden": "border-width:4px;border-style:hidden;border-color:#cc3300",
    "border-image": "border:6px solid;border-image:linear-gradient(#ff8800, #008844) 1",
    "box-shadow": "box-shadow:3px 4px 6px rgba(0, 0, 0, 0.5)",
    "bg-gradient": "background:linear-gradient(90deg, #ff0000, #00ff00)",
    "bg-image": f'background-image:url("{IMAGE}")',
}


def cases() -> list[tuple[str, str, bool]]:
    """(name, decoration key, translated)."""
    return [(f"{key}{'-t' if translated else ''}", key, translated)
            for key in DECORATIONS for translated in (False, True)]


def viewport() -> tuple[int, int]:
    return CELL_W * COLUMNS, CELL_H * math.ceil(len(cases()) / COLUMNS)


def cell(index: int) -> tuple[int, int]:
    return (index % COLUMNS) * CELL_W, (index // COLUMNS) * CELL_H


def page() -> str:
    sheet = ["html,body{margin:0;overflow:hidden;background:white}",
             "canvas{position:absolute;margin:0}",f".t{{transform:{TRANSLATE}}}"]
    sheet += [f".d-{key}{{{value}}}" for key, value in DECORATIONS.items() if value]
    parts = []
    for i, (_name, key, translated) in enumerate(cases()):
        left, top = cell(i)
        classes = " ".join(c for c in (f"d-{key}" if DECORATIONS[key] else "",
                                       "t" if translated else "") if c)
        attr = f' class="{classes}"' if classes else ""
        parts.append(f'<canvas id=c{i}{attr} width={CANVAS_SIZE[0]} height={CANVAS_SIZE[1]} '
                     f'style="left:{left + CANVAS_X}px;top:{top + CANVAS_Y}px"></canvas>')
    script = ("<script>for (const c of document.querySelectorAll('canvas')) {"
              f" const g = c.getContext('2d'); g.fillStyle = '{FILL}';"
              " g.fillRect(0, 0, c.width, c.height); }</script>")
    return ("<!DOCTYPE html><html><head><meta charset=utf-8><style>" + "".join(sheet)
            + "</style></head><body>" + "".join(parts) + script + "</body></html>")


RECTS = ("Array.from({length: %d}, (_, i) => { const r = document.getElementById('c' + i)"
         ".getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; })")


def capture(chrome: Path, root: ef.ProfileRoot) -> tuple[dict, dict]:
    width, height = viewport()
    path = root.page("canvas-decoration-layer.html", page())
    frames: dict[str, bytes] = {}
    records: dict[str, dict] = {}
    for scale in SCALES:
        with ef.Browser(chrome, width, height, float(scale), root.profile()) as browser:
            browser.load(path)
            rects = browser.evaluate(RECTS % len(cases()))
            shot = browser.screenshot()
        for i, ((name, _key, _t), rect) in enumerate(zip(cases(), rects)):
            left, top = cell(i)
            box = ef.device_box(left, top, left + CELL_W, top + CELL_H, float(scale))
            file = f"{name}-{scale}.png"
            frames[file] = ef.crop(shot, box)
            records.setdefault(name, {})[scale] = {
                "file": file, "rect": rect, "crop": box,
                "pixels_sha256": ef.pixels_sha256(frames[file]),
            }
    return frames, records


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ef.common_arguments(parser, FIXTURE)
    args = parser.parse_args()
    if ef.host() != "linux":
        raise SystemExit("this capture is Linux only")
    root = ef.ProfileRoot(args.profile_root)
    frames, records = ef.run_twice(lambda: capture(args.chrome, root))
    width, height = viewport()
    document = {
        "chromium": ef.CHROMIUM_VERSION,
        **ef.environment(),
        "method": "headless CDP, no input, local file only; real zoom at scale 1.5 "
                  "(--force-device-scale-factor, RFC 0010); tools/qualification/element_frames.py",
        "viewport": [width, height],
        "scales": SCALES,
        "cell": {"size": [CELL_W, CELL_H], "columns": COLUMNS, "canvas_at": [CANVAS_X, CANVAS_Y]},
        "canvas": {"width": CANVAS_SIZE[0], "height": CANVAS_SIZE[1],
                   "fill": f"getContext('2d') fillStyle {FILL}, fillRect over the whole bitmap"},
        "translate": TRANSLATE,
        "crop": "the canvas's whole cell, in device px; crop = [left, top, right, bottom] in "
                "the viewport frame",
        "page": page(),
        "cases": [{"name": name, "decoration": key, "declarations": DECORATIONS[key],
                   "transform": TRANSLATE if translated else None,
                   "cell": list(cell(i)), "frames": records[name]}
                  for i, (name, key, translated) in enumerate(cases())],
    }
    ef.write_fixture(args.output, "linux", frames, document)
    print(f"wrote {args.output} ({len(cases())} cases, {len(frames)} frames)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
