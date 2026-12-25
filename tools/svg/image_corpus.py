#!/usr/bin/env python3
"""Capture SVG files shown as images from pinned Chromium.

`lucide_corpus.py` covers icons at their own size. These cases cover what a
file adds to inline SVG: how it is scaled when it has a size, a `viewBox`,
both or neither; its own style sheets, entities and prefixes; and what a
damaged file shows. Each file is an `img` with a data URL in a slot of its
own, at device scales 1 and 2. The `background` cases show a file as the one
background layer of a box, which `background` places.

    image_corpus.py capture --chrome PATH --output-prefix \\
        tests/fidelity/fixtures/svg-image-v1/chromium-linux
    image_corpus.py check tests/fidelity/fixtures/svg-image-v1/chromium-linux
"""

from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import lucide_corpus  # noqa: E402

SLOT = 64
INSET = 4
COLUMNS = 8
XMLNS = 'xmlns="http://www.w3.org/2000/svg"'
SHAPES = ('<circle cx="8" cy="8" r="7" fill="#2563eb"/>'
          '<path d="M4 12 12 4" stroke="#f59e0b" stroke-width="3"/>')


def svg(attributes: str, content: str = SHAPES) -> str:
    return f"<svg {XMLNS} {attributes}>{content}</svg>"


def cases() -> list[dict]:
    out: list[dict] = []

    def add(case_id: str, text: str, width: float | None = None,
            height: float | None = None, offset: float = 0.0) -> None:
        out.append({"id": case_id, "kind": "img", "svg": text, "width": width,
                    "height": height, "offset": [offset, offset],
                    "src": lucide_corpus.data_url(text)})

    sized = svg('width="16" height="16"')
    boxed = svg('viewBox="0 0 16 16"')
    both = svg('width="16" height="16" viewBox="0 0 16 16"')
    add("size/own", sized)
    add("size/scaled", sized, 48, 48)
    add("size/one-axis", sized, 48, 24)
    add("size/fraction", sized, 37.5, 37.5, 0.25)
    add("size/preserve", svg('width="16" height="16" preserveAspectRatio="xMinYMin meet"'), 48, 24)
    add("box/width", boxed, 40)
    add("box/height", boxed, None, 30)
    add("box/wide", boxed, 52, 26)
    add("box/none", svg('viewBox="0 0 16 16" preserveAspectRatio="none"'), 52, 26)
    add("box/slice", svg('viewBox="0 0 16 16" preserveAspectRatio="xMaxYMax slice"'), 52, 26)
    add("box/offset", svg('viewBox="4 4 8 8"'), 40, 40)
    add("both/own", both)
    add("both/scaled", both, 44, 44, 0.5)
    add("both/ratio", svg('width="32" height="16" viewBox="0 0 16 16"'))
    add("both/height-only", svg('height="24" viewBox="0 0 16 8"'))
    add("neither", svg("", '<rect width="50%" height="50%" fill="green"/>'), 50, 25)
    add("css-size", svg('style="width:30px;height:20px" viewBox="0 0 16 16"'))
    add("percent", svg('width="100%" height="100%" viewBox="0 0 16 16"'), 40, 40)
    add("em", svg('width="2em" height="2em" font-size="20" viewBox="0 0 16 16"'))
    add("background", svg('viewBox="0 0 16 16" style="background:#fde68a"'), 40, 24)
    add("opacity", svg('viewBox="0 0 16 16" opacity="0.4"'), 40, 40)
    add("color", svg('viewBox="0 0 16 16" color="#dc2626" fill="currentColor"',
                     '<rect x="2" y="2" width="12" height="12" rx="3"/>'), 40, 40)
    sheet = ("<style>.a{fill:#16a34a;enable-background:new 0 0 16 16}"
             "/* } */ rect.a:last-child{fill:#9333ea} #b{stroke:#111;stroke-width:2}"
             "g>circle{fill:none}</style>")
    add("style/rules", svg('viewBox="0 0 16 16"', sheet + '<rect class="a" width="8" height="8"/>'
        '<g id="b"><circle cx="8" cy="8" r="5"/></g><rect class="a" x="9" y="9" width="6" height="6"/>'),
        48, 48)
    add("style/cdata", svg('viewBox="0 0 16 16"', '<defs><style type="text/css"><![CDATA['
        "path { fill: teal } @media print { path { fill: red } }]]></style></defs>"
        '<path d="M8 1 15 15H1z"/>'), 48, 48)
    add("style/attribute", svg('viewBox="0 0 16 16"',
        '<path fill="red" style="fill:#0891b2;stroke:#000;stroke-width:1.5px" d="M3 3h10v10H3z"/>'),
        48, 48)
    add("style/em", svg('viewBox="0 0 16 16" font-size="4"',
        '<rect x="1em" y="1em" width="2rem" height="1.5em" fill="navy"/>'), 48, 48)
    add("xml/entity", "<?xml version='1.0' encoding='UTF-8'?><!-- made by hand -->"
        '<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" '
        '"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd" ['
        '<!ENTITY ns "http://www.w3.org/2000/svg"><!ENTITY ink "#be123c">]>'
        '<svg xmlns="&ns;" viewBox="0 0 16 16"><path fill="&ink;" d="M8 1 15 15H1z"/></svg>', 48, 48)
    add("xml/prefix", '<s:svg xmlns:s="http://www.w3.org/2000/svg" viewBox="0 0 16 16">'
        '<s:rect width="8" height="16" fill="teal"/><rect width="16" height="16" fill="red"/></s:svg>',
        48, 48)
    add("xml/foreign", f'<svg {XMLNS} xmlns:i="urn:i" viewBox="0 0 16 16"><i:view zoom="2"/>'
        '<metadata><i:p>text</i:p></metadata><title>A</title><path i:n="a" d="M8 1 15 15H1z"/></svg>',
        48, 48)
    add("xml/no-namespace", '<svg viewBox="0 0 16 16"><rect width="16" height="16"/></svg>', 48, 48)
    add("xml/damaged", f'<svg {XMLNS} viewBox="0 0 16 16"><rect width="8" height="8" fill="teal"/>'
        '<rect x="8" y="8" width="8" height="8" fill="navy"></svg>', 48, 48)
    add("xml/undeclared-prefix", f'<svg {XMLNS} viewBox="0 0 16 16">'
        '<rect width="8" height="8" fill="teal"/><use xlink:href="#a"/></svg>', 48, 48)
    add("defs/gradient", svg('viewBox="0 0 16 16"',
        '<defs><linearGradient id="g"><stop stop-color="#2563eb"/>'
        '<stop offset="1" stop-color="#f43f5e"/></linearGradient></defs>'
        '<rect width="16" height="16" rx="4" fill="url(#g)"/>'), 48, 48)
    add("defs/clip", svg('viewBox="0 0 16 16"',
        '<clipPath id="c"><circle cx="8" cy="8" r="6"/></clipPath>'
        '<path clip-path="url(#c)" d="M0 0h16v8H0z" fill="#15803d"/>'), 48, 48)
    add("defs/mask", svg('viewBox="0 0 16 16"',
        '<mask id="m"><rect width="16" height="16" fill="#fff"/><circle cx="8" cy="8" r="4"/></mask>'
        '<rect mask="url(#m)" width="16" height="16" fill="#7c3aed"/>'), 48, 48)
    add("defs/use", f'<svg {XMLNS} xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 16 16">'
        '<defs><path id="p" d="M0 0h5v5H0z"/></defs><use xlink:href="#p" x="2" y="2" fill="teal"/>'
        '<use href="#p" x="9" y="9" fill="tomato"/></svg>', 48, 48)
    add("nested", svg('viewBox="0 0 16 16"',
        '<svg x="4" y="4" width="8" height="8" viewBox="0 0 2 2"><circle cx="1" cy="1" r="2"/></svg>'),
        48, 48)
    add("overflow", svg('width="16" height="16" viewBox="0 0 16 16"',
        '<circle cx="16" cy="8" r="8" fill="#0d9488"/>'), 48, 24)

    def background(case_id: str, text: str, width: float, height: float, layer: str) -> None:
        add(f"background/{case_id}", text, width, height)
        out[-1]["kind"] = "background"
        out[-1]["background"] = layer

    background("own", both, 48, 32, "center/auto no-repeat")
    background("contain", both, 48, 32, "center/contain no-repeat")
    background("cover", both, 48, 32, "center/cover no-repeat")
    background("size", sized, 48, 48, "left top/40px 40px no-repeat")
    background("ratio", boxed, 48, 32, "right bottom/24px 24px no-repeat")
    background("repeat", both, 48, 48, "left top/auto repeat")
    return out


def sheets() -> list[dict]:
    return [{"scale": s, "cases": cases()} for s in (1, 2)]


def layout(sheet: dict) -> None:
    for index, c in enumerate(sheet["cases"]):
        c["slot"] = [(index % COLUMNS) * SLOT, (index // COLUMNS) * SLOT, SLOT, SLOT]
        c["x"] = c["slot"][0] + INSET + c["offset"][0]
        c["y"] = c["slot"][1] + INSET + c["offset"][1]
    sheet["width"] = COLUMNS * SLOT
    sheet["height"] = -(-len(sheet["cases"]) // COLUMNS) * SLOT


def page_html(sheet: dict) -> str:
    parts = []
    for c in sheet["cases"]:
        size = "".join(f"{axis}:{c[axis]}px;" for axis in ("width", "height") if c[axis] is not None)
        if c["kind"] == "background":
            layer = c["background"]
            image = f'<p style="{size}background:url({c["src"]}) {layer}"></p>'
        else:
            image = f'<img src="{c["src"]}" style="{size}" alt="">'
        parts.append(
            f'<div style="left:{c["slot"][0]}px;top:{c["slot"][1]}px;width:{SLOT}px;height:{SLOT}px">'
            f'<div style="left:{INSET + c["offset"][0]}px;top:{INSET + c["offset"][1]}px">'
            f"{image}</div></div>")
    return ("<!doctype html><meta charset=utf-8>"
            "<style>html{overflow:hidden;background:#fff}body{margin:0}"
            "div{position:absolute}img{display:block}p{margin:0}</style>\n" + "\n".join(parts) + "\n")


if __name__ == "__main__":
    # The capture, the record and the check are the icon corpus's.
    lucide_corpus.SCHEMA = "div-svg-image-corpus-v1"
    lucide_corpus.sheets = sheets
    lucide_corpus.layout = layout
    lucide_corpus.page_html = page_html
    raise SystemExit(lucide_corpus.main())
