#!/usr/bin/env python3
"""Capture pinned Windows Chromium 147's Latin glyph advances at 1x and 1.25x, by smoothing.

Run it on Windows with the pinned Chrome-for-Testing 147.0.7727.50:

    python tools/qualification/capture_glyph_advances_raster_oracle.py --platform windows \
        --chrome PATH\\chrome.exe --profile-root DIR

It drives the browser headless through CDP at 800x400 CSS px, with no
input, loading only a local file. Every browser is started with
`--force-device-scale-factor` at its scale, 1 included (`SCALES`), and the
CDP override fixes only the viewport size, never the device scale
(`oracle_browsers.WindowsBrowser(forced_scale=True)`). Each run starts
Chrome with a new profile folder under `--profile-root`, which is kept.

For each family in `FAMILIES` (`null` = no `font-family`, the default
font), each size in `SIZES` and each `-webkit-font-smoothing` value in
`SMOOTHING` (`auto`, the default, which is LCD text on Windows, and
`antialiased`, grayscale where honoured), the page has:

- `#sN`: the sample "Hamburgefonstiv The quick brown fox" in one span, in a
  32 px high block (a whole number of device pixels at both scales), on
  white, black text; its `getBoundingClientRect()` width, and a screenshot
  crop of its device-pixel box: the SHA-256 of the crop's RGB bytes, the
  count of non-white pixels and the count of pixels whose red, green and
  blue differ (colour fringes, which LCD text has and grayscale text does
  not);
- `#gN`: every printable ASCII glyph (U+0020 to U+007E) in its own span;
  each span's `getBoundingClientRect()` width.

For each family, size and scale, `measureText(glyph).width` of a canvas 2D
context with the same font (canvas text has no smoothing property) and the
sample's `measureText` width. `CSS.getPlatformFontsForNode` is recorded for
each sample. The fixture records the Windows build (`ver`). Each scale's
capture runs twice and the two runs must match.
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import math
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import oracle_browsers as ob  # noqa: E402

NAME = "glyph-advances-raster-v1"
WIDTH, HEIGHT = 800, 400
SCALES = (1.0, 1.25)
FAMILIES = (None, "Arial")
SIZES = ("13px", "16px", "18.72px")
SMOOTHING = ("auto", "antialiased")
SAMPLE = "Hamburgefonstiv The quick brown fox"
GLYPHS = [chr(c) for c in range(0x20, 0x7F)]


def cases() -> list[dict]:
    return [{"family": f, "size": s, "smoothing": m} for f in FAMILIES for s in SIZES for m in SMOOTHING]


def font_style(case: dict) -> str:
    style = f"font-size:{case['size']}"
    if case["family"]:
        style += f";font-family:{case['family']}"
    return style


def page() -> str:
    samples, glyphs = [], []
    for i, case in enumerate(cases()):
        style = f"{font_style(case)};-webkit-font-smoothing:{case['smoothing']}"
        samples.append(f'<div style="{style};height:32px"><span id=s{i}>{SAMPLE}</span></div>')
        spans = "".join(f"<span>{'&nbsp;' if g == ' ' else html_escape(g)}</span>" for g in GLYPHS)
        glyphs.append(f'<div id=g{i} style="{style}">{spans}</div>')
    return ("<!doctype html><meta charset=utf-8><style>html, body { margin: 0; background: white; "
            "color: black } div { white-space: nowrap; line-height: normal }</style><body>"
            + "".join(samples) + "".join(glyphs) + "<canvas id=cv width=10 height=10></canvas>"
            "<script>window.measure = (n, glyphs, sample, fonts) => {"
            " const rect = e => { const r = e.getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; };"
            " const out = {spans: [], canvas: []};"
            " for (let i = 0; i < n; i++) {"
            "  const s = document.getElementById('s' + i), g = document.getElementById('g' + i);"
            "  const cs = getComputedStyle(s);"
            "  out.spans.push({sample: rect(s), glyphs: [...g.children].map(c => c.getBoundingClientRect().width),"
            "   computed: {font_family: cs.fontFamily, font_size: cs.fontSize,"
            "   smoothing: cs.webkitFontSmoothing}}); }"
            " const ctx = document.getElementById('cv').getContext('2d');"
            " for (const f of fonts) { ctx.font = f; out.canvas.push({font: ctx.font,"
            "  glyphs: glyphs.map(c => ctx.measureText(c).width), sample: ctx.measureText(sample).width}); }"
            " return out; };</script></body>")


def html_escape(text: str) -> str:
    return text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def canvas_fonts() -> list[str]:
    out = []
    for family in FAMILIES:
        for size in SIZES:
            out.append(f"{size} {family}" if family else f"{size} \"Times New Roman\"")
    return out


def crop_facts(png: bytes, box: list[float], scale: float) -> dict:
    from PIL import Image

    image = Image.open(io.BytesIO(png)).convert("RGB")
    x, y, w, h = box
    region = (math.floor(x * scale), math.floor(y * scale), math.ceil((x + w) * scale),
              math.ceil((y + h) * scale))
    crop = image.crop(region)
    raw = crop.tobytes()
    data = [tuple(raw[i:i + 3]) for i in range(0, len(raw), 3)]
    return {"device_box": list(region), "sha256": hashlib.sha256(raw).hexdigest(),
            "ink": sum(1 for p in data if p != (255, 255, 255)),
            "coloured": sum(1 for r, g, b in data if not (r == g == b))}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ob.add_arguments(parser, NAME, ("windows",))
    args = parser.parse_args()
    html = page()
    n = len(cases())

    by_scale = {}
    version = None
    for scale in SCALES:
        def measure(browser, scale=scale):
            data = browser.evaluate(
                f"measure({n}, {json.dumps(GLYPHS)}, {json.dumps(SAMPLE)}, {json.dumps(canvas_fonts())})")
            png = browser.screenshot()
            for i, span in enumerate(data["spans"]):
                span["raster"] = crop_facts(png, span["sample"], scale)
                span["fonts"] = browser.platform_fonts(f"#s{i}")
            return data
        result = ob.run_twice(args, html, WIDTH, HEIGHT, measure, scale=scale, forced_scale=True)
        version = result["version"]
        by_scale[f"{scale:g}"] = result["data"]

    results = []
    for scale, data in by_scale.items():
        for case, span in zip(cases(), data["spans"]):
            results.append({"scale": float(scale), **case, **span})
    canvas = []
    for scale, data in by_scale.items():
        fonts = [(f, s) for f in FAMILIES for s in SIZES]
        for (family, size), entry in zip(fonts, data["canvas"]):
            canvas.append({"scale": float(scale), "family": family, "size": size, **entry})
    document = {
        **ob.platform_fields(args, version),
        "method": f"headless CDP, {WIDTH}x{HEIGHT} CSS px viewport, --force-device-scale-factor at "
                  "each scale (1 included), CDP override with deviceScaleFactor 0; no input, local "
                  "file only; screenshot Page.captureScreenshot fromSurface, repeated until two match",
        "page": html,
        "glyphs": GLYPHS,
        "sample": SAMPLE,
        "record": "results: per scale, family (null = default), size and smoothing: sample = "
                  "#sN getBoundingClientRect [x, y, w, h] in CSS px; glyphs = width of each single-"
                  "glyph span, in `glyphs` order; computed = getComputedStyle; raster = crop of the "
                  "sample's device-pixel box (floor/ceil of rect x scale): sha256 of RGB bytes, ink = "
                  "non-white pixels, coloured = pixels with r, g, b not all equal; fonts = "
                  "CSS.getPlatformFontsForNode. canvas: per scale, family and size, ctx.font read "
                  "back, measureText width of each glyph and of the sample; the default family is "
                  "set as \"Times New Roman\" there",
        "results": results,
        "canvas": canvas,
    }
    output = ob.output_path(args, NAME)
    ob.write_fixture(output, document)
    print(f"wrote {output} ({len(results)} DOM cases x {len(GLYPHS)} glyphs, {len(canvas)} canvas cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
