#!/usr/bin/env python3
"""Record what pinned Chromium 147 prints: pages, their sizes and pictures.

Every case is a style sheet and a tree for the body. A tree is a list: the tag,
the `style` attribute or all attributes, then its children; a child that is a
string is text. The script prints the page with the DevTools protocol's `Page.printToPDF` and reads
the PDF back (`print_pdf_reader.py`). All text is in Ahem, whose letters are
squares, so that each page is a list of filled rectangles, `[x, y, width,
height, color]` in painting order; `text` is what the letters say, by line and
then by place. The native test `crates/divui/tests/print_oracle.rs` paints the
rectangles and compares every pixel with Div's page at 96 pixels per inch.

    python3 tools/qualification/capture_print_oracle.py --chrome <pinned chrome>
"""
from __future__ import annotations

import argparse
import base64
import importlib.util
import json
import os
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fidelity/fixtures/print-v1"
BASE = Path(__file__).with_name("capture_document_root_oracle.py")
sys.path.insert(0, str(Path(__file__).parent))

COLORS = ["#c00000", "#00a000", "#0000d0", "#c0a000", "#a000c0", "#00a0c0", "#804020", "#205080"]
RESET = "html, body { margin: 0 } body { font: 20px/1 Ahem; color: #101010 }\n"
SMALL = "@page { size: 320px 200px; margin: 20px }\n"

CASES: dict[str, dict] = {}


def add(name: str, css: str, *body, **options) -> None:
    if name in CASES:
        raise SystemExit(f"duplicate case {name}")
    CASES[name] = {"css": css, "body": list(body), "options": options}


def box(index: int, height: int | str = 50, more: str = "", *children, tag: str = "div") -> list:
    size = f"height: {height}px; " if isinstance(height, int) else height
    return [tag, f"background: {COLORS[index % len(COLORS)]}; {size}{more}", *children]


def lines(*words: str, style: str = "") -> list:
    return ["div", style, *(part for word in words for part in (word, ["br", ""]))]


# Boxes that are cut, and breaks between them.
add("empty", "")
add("one-box", SMALL, box(0))
add("boxes", SMALL, *(box(index, 70) for index in range(6)))
add("cut-box", SMALL, box(0, 400), box(1, 30))
add("cut-box-with-edges", SMALL,
    box(0, 300, "border: 10px solid #101010; padding: 5px; margin: 15px"), box(1, 30))
add("cloned-edges", SMALL,
    box(0, 300, "border: 10px solid #101010; padding: 5px; box-decoration-break: clone"), box(1, 30))
add("margins-at-breaks", SMALL,
    box(0, 100, "margin-bottom: 40px"), box(1, 60, "margin: 30px 0"), box(2, 60, "margin-top: 90px"),
    box(3, 50))
for value in ("page", "always", "left", "right", "recto", "verso", "column", "avoid", "avoid-page",
              "avoid-column"):
    add(f"break-before-{value}", SMALL, box(0), box(1, 40), box(2, 50, f"break-before: {value}"),
        box(3, 60, f"break-before: {value}"), box(4))
    add(f"break-after-{value}", SMALL, box(0), box(1, 40, f"break-after: {value}"),
        box(2, 50, f"break-after: {value}"), box(3, 60), box(4))
for side in ("before", "after"):
    for value in ("always", "left", "right", "avoid", "auto"):
        add(f"page-break-{side}-{value}", SMALL, box(0),
            box(1, 40, f"page-break-{side}: {value}"), box(2, 80), box(3))
for value in ("auto", "avoid", "avoid-page", "avoid-column"):
    add(f"break-inside-{value}", SMALL, box(0, 100),
        ["div", f"break-inside: {value}", box(1, 40), box(2, 40)], box(3, 20))
add("page-break-inside-avoid", SMALL, box(0, 100),
    ["div", "page-break-inside: avoid", box(1, 40), box(2, 40)], box(3, 20))
add("break-inside-too-tall", SMALL, box(0, 100),
    ["div", "break-inside: avoid", box(1, 100), box(2, 100)], box(3, 20))
add("break-at-the-start", SMALL, box(0, 50, "break-before: page"), box(1))
add("break-at-the-end", SMALL, box(0), box(1, 50, "break-after: page"))
add("break-in-first-child", SMALL, box(0),
    ["div", "padding-top: 10px", box(1, 30, "break-before: page")], box(2))
add("break-in-last-child", SMALL, box(0),
    ["div", "", box(1, 30, "break-after: page")], box(2))
add("two-breaks-meet", SMALL, box(0, 50, "break-after: page"), box(1, 50, "break-before: page"))
add("sides-meet", SMALL, box(0, 50, "break-after: left"), box(1, 50, "break-before: right"))
add("right-first", SMALL, box(0, 50, "break-before: left"), box(1))

# Lines.
FIVE = ("one", "two", "three", "four", "five")
add("lines", SMALL, lines(*FIVE, *FIVE, *FIVE))
for orphans, widows in ((1, 1), (2, 2), (3, 1), (1, 3), (4, 4)):
    add(f"orphans-{orphans}-widows-{widows}", SMALL, box(0, 100),
        lines(*FIVE, style=f"orphans: {orphans}; widows: {widows}"), lines("last"))
add("wrapped-text", SMALL, ["p", "margin: 20px 0"] + ["some words that go over the edge of the area " * 6],
    ["p", "margin: 20px 0", "and a second one after it"])
add("line-taller-than-page", SMALL, lines("a", style="font-size: 180px"), lines("b"))

# Boxes that can't be cut, and other layouts in pages.
add("scroller", SMALL, box(0, 100), box(1, 100, "overflow: auto; scrollbar-width: none", box(2, 300)), box(3))
add("tall-scroller", SMALL, box(0, 100), box(1, 250, "overflow: auto; scrollbar-width: none", box(2, 300)), box(3))
add("hidden-overflow", SMALL, box(0, 100), box(1, 100, "overflow: hidden", box(2, 300)), box(3))
add("inline-block", SMALL, box(0, 120), box(1, 60, "display: inline-block; width: 40px"), box(3))
add("floats", SMALL, box(0, 100), box(1, 100, "float: left; width: 50px"),
    box(2, 40, "float: right; width: 60px"), box(3, 100, "margin: 0 70px 0 60px"), box(4, 30, "clear: both"))
add("flex-row", SMALL, box(0, 100),
    ["div", "display: flex; gap: 10px", box(1, 100, "width: 50px"), box(2, 40, "width: 60px")], box(3, 30))
add("flex-column", SMALL,
    ["div", "display: flex; flex-direction: column; gap: 10px", *(box(index, 50) for index in range(6))])
add("grid", SMALL,
    ["div", "display: grid; grid-template-columns: 1fr 1fr; gap: 10px",
     *(box(index, 50) for index in range(8))])
add("columns-in-pages", SMALL,
    ["div", "columns: 2; column-gap: 20px", *(box(index, 60) for index in range(8))], box(1, 30))
add("absolute", SMALL,
    ["div", "position: relative; height: 300px",
     box(0, 60, "position: absolute; top: 130px; left: 10px; width: 50px"),
     box(1, 30, "position: absolute; bottom: 0; right: 0; width: 40px")], box(2, 20))
add("absolute-to-the-page", SMALL, box(3, 300),
    box(0, 30, "position: absolute; bottom: 0; right: 0; width: 40px"),
    box(1, 30, "position: absolute; top: 10px; left: 0; width: 40px"))
add("fixed", SMALL, box(3, 400), box(0, 20, "position: fixed; top: 0; right: 0; width: 40px"),
    box(1, 20, "position: fixed; bottom: 5px; left: 0; width: 40px"))
add("relative", SMALL, *(box(index, 60, "position: relative; left: 10px; top: 5px; width: 100px") for index in range(5)))
add("z-order", SMALL, box(0, 200, "position: relative; z-index: 2; width: 100px"),
    box(1, 100, "position: relative; z-index: 1; margin-top: -50px"))


def row(cells: str, height: int, more: str = "") -> list:
    return ["tr", more, *(box(int(cell), height, "padding: 0; width: 60px", tag="td") for cell in cells)]


TABLE = "border-collapse: separate; border-spacing: 0"
add("table", SMALL, ["table", TABLE, ["tbody", "", *(row("01", 50) for _ in range(5))]], box(3, 20))
add("table-header", SMALL,
    ["table", TABLE, ["thead", "", row("23", 20)], ["tbody", "", *(row("01", 50) for _ in range(6))]],
    box(3, 20))
add("table-footer", SMALL,
    ["table", TABLE, ["tfoot", "", row("45", 20)], ["thead", "", row("23", 20)],
     ["tbody", "", *(row("01", 50) for _ in range(6))]], box(3, 20))
add("table-row-break", SMALL,
    ["table", TABLE, ["thead", "", row("23", 20)],
     ["tbody", "", row("01", 30), row("45", 30, "break-before: page"), row("01", 30)]])
add("table-spacing", SMALL,
    ["table", "border-collapse: separate; border-spacing: 5px", ["tbody", "", *(row("01", 50) for _ in range(5))]])

# The size of the page.
for index, size in enumerate((
    "auto", "portrait", "landscape", "a5", "A4", "a3", "b5", "b4", "jis-b5", "jis-b4", "letter", "legal",
    "ledger", "a5 landscape", "landscape a5", "ledger portrait", "4in", "4in 3in", "100mm 120mm", "10cm 12cm",
    "300pt 20pc", "400Q 480Q", "0", "-4in", "50%", "20em", "a5 4in", "portrait landscape", "letter letter",
    "320px 200px !important; size: 500px", "10rem", "calc(3in + 1in) 3in", "50vw 50vh",
    "20em; font-size: 30px", "0 4in", "4IN 3In", "Landscape A5",
)):
    add(f"size-{index}", f"@page {{ size: {size}; margin: 0 }}")
    add(f"size-{index}-on-landscape", f"@page {{ size: {size}; margin: 0 }}", landscape=True)
add("margins-from-options", "@page { size: 320px 200px }", box(0, "height: 100vh; "),
    margins=[0.5, 0.25, 0.75, 1])
add("margins-half-from-options", "@page { size: 320px 200px; margin-left: 10px }",
    box(0, "height: 100vh; "), margins=[0.5, 0.25, 0.75, 1])
add("options-landscape", "", box(0, 700), box(1, 100), landscape=True, margins=[0, 0, 0, 0])

# Which rules are for which page.
TALL = [box(0, 900)]
for name, css in {
    "first": "@page :first { margin-top: 60px }",
    "first-less": "@page :first { margin-top: 0 }",
    "first-narrow": "@page :first { margin-left: 60px }",
    "left": "@page :left { margin-left: 60px }",
    "right": "@page :right { margin-left: 60px }",
    "sides": "@page :left { margin: 20px 50px 20px 10px } @page :right { margin: 20px 10px 20px 50px }",
    "side-heights": "@page :left { margin-top: 60px }",
    "first-wins": "@page :first { margin-left: 60px } @page :right { margin-left: 40px } @page { margin-left: 10px }",
    "later-wins": "@page { margin-left: 60px } @page { margin-left: 40px }",
    "important": "@page { margin-left: 60px !important } @page :first { margin-left: 40px }",
    "list": "@page :first, :left { margin-left: 60px }",
    "both": "@page :first:right { margin-left: 60px } @page :first:left { margin-left: 40px }",
    "invalid": "@page :first, :third { margin-left: 60px }",
    "print": "@media print { @page { margin-left: 60px } }",
    "screen": "@media screen { @page { margin-left: 60px } }",
    "narrow-paper": "@media (max-width: 400px) { @page { margin-left: 60px } }",
    "layers": "@layer a, b; @layer b { @page { margin-left: 60px } } @layer a { @page { margin-left: 40px } }",
    "supports": "@supports (display: grid) { @page { margin-left: 60px } }",
    "units": "@page { margin: 1em 0.5in 15pt 5% }",
    "font-units": "@page { font-size: 30px; margin: 1em 20px }",
    "percent": "@page { margin: 10% }",
    "auto": "@page { margin: auto }",
    "one-side": "@page { margin-top: auto; margin-left: 50px }",
    "vars": ":root { --m: 60px } @page { margin-left: var(--m) }",
    "calc": "@page { margin-left: calc(10px + 1em) }",
    "size-first": "@page :first { size: 400px 320px }",
    "first-more-everywhere": "@page :first { margin: 0 }",
    "blank": "@page :blank { margin-left: 60px }",
    "names": "@page a, b { margin-left: 60px } body { page: a }",
    "name-list-with-all": "@page a, :first { margin-left: 60px } body { page: a }",
    "name-and-two": "@page a:first:right { margin-left: 60px } body { page: a }",
    "name-and-space": "@page a :first { margin-left: 60px } body { page: a }",
    "name-case": "@page A { margin-left: 60px } body { page: a }",
    "name-auto": "@page auto { margin-left: 60px }",
    "name-over-first": "@page a { margin-left: 60px } @page :first { margin-left: 40px } body { page: a }",
    "name-side-over-name": "@page a:right { margin-left: 60px } @page a { margin-left: 40px } body { page: a }",
    "pseudo-case": "@page :FIRST { margin-left: 60px }",
    "unknown-descriptor": "@page { zoom: 2; foo: bar; margin-left: 60px }",
    "nested-rule": "@page { div { color: red } margin-left: 60px }",
    "after-a-margin-box": "@page { font: 10px/1 Ahem; @top-left { content: 'a' } margin-left: 60px }",
    "width": "@page { width: 104px; height: 120px }",
    "width-only": "@page { width: 104px }",
    "border-box": "@page { width: 104px; height: 120px; padding: 10px; box-sizing: border-box }",
    "logical": "@page { margin-inline-start: 60px; margin-block: 30px }",
    "negative": "@page { margin-left: -20px }",
    "too-large": "@page { margin: 200px }",
}.items():
    add(f"rules-{name}", SMALL + css, *TALL)

COVER = SMALL + "@page :first { margin: 0 } .cover { height: 100vh; break-after: page }"
add("cover", COVER, box(0, "", "", tag="div.cover"), box(1, 200), box(2, 50))
add("cover-of-another-size", SMALL + "@page :first { size: 400px 320px } .cover { height: 100vh; break-after: page }",
    box(0, "", "", tag="div.cover"), box(1, 200), box(2, 50))
add("breaks-and-sides", SMALL + "@page :left { margin: 40px 60px 20px 20px }",
    *(box(index, 60, "break-after: page") for index in range(5)))

# Named pages.
NAMED = SMALL + "@page wide { size: 400px 200px } @page tall { size: 200px 320px; margin: 10px }"
add("named", NAMED, box(0), box(1, 50, "page: wide"), box(2, 50, "page: tall"), box(3))
add("named-first", NAMED, box(1, 50, "page: wide"), box(3))
add("named-same", NAMED, box(1, 50, "page: wide"), box(2, 50, "page: wide"), box(3))
add("named-nested", NAMED, ["div", "page: wide", box(0), box(1, 50, "page: tall"), box(2)], box(3))
add("named-first-child", NAMED, box(0), ["div", "", box(1, 50, "page: wide"), box(2)])
add("named-unknown", NAMED, box(0), box(1, 50, "page: other"), box(3))
add("named-auto", NAMED, ["div", "page: wide", box(0), box(1, 50, "page: auto")], box(3))
add("named-long", NAMED, box(0), box(1, 400, "page: tall"), box(2))
add("named-body", NAMED + "body { page: wide }", box(0), box(1, 200))
add("named-inline", NAMED, box(0), ["span", "page: wide", "abc"], box(3))
add("named-float", NAMED, box(0), box(1, 50, "page: wide; float: left; width: 50px"), box(3))
add("named-flex-item", NAMED, box(0), ["div", "display: flex", box(1, 50, "page: wide; width: 50px")], box(3))
add("named-and-first", NAMED + "@page wide:first { margin: 50px }", box(1, 200, "page: wide"), box(3))

# The page box and the document's background.
add("page-box", SMALL + "@page { background: #00a0c0; border: 5px solid #804020; padding: 10px }",
    box(0, 200))
add("page-border-one-side", SMALL + "@page { border-bottom: 5px solid #804020 }", box(0, 200))
add("body-background", SMALL + "body { background: #c0a000 }", box(0, 50, "width: 50%"))
add("html-background", SMALL + "html { background: #c0a000 }", box(0, 170, "width: 50%"))
add("both-backgrounds", SMALL + "@page { background: #00a0c0 } html { background: #c0a000 }",
    box(0, 50, "width: 50%"))
add("html-border", SMALL + "html { border: 5px solid #804020; padding: 10px }", box(0, 200))

# The document on paper: media queries and units.
add("media-print", SMALL + "@media print { .a { display: none } } @media screen { .b { display: none } }",
    ["div.a", "", box(0)], ["div.b", "", box(1)])
add("media-size", SMALL + """
div { height: 10px }
@media (width: 320px) { .a { background: #c00000 } } @media (width: 280px) { .b { background: #00a000 } }
@media (width: 816px) { .c { background: #0000d0 } } @media (height: 200px) { .d { background: #c0a000 } }
@media (height: 1056px) { .e { background: #a000c0 } } @media (orientation: landscape) { .f { background: #00a0c0 } }
@media (width: 739px) { .g { background: #804020 } }""", *([f"div.{name}", ""] for name in "abcdefg"))
for query in ("min-width: 739px", "min-width: 740px", "min-width: 741px", "min-width: 741.3px",
              "min-width: 741.4px", "min-width: 742px", "min-width: 816px", "min-height: 979px",
              "min-height: 981px", "min-height: 981.4px", "min-height: 982px", "orientation: landscape",
              "min-resolution: 1dppx",
              "color", "update: none", "overflow-block: paged"):
    for name, css in {"": SMALL, "-default-page": ""}.items():
        add(f"media-{query.replace(' ', '')}{name}", css + f"@media ({query}) {{ div {{ background: #c00000 }} }}",
            ["div", "height: 10px"])
    add(f"media-{query.replace(' ', '')}-landscape", f"@media ({query}) {{ div {{ background: #c00000 }} }}",
        ["div", "height: 10px"], landscape=True, margins=[1, 1, 1, 1])
add("viewport-units", SMALL, box(0, "width: 50vw; height: 50vh; "), box(1, "width: 100vw; height: 100vh; "))
add("viewport-units-first", NAMED + "body { page: tall }", box(0, "width: 50vw; height: 50vh; "),
    ["div", "page: wide", box(1, "width: 50vw; height: 50vh; ")])
add("percent-height", SMALL + "html, body { height: 100% }", box(0, "height: 50%; "), box(1, "height: 100%; "))
add("sections", SMALL, *(box(index, "height: 100vh; ") for index in range(3)))
add("rtl", SMALL + "@page :left { margin-left: 60px } html { direction: rtl }", *TALL)
add("rtl-recto", SMALL + "html { direction: rtl }", box(0), box(1, 50, "break-before: recto"),
    box(2, 50, "break-before: left"))
add("vertical", SMALL + "html { writing-mode: vertical-rl }",
    *(["div", f"background: {COLORS[index]}; width: 100px; height: 50px"] for index in range(5)))
for index, (css, wide) in enumerate((
    ("", "width: 350px"), ("", "width: 420px"), ("", "width: 560px"), ("", "width: 1120px"),
    ("body { overflow-x: hidden }", "width: 350px"), (".outer { overflow: hidden }", "width: 350px"),
    ("", "width: 100px; margin-left: 250px"), ("", "width: 100px; margin-left: -100px"),
    ("", "width: 350px; position: absolute"), ("", "width: 350px; position: absolute; left: -100px"),
    ("", "width: 350px; position: fixed"), ("", "width: 100px; position: relative; left: 250px"),
    ("", "width: 100px; transform: translateX(250px)"), ("", "width: 350px; float: left"),
    ("html { direction: rtl }", "width: 350px"), ("body { margin: 0 10px }", "width: 340px"),
    ("html { padding: 0 10px }", "width: 340px"), ("@page { margin: 30px 40px }", "width: 300px"),
    ("", "width: 125vw"), ("", "width: 125%"),
)):
    add(f"wide-{index}", SMALL + css, ["div.outer", "", box(0, 60, wide)], box(1, 210))
add("wide-and-tall", SMALL, box(0, "height: 100vh; ", "width: 350px"), box(1, 60),
    box(2, "height: 50vh; ", "width: 50vw"))
add("wide-with-page-box", SMALL + "@page { border: 4px solid #804020; @top-left { content: 'ab'; font: 10px/1 Ahem } }",
    box(0, 50, "width: 340px"), box(1, 210))
add("wide-on-a-later-page", SMALL, box(0, 350), box(1, 70, "width: 350px"), box(2, 100))
add("wide-on-a-named-page", SMALL + "@page wide { size: 440px 200px }", box(0, 70, "width: 350px"),
    box(1, 70, "page: wide"), box(2, 210, "page: wide; width: 350px"))
add("narrow-named-page", SMALL + "@page thin { size: 240px 200px }", box(0, 70),
    box(1, 70, "page: thin; width: 250px"), box(2, 210))

# Margin boxes.
# Documents as they are made: boxes in boxes, tables, columns of boxes.
def text(count: int, style: str = "") -> list:
    return ["div", style, *(part for index in range(count) for part in (FIVE[index % 5], ["br", ""]))]


CARD = "border: 2px solid #101010; padding: 8px; margin: 10px 0; "
IMAGE = "display: inline-block; width: 60px; height: 70px; background: #00a0c0"
add("doc-forced-then-margin", SMALL, box(0), box(1, 40, "break-before: page; margin-top: 30px"),
    box(2, 40, "margin-top: 20px"), ["div", "margin-top: 25px", box(3, 60, "break-before: page; margin-top: 10px")])
add("doc-cards", SMALL, *(["div", CARD, box(index, 20), text(2)] for index in range(6)))
add("doc-cards-whole", SMALL, *(["div", CARD + "break-inside: avoid", box(index, 20), text(2)] for index in range(6)))
add("doc-cards-in-cards", SMALL, *(["div", CARD, ["div", CARD, box(index, 30), box(index + 1, 40)], text(3)]
                               for index in range(4)))
add("doc-cards-in-whole-cards", SMALL, *(["div", CARD + "break-inside: avoid", ["div", CARD, box(index, 30), text(1)],
                                      box(index + 1, 20)] for index in range(4)))
add("doc-heads", SMALL, *(part for index in range(5) for part in (
    ["div", "break-after: avoid; background: #c0a000", "head"], text(3, "margin-bottom: 12px"))))
add("doc-heads-in-sections", SMALL, *(["section", "margin: 14px 0; border-left: 4px solid #0000d0; padding-left: 6px",
                                    ["h2", "font: 20px/1 Ahem; margin: 0 0 6px; break-after: avoid", "head"], text(3)]
                                   for _ in range(5)))
add("doc-list", SMALL, ["ul", "margin: 0; padding: 0 0 0 30px; list-style: none",
                    *(["li", "margin: 7px 0; border-bottom: 1px solid #101010", word, ["br", ""], "ab"]
                      for word in FIVE + FIVE)])
add("doc-flex-rows", SMALL, *(["div", "display: flex; gap: 10px; margin-bottom: 10px",
                           ["div", "flex: 1; border: 1px solid #101010", text(1 + index % 3)],
                           ["div", "flex: 2; background: #00a0c0", text(2)]] for index in range(6)))
add("doc-flex-row-long", SMALL, box(0, 30), ["div", "display: flex; gap: 10px; border: 3px solid #101010",
    ["div", "flex: 1; background: #00a0c0", text(9)], ["div", "flex: 1; background: #c0a000", text(4)]], box(1, 20))
add("doc-flex-row-long-start", SMALL, box(0, 30), ["div", "display: flex; align-items: flex-start",
    ["div", "flex: 1; background: #00a0c0", text(9)], ["div", "flex: 1; background: #c0a000", text(4)]], box(1, 20))
add("doc-flex-row-center", SMALL, box(0, 30), ["div", "display: flex; align-items: center",
    ["div", "flex: 1; background: #00a0c0", text(5)], ["div", "flex: 1; background: #c0a000", text(2)]], box(1, 20))
add("doc-flex-column", SMALL, ["div", "display: flex; flex-direction: column; gap: 10px",
    *(["div", "border: 1px solid #101010", text(2)] for _ in range(6))], box(1, 20))
add("doc-flex-column-grow", SMALL, ["div", "display: flex; flex-direction: column; min-height: 100vh",
    box(0, 40), ["div", "flex: 1; background: #00a0c0", text(3)], box(1, 20)], box(2, 40))
add("doc-flex-column-between", SMALL, ["div", "display: flex; flex-direction: column; height: 100vh; "
    "justify-content: space-between; break-after: page", box(0, 40), box(1, 20)], box(2, 40))
add("doc-flex-wrap", SMALL, ["div", "display: flex; flex-wrap: wrap; gap: 10px",
    *(box(index, 70, "width: 80px") for index in range(8))], box(1, 20))
add("doc-grid", SMALL, ["div", "display: grid; grid-template-columns: 1fr 1fr 1fr; gap: 10px",
    *(box(index, 70) for index in range(8))], box(1, 20))
add("doc-grid-text", SMALL, ["div", "display: grid; grid-template-columns: 1fr 1fr; gap: 10px",
    *(["div", f"background: {COLORS[index]}", text(1 + index % 4)] for index in range(8))], box(1, 20))
add("doc-grid-long-item", SMALL, box(0, 40), ["div", "display: grid; grid-template-columns: 1fr 1fr; gap: 10px",
    ["div", "background: #c0a000", text(9)], ["div", "background: #00a0c0", text(2)],
    ["div", "background: #00a000", text(2)], ["div", "background: #804020", text(2)]], box(1, 20))
add("doc-grid-row-span", SMALL, ["div", "display: grid; grid-template-columns: 1fr 1fr; gap: 10px",
    ["div", "background: #c0a000; grid-row: span 3", text(2)], *(box(index, 70) for index in range(3))], box(1, 20))
add("doc-inline-blocks", SMALL, ["div", "", *(["span", IMAGE] for _ in range(14))], box(1, 20))
add("doc-inline-blocks-in-text", SMALL, text(3), ["div", "", "ab", ["span", IMAGE + "; height: 90px"], "ab"], text(4))
add("doc-tables-collapsed", SMALL, ["table", "border-collapse: collapse; width: 100%", ["thead", "",
    ["tr", "", ["th", "font-weight: 400; border: 2px solid #101010; padding: 4px; background: #c0a000", "ab"],
     ["th", "font-weight: 400; border: 2px solid #101010; padding: 4px", "ab"]]], ["tbody", "",
    *(["tr", "", ["td", "border: 2px solid #101010; padding: 4px", "ab"],
       ["td", "border: 2px solid #101010; padding: 4px; background: #00a0c0", "abcd"]] for _ in range(12))]], box(1, 20))
add("doc-table-lines", SMALL, ["table", "border-collapse: collapse; width: 100%", ["thead", "",
    ["tr", "", ["th", "font-weight: 400; padding: 3px; border-bottom: 2px solid #c00000", "ab"],
     ["th", "font-weight: 400; padding: 3px; border-bottom: 2px solid #c00000", "ab"]]], ["tbody", "",
    *(["tr", "", ["td", "padding: 3px; border-bottom: 1px solid #101010", "ab"],
       ["td", "padding: 3px; border-bottom: 1px solid #101010", "abcd"]] for _ in range(12))]], box(1, 20))
add("doc-table-after-text", SMALL, text(5), ["table", TABLE + "; width: 100%", ["thead", "", row("23", 20)],
    ["tbody", "", *(row("01", 40) for _ in range(6))]], text(2))
add("doc-table-start-of-body-does-not-fit", SMALL, box(5, 130), ["table", TABLE + "; width: 100%",
    ["thead", "", row("23", 20)], ["tbody", "", *(row("01", 40) for _ in range(4))]], text(2))
add("doc-table-tall-cell", SMALL, ["table", TABLE + "; width: 100%", ["thead", "", row("23", 20)], ["tbody", "",
    ["tr", "", ["td", "padding: 5px; background: #00a0c0; vertical-align: top", text(12)],
     ["td", "padding: 5px; background: #c0a000; vertical-align: top", "ab"]], row("01", 40)]], text(2))
add("doc-table-middle-cell", SMALL, box(5, 60), ["table", TABLE + "; width: 100%", ["tbody", "",
    ["tr", "", ["td", "padding: 5px; background: #00a0c0", text(8)], ["td", "padding: 5px; background: #c0a000", "ab"]],
    row("01", 40)]], text(2))
add("doc-table-row-span", SMALL, box(5, 60), ["table", TABLE + "; width: 100%", ["tbody", "",
    ["tr", "", ["td", {"rowspan": "3", "style": "padding: 0; background: #00a0c0; vertical-align: top"}, "ab"],
     ["td", "padding: 0; height: 50px; background: #c0a000", "ab"]],
    ["tr", "", ["td", "padding: 0; height: 50px; background: #00a000", "ab"]],
    ["tr", "", ["td", "padding: 0; height: 50px; background: #c00000", "ab"]], row("01", 40)]], text(2))
add("doc-table-bodies", SMALL, ["table", TABLE + "; width: 100%", *(["tbody", "break-inside: avoid", row("01", 30),
    row("23", 30), row("45", 30)] for _ in range(4))])
add("doc-table-caption", SMALL, ["table", TABLE + "; width: 100%", ["caption", "", "abc"], ["thead", "", row("23", 20)],
    ["tbody", "", *(row("01", 40) for _ in range(6))]], text(2))
add("doc-table-in-a-card", SMALL, box(5, 40), ["div", CARD, ["table", TABLE + "; width: 100%", ["thead", "", row("23", 20)],
    ["tbody", "", *(row("01", 40) for _ in range(6))]], text(2)], box(1, 20))
add("doc-positioned-in-a-card", SMALL, box(5, 90), ["div", CARD + "position: relative; height: 150px", text(4),
    box(0, 20, "position: absolute; bottom: 5px; right: 5px; width: 20px"),
    box(1, 20, "position: absolute; top: 5px; right: 5px; width: 20px")], box(2, 20))
add("doc-positioned-in-a-growing-card", SMALL, box(5, 90), ["div", CARD + "position: relative", text(6),
    ["div", "break-inside: avoid", text(4)],
    box(0, 20, "position: absolute; bottom: 5px; right: 5px; width: 20px"),
    box(1, 20, "position: absolute; top: 5px; right: 5px; width: 20px")], box(2, 20))
add("doc-relative-boxes", SMALL, *(["div", "position: relative; left: 10px; top: 5px; background: #c0a000; "
                                "margin-bottom: 12px", text(2)] for _ in range(6)))
add("doc-hidden-overflow-auto-height", SMALL, box(5, 90), ["div", "overflow: hidden; border: 2px solid #101010", text(8)],
    box(2, 20))
add("doc-max-height", SMALL, box(5, 90), ["div", "max-height: 100px; overflow: hidden; background: #c0a000", text(8)],
    box(2, 20))
add("doc-visible-overflow", SMALL, box(5, 90), ["div", "height: 30px; background: #c0a000", text(8)], box(2, 20))
add("doc-float-beside-text", SMALL, box(5, 90), box(0, 100, "float: left; width: 60px; margin-right: 10px"), text(9))
add("doc-float-tall", SMALL, box(5, 90), box(0, 300, "float: right; width: 60px"), text(3), box(1, 20, "clear: both"))
add("doc-floats-in-a-row", SMALL, ["div", "display: flow-root", *(box(index, 60, "float: left; width: 130px; margin: 5px")
                                                                for index in range(8))], box(1, 20))
add("doc-negative-margin", SMALL, box(5, 140), box(0, 60, "margin-top: -20px"), box(1, 60, "margin-top: -10px"),
    box(2, 70, "margin-bottom: -30px"), box(3, 80))
add("doc-padding-at-the-end", SMALL, *(["div", "padding-bottom: 50px; background: #c0a000", text(2)] for _ in range(5)))
add("doc-padding-over-the-end", SMALL, box(0, 140), ["div", "padding: 40px 0; background: #c0a000", text(2)], box(1, 20))
add("doc-break-in-a-whole-box", SMALL, box(0, 40), ["div", "break-inside: avoid; background: #c0a000", text(2),
    box(1, 30, "break-before: page"), text(2)], box(2, 20))
add("doc-breaks-in-nested-boxes", SMALL, ["div", CARD, ["div", CARD, text(1), box(1, 30, "break-after: page"), text(1)],
    text(1)], ["div", CARD, text(1), ["div", "break-before: page", text(1)]], box(2, 20))
add("doc-break-in-flex", SMALL, ["div", "display: flex", ["div", "flex: 1", text(1), box(1, 30, "break-before: page"),
    text(1)], ["div", "flex: 1; background: #c0a000", text(3)]], box(2, 20))
add("doc-break-in-grid", SMALL, ["div", "display: grid; grid-template-columns: 1fr 1fr", text(1),
    ["div", "", text(1), box(1, 30, "break-before: page"), text(1)], text(1), text(1)], box(2, 20))
add("doc-break-on-inline-block", SMALL, text(2), ["div", "display: inline-block; break-before: page", text(1)], text(1))
add("doc-widows-and-heads", SMALL + "p { margin: 0 0 10px; orphans: 2; widows: 3 } h2 { font: 20px/1 Ahem; margin: 0; "
    "break-after: avoid; color: #c00000 }", *(part for _ in range(4) for part in (["h2", "", "head"],
    ["p", "", *(part for word in FIVE for part in (word, ["br", ""]))])))
add("doc-long-paragraph-in-a-box", SMALL, box(5, 30), ["div", CARD + "font: 15px/22px Ahem", "ab cde f ghij klm " * 14],
    box(2, 20))
add("doc-line-heights", SMALL, *(["div", f"line-height: {height}px; background: {COLORS[index % 4]}", "ab"]
                              for index, height in enumerate((30, 50, 27, 61, 33, 45, 52, 20, 38))))
add("doc-fragments-of-pixels", SMALL, *(box(index, "height: 33.3px; ") for index in range(14)))
add("doc-tall-image", SMALL, box(5, 90), ["canvas", "display: block; width: 100px; height: 120px; background: #c0a000"],
    box(2, 20))
add("doc-image-over-a-page", SMALL, box(5, 90), ["canvas", "display: block; width: 100px; height: 220px; background: #c0a000"],
    box(2, 20))
add("doc-grid-of-cards", SMALL, ["div", "display: grid; grid-template-columns: 1fr 1fr; gap: 12px",
    *(["div", "break-inside: avoid; border: 2px solid #101010; padding: 5px", box(index, 25), text(1 + index % 3)]
      for index in range(8))], box(1, 20))
add("doc-min-height-page", SMALL, *(["section", "min-height: 100vh; background: " + COLORS[index], text(2 + 5 * index)]
                                 for index in range(3)))
add("doc-full-height-sections", SMALL, *(["section", "height: 100vh; background: " + COLORS[index], text(2)]
                                      for index in range(3)))
CELL = "padding: 4px; border: %dpx solid #101010; background: %s"


def grid_table(style: str, border: int, rows: int, *, head: bool = True, foot: bool = False, extra: tuple = (),
               tall: str = "") -> list:
    """A table with lines, a header, a footer and a tall row where it is asked for."""
    def line(tag: str, color: str, more: str = "") -> list:
        cell = CELL % (border, color) + "; font-weight: 400"
        return ["tr", "", [tag, cell, "ab"], [tag, cell + more, "abcd"]]
    parts = list(extra)
    if head:
        parts.append(["thead", "", line("th", "#c0a000")])
    body = [line("td", COLORS[1 + index % 2]) for index in range(rows)]
    if tall:
        body.insert(1, ["tr", "", ["td", CELL % (border, "#00a0c0") + "; vertical-align: top", text(int(tall))],
                        ["td", CELL % (border, "#c00000"), "ab"]])
    parts.append(["tbody", "", *body])
    if foot:
        parts.append(["tfoot", "", line("td", "#a000c0")])
    return ["table", style + "; width: 100%", *parts]


COLLAPSED = "border-collapse: collapse"
SPACED = "border-collapse: separate; border-spacing: 5px"
add("table-lines-footer", SMALL, grid_table(COLLAPSED, 4, 10, foot=True), box(1, 20))
add("table-lines-no-header", SMALL, grid_table(COLLAPSED, 4, 10, head=False), box(1, 20))
add("table-lines-around", SMALL, grid_table(COLLAPSED + "; border: 10px solid #205080", 2, 10, foot=True), box(1, 20))
add("table-lines-caption", SMALL,
    grid_table(COLLAPSED, 4, 8, extra=(["caption", "", "abc"],)), box(1, 20))
add("table-lines-tall-row", SMALL, grid_table(COLLAPSED, 4, 3, tall="12"), box(1, 20))
add("table-lines-tall-row-no-header", SMALL, grid_table(COLLAPSED, 4, 3, head=False, tall="12"), box(1, 20))
add("table-lines-after-text", SMALL, text(6), grid_table(COLLAPSED, 4, 6), box(1, 20))
add("table-lines-in-a-card", SMALL, ["div", CARD, text(3), grid_table(COLLAPSED, 4, 8, foot=True)], box(1, 20))
add("table-lines-in-a-flex-box", SMALL, ["div", "display: flex", ["div", "flex: 1", grid_table(COLLAPSED, 4, 8)],
    ["div", "width: 60px; background: #c0a000", "ab"]], box(1, 20))
add("table-lines-bodies", SMALL, ["table", COLLAPSED + "; width: 100%", *(["tbody", "break-inside: avoid",
    *(["tr", "", ["td", CELL % (2, COLORS[index]), "ab"], ["td", CELL % (2, "#ffffff"), "ab"]] for index in range(2))]
    for _ in range(5))], box(1, 20))
add("table-spaced-header", SMALL, grid_table(SPACED, 2, 8), box(1, 20))
add("table-spaced-header-footer", SMALL, grid_table(SPACED + "; border: 6px solid #205080; padding: 3px", 2, 8, foot=True),
    box(1, 20))
add("table-spaced-in-a-card", SMALL, ["div", CARD, text(3), grid_table(SPACED, 2, 8, foot=True)], box(1, 20))
def span_table(style: str, cell: list, *, head: bool = False, rows: int = 5, height: int = 40, before: int = 1) -> list:
    """A table in which a cell goes over three rows, the first of them after `before` others."""
    def line(index: int, *cells: list) -> list:
        side = f"padding: 0; height: {height}px; vertical-align: top; background: {COLORS[index % 4]}"
        return ["tr", "", *cells, ["td", side, "ab"]]
    lone = ["td", "padding: 0; background: #804020"]
    body = [line(index, *([cell] if index == before else [] if before < index < before + 3 else [lone]))
            for index in range(rows)]
    parts = [["tbody", "", *body]]
    if head:
        cells = [["th", "padding: 0; height: 20px; font-weight: 400; background: #c0a000", word] for word in ("cd", "ef")]
        parts.insert(0, ["thead", "", ["tr", "", *cells]])
    return ["table", style + "; width: 100%", *parts]


def span_cell(count: int, more: str = "") -> list:
    return ["td", {"rowspan": "3", "style": "padding: 5px; background: #a000c0; " + more}, text(count)]


for name, style in (("separate", TABLE), ("spaced", SPACED), ("collapsed", COLLAPSED)):
    for kind, more in (("middle", ""), ("top", "vertical-align: top"), ("bottom", "vertical-align: bottom")):
        add(f"span-{name}-{kind}", SMALL, box(5, 30), span_table(style, span_cell(3, more)), box(1, 20))
    add(f"span-{name}-header", SMALL, box(5, 30), span_table(style, span_cell(3), head=True), box(1, 20))
    add(f"span-{name}-many-lines", SMALL, box(5, 50),
        span_table(style, span_cell(5, "vertical-align: top"), head=True), box(1, 20))
    add(f"span-{name}-longer-than-its-rows", SMALL, box(5, 50),
        span_table(style, span_cell(8, "vertical-align: top"), height=20), box(1, 20))
    add(f"span-{name}-row-moves", SMALL, box(5, 45), span_table(style, span_cell(2), head=True, height=50), box(1, 20))
add("span-collapsed-lines", SMALL, box(5, 30),
    span_table(COLLAPSED, span_cell(3, "border: 4px solid #101010"), head=True), box(1, 20))
add("span-in-its-last-row", SMALL, box(5, 45), span_table(TABLE, span_cell(3), before=2, rows=5), box(1, 20))
add("span-row-background", SMALL, box(5, 30), ["table", TABLE + "; width: 100%", ["tbody", "",
    ["tr", "background: #00a0c0", ["td", {"rowspan": "3", "style": "padding: 0"}, text(2)],
     ["td", "padding: 0; height: 60px", "ab"]],
    *(["tr", "", ["td", "padding: 0; height: 60px", "ab"]] for _ in range(3))]], box(1, 20))

# The padding of a cell that does not fit under its lines.
for name, style in (("separate", TABLE), ("collapsed", COLLAPSED)):
    for count in (2, 3, 5):
        add(f"cell-padding-{name}-{count}", SMALL, box(5, 150 - 20 * count), ["table", style + "; width: 100%",
            ["tbody", "", *(["tr", "", ["td", "padding: 5px 5px 15px; background: " + color, text(count)],
                             ["td", "padding: 0; background: #c0a000", "ab"]]
                            for color in ("#00a0c0", "#00a000"))]], box(1, 20))

for lead in (55, 70, 90, 110, 130):
    add(f"cell-lines-after-{lead}", SMALL, box(5, lead), ["table", TABLE + "; width: 100%",
        ["tbody", "", *(["tr", "", ["td", "padding: 5px; background: " + color, text(5)],
                         ["td", "padding: 0; background: #c0a000", "ab"]] for color in ("#00a0c0", "#00a000"))]],
        box(1, 20))

add("span-forced-break", SMALL, ["table", TABLE + "; width: 100%", ["tbody", "",
    ["tr", "", ["td", {"rowspan": "3", "style": "padding: 5px; background: #a000c0"}, text(3)], *row("0", 30)[2:]],
    row("1", 30, "break-before: page"), row("2", 30), row("34", 30)]], box(1, 20))
add("span-in-the-header", SMALL, ["table", TABLE + "; width: 100%", ["thead", "",
    ["tr", "", ["td", {"rowspan": "2", "style": "padding: 0; background: #a000c0"}, "ab"], *row("0", 20)[2:]], row("1", 20)],
    ["tbody", "", *(row("23", 30) for _ in range(6))]], box(1, 20))
# Pages after the first with little room between the header and the footer, or none.
for height, foot in ((40, False), (70, False), (60, True), (70, True), (90, True)):
    pages = f"@page {{ size: 320px {height + 40}px; margin: 20px }}\n@page :first {{ size: 320px 220px }}\n"
    add(f"short-pages-{'footer' if foot else 'header'}-{height}", pages,
        ["table", TABLE, ["thead", "", row("23", 30)], *([["tfoot", "", row("45", 30)]] if foot else []),
         ["tbody", "", *(row("01", 20) for _ in range(12))]], box(3, 20))

# What a box paints outside of itself stays on its own page.
OUTLINED = "outline: 6px solid #101010; width: 100px; "
add("around-next-page", SMALL, box(5, 130), box(0, 50, OUTLINED + "break-inside: avoid"), box(1, 20))
add("around-at-the-end", SMALL, box(5, 110), box(0, 50, OUTLINED), box(1, 20))
add("around-cut-box", SMALL, box(5, 110), box(0, 100, OUTLINED), box(1, 20))
add("around-flex", SMALL, ["div", "display: flex; flex-wrap: wrap; gap: 0 20px",
    *(box(index, 55, OUTLINED + "break-inside: avoid") for index in range(8))], box(1, 20))
add("around-grid", SMALL, ["div", "display: grid; grid-template-columns: 100px 100px; gap: 0 20px",
    *(box(index, 55, OUTLINED + "break-inside: avoid") for index in range(8))], box(1, 20))
add("table-as-it-comes", SMALL, ["table", "", ["thead", "", ["tr", "", ["td", "", "ab"], ["td", "", "cd"]]],
    ["tbody", "", *(["tr", "", ["td", "", "ab"], ["td", "", "abcd"]] for _ in range(14))]], box(1, 20))
FILLED = "background: %s"
for name, style in (("separate", SPACED), ("collapsed", COLLAPSED)):
    add(f"table-filled-{name}", SMALL, ["table", style + "; width: 100%; background: #804020",
        ["thead", "", ["tr", "", ["td", "", "ab"]]],
        *(["tbody", FILLED % COLORS[index], *(["tr", "", ["td", "", text(2)]] for _ in range(4))] for index in range(2)),
        ["tfoot", "", ["tr", "", ["td", "", "ab"]]]], box(1, 20))
    add(f"table-filled-tall-{name}", SMALL, ["table", style + "; width: 100%; background: #804020",
        ["thead", "", ["tr", "", ["td", "", "ab"]]],
        ["tbody", FILLED % COLORS[1], ["tr", FILLED % COLORS[2], ["td", "", text(12)]], ["tr", "", ["td", "", "ab"]]],
        ["tfoot", "", ["tr", "", ["td", "", "ab"]]]], box(1, 20))
EDGES = ("border: solid #101010; border-width: 6px 4px 3px 8px; padding: 7px 5px 9px 11px; margin: 10px 0; "
         "position: relative; ")
for name, place in (
    ("top", "top: 5px; left: 5px"), ("top-0", "top: 0; left: 0"), ("bottom", "bottom: 5px; left: 5px"),
    ("bottom-0", "bottom: 0; right: 0"), ("static", "left: 100px"), ("both", "top: 5px; bottom: 5px; right: 5px; height: auto"),
    ("negative", "top: -10px; right: -4px"), ("far", "top: 120px; left: 100px"), ("percent", "top: 50%; left: 100px"),
):
    add(f"positioned-{name}", SMALL, box(5, 90),
        ["div", EDGES + "height: 150px", text(4), box(0, 20, f"width: 20px; position: absolute; {place}")], box(2, 20))
add("positioned-in-one-page", SMALL, box(5, 40),
    ["div", EDGES + "border: 6px solid #101010; height: 60px", text(2), box(0, 20, "width: 20px; position: absolute; top: 5px; left: 5px")], box(2, 90))
add("named-auto-inside", NAMED, box(0), ["div", "page: wide", box(1), box(2, 50, "page: auto"),
    box(3, 50, "page: initial")], box(4))
add("named-from-a-variable", NAMED + "html { --kind: wide }", box(0), box(1, 50, "page: var(--kind)"),
    box(2, 50, "PAGE: Wide"))
add("named-overridden", NAMED + "div { page: wide } .a { page: tall !important }", box(0),
    ["div.a", "page: wide", box(1, 50, "page: auto")], ["div.a", "", box(2)])

add("doc-details-of-an-invoice", "@page { size: 400px 300px; margin: 40px 30px 50px; @bottom-right { content: "
    "counter(page) '-' counter(pages); font: 10px/1 Ahem } @top-left { content: 'ab'; font: 10px/1 Ahem } } "
    "table { width: 100%; border-collapse: collapse; font: 10px/1 Ahem } td, th { padding: 6px 4px; "
    "border-bottom: 1px solid #205080; text-align: left; font-weight: 400 } h1 { font: 30px/1 Ahem; margin: 0 0 20px } "
    ".sum { break-inside: avoid; margin-top: 20px; border: 2px solid #101010; padding: 10px }",
    ["h1", "", "abcdef"], text(2, "margin-bottom: 15px"), ["table", "", ["thead", "", ["tr", "background: #c0a000",
        ["th", "", "abc"], ["th", "", "ab"], ["th", "", "a"]]], ["tbody", "", *(["tr", "", ["td", "", "abcd ab"],
        ["td", "", "ab"], ["td", "", "a"]] for _ in range(17))]], ["div.sum", "", text(3)])

BIG = "@page { size: 480px 400px; margin: 60px; font: 10px/1 Ahem; color: #101010 }\n"
SIXTEEN = ("top-left-corner", "top-left", "top-center", "top-right", "top-right-corner", "right-top",
           "right-middle", "right-bottom", "bottom-right-corner", "bottom-right", "bottom-center",
           "bottom-left", "bottom-left-corner", "left-bottom", "left-middle", "left-top")


def margin_boxes(rules: dict[str, str]) -> str:
    return BIG + "@page { " + " ".join(f"@{name} {{ {style} }}" for name, style in rules.items()) + " }"


def painted(names, content: str = "'ab'", more: str = "") -> dict[str, str]:
    return {name: f"content: {content}; background: {COLORS[index % 8]}; {more}"
            for index, name in enumerate(names)}


add("margin-boxes", margin_boxes(painted(SIXTEEN)), box(0, 300))
add("margin-boxes-empty", margin_boxes(painted(SIXTEEN, "''")), box(0, 30))
add("margin-boxes-none", margin_boxes(painted(SIXTEEN, "none")), box(0, 30))
add("margin-boxes-normal", margin_boxes({name: f"background: {COLORS[0]}" for name in SIXTEEN}), box(0, 30))
add("page-numbers", margin_boxes({"bottom-center": "content: counter(page) '/' counter(pages)"}), box(0, 900))
add("page-numbers-roman", margin_boxes({"bottom-right": "content: counter(page, lower-roman)"}), box(0, 900))
add("page-numbers-by-side", BIG + "@page :left { @bottom-left { content: counter(page) } }"
    " @page :right { @bottom-right { content: counter(page) } } @page :first { @bottom-right { content: none } }",
    box(0, 900))
add("page-numbers-start", BIG + "@page { counter-increment: page 2; @top-left { content: counter(page) } }",
    box(0, 900))
for index, css in enumerate((
    "@page :first { counter-reset: page 5 }", "@page { counter-increment: other }", "@page { counter-set: page 7 }",
    "@page { counter-increment: page 0 }", "@page { counter-increment: page 2 other 3 }",
    "@page { counter-reset: page }", "@page { counter-reset: other 4; counter-increment: other }",
    "@page :left { counter-increment: other }", "@page { counter-increment: none }",
    "@page { counter-reset: pages 9 }", "@page { counter-increment: pages }", "html { counter-reset: page 8 }",
    "div { counter-increment: page 5 other 3 }",
    "@page { @top-left { counter-increment: page 10; content: counter(page) '-' counter(other) } }",
)):
    add(f"counters-{index}", BIG + "@page { @top-left { content: counter(page) '-' counter(other) }"
        " @top-right { content: counter(page) '-' counter(pages) } }" + css, box(0, 300), box(1, 700))
add("counters-in-content", BIG + "div::before { content: counter(page) '-' counter(pages) }",
    box(0, 300), box(1, 300))
add("page-numbers-named", NAMED + "@page { font: 10px/1 Ahem; @top-left { content: counter(page) } }"
    "@page wide { @top-left { color: #c00000 } }", box(0), box(1, 50, "page: wide"), box(2))
INHERIT = "@page { size: 480px 400px; margin: 60px; @top-left { content: 'ab' } @top-right { content: 'ab'; font: 10px/1 Ahem } }"
add("margin-box-inherits-from-html", INHERIT + "html { font: 10px/1 Ahem; color: #c00000 }", box(0))
add("page-in-root-units", "html { font-size: 30px } @page { size: 10rem; margin: 1rem }", box(0))
add("page-in-em-of-html", "html { font-size: 30px } @page { size: 10em; margin: 1em }", box(0))
add("vars-in-margin-boxes", BIG + "html { --title: 'abc'; --ink: #c00000 } @page { @top-left { content: var(--title); color: var(--ink) } }", box(0))
add("vars-in-size", "html { --side: 400px } @page { size: var(--side) 320px; margin: 0 }", box(0))
add("margin-box-inherits", BIG + "@page { color: #c00000; font-size: 20px; @top-left { content: 'ab' } }", box(0))
add("margin-box-lines", margin_boxes(painted(("top-left", "right-middle", "bottom-center"), r"'ab\A cde'",
    "white-space: pre;")), box(0))
add("margin-box-wraps", margin_boxes(painted(("left-middle", "right-top"), "'ab cd ef gh ij'")), box(0))
for one, two in (("top-left", "top-center"), ("top-left", "top-right"), ("top-center", "top-right"),
                 ("left-top", "left-middle"), ("left-top", "left-bottom"), ("right-middle", "right-bottom")):
    add(f"margin-pair-{one}-{two}", margin_boxes({
        one: "content: 'abcd'; background: #c00000", two: "content: 'ab'; background: #00a000"}), box(0))
for name in ("top-left", "top-center", "top-right", "left-top", "left-middle", "bottom-right-corner"):
    for index, style in enumerate((
        "width: 100px", "height: 30px", "width: 50%; height: 50%", "margin: 5px", "padding: 5px 10px",
        "border: 5px solid #101010", "text-align: left; vertical-align: top",
        "text-align: center; vertical-align: middle", "text-align: right; vertical-align: bottom",
        "margin: auto; width: 100px; height: 20px", "box-sizing: border-box; width: 100px; padding: 10px",
        "min-width: 300px", "max-width: 50px", "display: none", "position: absolute; left: 0", "opacity: 1",
    )):
        add(f"margin-{name}-{index}",
            margin_boxes({name: f"content: 'ab'; background: #c00000; {style}"}), box(0))
for one, two, styles in (
    ("top-left", "top-right", ("max-width: 50px", "")), ("top-left", "top-right", ("min-width: 300px", "")),
    ("top-left", "top-right", ("width: 100px", "")), ("top-left", "top-right", ("width: 300px", "width: 200px")),
    ("top-left", "top-center", ("width: 100px", "")), ("top-left", "top-center", ("", "max-width: 60px")),
    ("top-left", "top-center", ("max-width: 60px", "")), ("top-center", "top-right", ("min-width: 200px", "")),
    ("top-left", "top-right", ("margin: 0 10px; border: 0 solid; padding: 0 15px", "")),
    ("top-left", "top-right", ("width: 0", "")), ("top-left", "top-right", ("width: 50%", "width: 25%")),
    ("left-top", "left-bottom", ("height: 100px", "")), ("left-top", "left-middle", ("max-height: 50px", "")),
    ("left-top", "left-bottom", ("min-height: 200px", "")), ("right-top", "right-bottom", ("padding: 20px 0", "")),
    ("top-left", "top-right", ("font-size: 20px", "")), ("top-left", "top-right", ("white-space: pre", "")),
):
    add(f"margin-share-{one}-{two}-{'-'.join(styles).replace(' ', '')}", margin_boxes({
        one: f"content: 'abcd ab'; background: #c00000; {styles[0]}",
        two: f"content: 'ab'; background: #00a000; {styles[1]}"}), box(0))
add("margin-crowded", margin_boxes({
    "top-left": "content: 'abcdefghij klmnoaqr stuvw'; background: #c00000",
    "top-center": "content: 'abcdefghi klmnoqrs'; background: #00a000",
    "top-right": "content: 'abcdefgh ijklmno'; background: #0000d0"}), box(0))
add("margin-fixed-middle", margin_boxes({
    "top-left": "content: 'ab'; background: #c00000",
    "top-center": "content: 'ab'; background: #00a000; width: 80px",
    "top-right": "content: 'abcdef'; background: #0000d0"}), box(0))
add("margin-boxes-over-content", margin_boxes({"top-center": "content: 'ab'; background: #c00000; height: 100px"}),
    box(1, 100))
add("margin-z-index", margin_boxes({
    "top-left-corner": "content: 'ab'; background: #c00000; width: 100px; z-index: 1",
    "top-left": "content: 'ab'; background: #00a000"}), box(1, 100))


# Links, which a PDF file has as areas that go to an address or to a page.
LINKS = SMALL + "a { color: #0000d0; text-decoration: none }\n"
SITE = "https://example.com/a?b=c&d=%20e#f"


def link(*children, style: str = "", to: str = SITE, **attributes) -> list:
    return ["a", {"href": to, "style": style, **attributes}, *children]


add("link-text", LINKS, ["div", "", "aa ", link("bb cc"), " dd"])
add("link-two", LINKS, ["div", "", link("aa"), " ", link("bb", to="mailto:a@example.com")])
add("link-wraps", LINKS, ["div", "width: 100px", "aa ", link("bb cc dd ee")])
add("link-line-height", LINKS, ["div", "line-height: 40px", link("aa")])
add("link-with-edges", LINKS,
    ["div", "margin: 20px", link("aa", style="padding: 5px; border: 3px solid #c00000; margin: 7px")])
add("link-around-inline", LINKS, ["div", "", link("aa", ["b", "font-size: 40px; font-weight: 400", "bb"], "cc")])
add("link-around-inline-block", LINKS, ["div", "", link(box(0, 40, "display: inline-block; width: 60px"))])
add("link-around-block", LINKS, link("aa", box(0, 40, "width: 60px"), "bb"))
add("link-block", LINKS, link(box(0, 40, "width: 60px"), style="display: block; margin: 10px; padding: 5px"))
add("link-block-overflow", LINKS, link(box(0, 40, "width: 60px"), style="display: block; width: 30px; height: 20px"))
add("link-inline-block", LINKS, ["div", "", "aa", link("bb", style="display: inline-block; padding: 10px")])
add("link-flex", LINKS, link(box(0, 40, "width: 60px"), "bb", style="display: flex"))
add("link-absolute-in", LINKS,
    link("aa", box(0, 40, "position: absolute; left: 100px; top: 50px; width: 60px")))
add("link-float-in", LINKS, ["div", "", link("aa", box(0, 40, "float: right; width: 60px"))])
add("link-empty", LINKS, ["div", "", "aa", link(), link(style="display: block")])
add("link-hidden", LINKS, ["div", "", link("aa", style="visibility: hidden"), link("bb", style="display: none"),
                           link("cc", style="opacity: 0")])
add("link-without-an-address", LINKS, ["div", "", ["a", {"name": "aa"}, "aa"]])
add("link-to-javascript", LINKS, ["div", "", link("aa", to="javascript:void(0)")])
add("link-over-a-break", LINKS, box(0, 140), ["div", "", link("aa", ["br", ""], "bb", ["br", ""], "cc")])
add("link-block-over-a-break", LINKS, box(0, 140), link(box(1, 60), style="display: block"))
add("link-fixed", LINKS, box(0, 300), link("aa", style="position: fixed; left: 10px; top: 20px"))
add("link-made-smaller", LINKS, ["div", "width: 350px", link("aa")], box(0, 40, "width: 350px"))
add("link-cut", LINKS, ["div", "width: 50px; height: 30px; overflow: hidden", link("aabbcc")])
add("link-off-the-page", LINKS, ["div", "margin-left: -40px", link("aabbcc")])
add("link-transformed", LINKS,
    ["div", "transform: translate(30px, 20px) scale(2); transform-origin: 0 0", link("aa")])
add("link-relative", LINKS, ["div", "", link("aa", style="position: relative; left: 30px; top: 10px")])
add("link-in-a-link-box", LINKS, ["div", "", link(["span", {}, "aa"], " ", ["span", "padding: 5px", "bb"])])
add("link-inside", LINKS, ["div", "", link("aa", to="#there")], box(0, 200), box(1, 40),
    ["div", {"id": "there", "style": "margin-top: 10px"}, "bb"])
add("link-inside-by-name", LINKS, ["div", "", link("aa", to="#there")], box(0, 200),
    ["div", "", "cc ", ["a", {"name": "there"}, "bb"]])
add("link-inside-to-nothing", LINKS, ["div", "", link("aa", to="#nowhere"), " ", link("bb", to="#top"),
                                      " ", link("cc", to="#")], box(0, 200))
add("link-inside-encoded", LINKS, ["div", "", link("aa", to="#a%20b")], box(0, 200),
    ["div", {"id": "a b"}, "bb"])
add("link-inside-escaped", LINKS, ["div", "", link("aa", to="#%C3%A9-(x)")], box(0, 200),
    ["div", {"id": "\u00e9-(x)"}, "bb"])
add("link-twice-to-one-place", LINKS, ["div", "", link("aa", to="#there"), " ", link("bb", to="#there")],
    box(0, 200), ["div", {"id": "there"}, "cc"])
add("link-inside-made-smaller", LINKS, ["div", "width: 350px", link("aa", to="#there")],
    box(0, 200, "width: 350px"), ["div", {"id": "there"}, "bb"])
add("link-inside-to-hidden", LINKS, ["div", "", link("aa", to="#there")], box(0, 200),
    ["div", {"id": "there", "style": "display: none"}, "bb"])
add("link-inside-to-invisible", LINKS, ["div", "", link("aa", to="#there")], box(0, 200),
    ["div", {"id": "there", "style": "visibility: hidden"}, "bb"])
add("link-inside-to-a-word", LINKS, ["div", "", link("aa", to="#there")], box(0, 200),
    ["div", "line-height: 40px", "bb ", ["span", {"id": "there"}, "cc"]])
add("link-inside-to-edges", LINKS, ["div", "", link("aa", to="#there")], box(0, 200),
    ["div", {"id": "there", "style": "margin: 10px; border: 5px solid; padding: 10px"}, "bb"])
add("link-inside-to-a-cut-box", LINKS, ["div", "", link("aa", to="#there")], box(0, 100),
    box(1, 100), ["div", {"id": "there", "style": "background: #c0a000; height: 300px"}])
add("link-inside-to-an-empty-box", LINKS, ["div", "", link("aa", to="#there")], box(0, 200),
    ["div", {"id": "there"}], box(1, 20))
add("link-inside-in-wide-margins", "@page { size: 320px 200px; margin: 50px 30px 20px 40px }\n"
    "a { color: #0000d0; text-decoration: none }\n",
    ["div", "", link("aa", to="#there")], box(0, 200), ["div", {"id": "there"}, "bb"])
add("link-in-transparent-box", LINKS, ["div", "opacity: 0", link("aa")])
add("link-block-with-a-box-beside", LINKS,
    link(box(0, 40, "width: 60px; margin: 30px 0 0 50px"), style="display: flow-root; width: 30px; height: 20px"))
add("link-block-text-overflow", LINKS, link("aabbcc", style="display: block; width: 30px; height: 10px"))
add("link-inline-block-text-overflow", LINKS,
    ["div", "", link("aabbcc", style="display: inline-block; width: 30px; height: 10px")])
add("link-block-with-an-absolute-box", LINKS,
    link(box(0, 40, "position: absolute; left: 100px; top: 50px; width: 60px"),
         style="display: block; height: 20px; position: relative"))
add("link-in-named-pages", LINKS + "@page wide { size: 400px 200px }", ["div", "", link("aa", to="#there")],
    ["div", {"id": "there", "style": "page: wide"}, link("bb")])

BUILD = """(() => {
  const build = (tree, parent) => {
    if (typeof tree === 'string') { parent.append(tree); return; }
    const [tag, name] = tree[0].split('.');
    const element = document.createElement(tag);
    if (name) element.className = name;
    if (typeof tree[1] === 'object') {
      for (const [key, value] of Object.entries(tree[1])) element.setAttribute(key, value);
    } else if (tree[1]) element.style.cssText = tree[1];
    parent.append(element);
    for (const child of tree.slice(2)) build(child, element);
  };
  const style = document.createElement('style');
  style.textContent = %s;
  document.head.append(style);
  for (const child of %s) build(child, document.body);
  return document.fonts.load('20px Ahem').then(fonts => fonts.length);
})()"""


def whole(value: float, what: str) -> int | float:
    """The PDF's numbers have few digits: a whole number is one again."""
    near = round(value)
    return near if abs(value - near) < 0.02 else round(value, 2)


def picture(page, pages: list[dict]) -> dict:
    painted = [(before, *cut) for before, cut in enumerate(page.rects)]
    rects = [(index, 0, box, color) for index, box, color in painted]
    order = {}
    for number, (character, x, y, em, color, clip, before) in enumerate(page.texts):
        if character in " \u00a0":
            continue
        if character in "p\u00c9":
            raise SystemExit("Ahem's letters that are not squares")
        square = (x, y - em * 0.8, x + em, y + em * 0.2)
        shown = (max(square[0], clip[0]), max(square[1], clip[1]),
                 min(square[2], clip[2]), min(square[3], clip[3]))
        rects.append((before - 1, number + 1, shown, color))
        order.setdefault(round(y, 1), []).append((x, character))
    rects.sort(key=lambda one: one[:2])
    out = []
    for _, _, (left, top, right, bottom), color in rects:
        if right - left < 0.01 or bottom - top < 0.01:
            continue
        left, top, right, bottom = (whole(one, "place") for one in (left, top, right, bottom))
        out.append([left, top, round(right - left, 2), round(bottom - top, 2), "#%02x%02x%02x" % color])
    text = " ".join("".join(character for _, character in sorted(order[y])) for y in sorted(order))
    size = [whole(side, "size") for side in page.size]
    links = [[whole(one, "link") for one in link[:4]] + [link[4]] for link in page.links(pages)]
    return {"size": size, "rects": out, "text": text, **({"links": links} if links else {})}


def read(data: bytes) -> list[dict]:
    """The pages of a PDF file as the recording has them."""
    import print_pdf_reader

    pdf = print_pdf_reader.Pdf(data)
    pages = pdf.pages()
    return [picture(print_pdf_reader.Page(pdf, page), pages) for page in pages]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES / "chromium-linux.json")
    parser.add_argument("--only", help="record only the cases whose names start so")
    parser.add_argument("--pdfs", type=Path, help="keep the PDFs in this directory")
    args = parser.parse_args()
    if os.name == "nt":
        raise SystemExit("Linux only")
    if args.output.exists():
        raise SystemExit(f"{args.output} exists")
    spec = importlib.util.spec_from_file_location("capture_document_root_oracle", BASE)
    base = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(base)
    ahem = base64.b64encode((ROOT / "crates/div-text/fonts/Ahem.ttf").read_bytes()).decode()
    face = f"@font-face {{ font-family: Ahem; src: url(data:font/ttf;base64,{ahem}) }}"
    results, problems = {}, []
    with tempfile.TemporaryDirectory(prefix="div-print-pages-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(f"<!DOCTYPE html><html><head><style>{face}</style></head><body></body></html>",
                        encoding="utf-8")
        with base.LinuxChrome(args.chrome) as chrome:
            for name, case in CASES.items():
                if args.only and not name.startswith(args.only):
                    continue
                chrome.load(page)
                css = json.dumps(RESET + case["css"])
                if chrome.evaluate(BUILD % (css, json.dumps(case["body"])), await_promise=True) != 1:
                    raise SystemExit("Ahem is not there")
                options = case["options"]
                margins = options.get("margins", [0.4] * 4)
                printed = chrome.client.command("Page.printToPDF", {
                    "printBackground": True,
                    "preferCSSPageSize": True,
                    "landscape": options.get("landscape", False),
                    "paperWidth": 8.5, "paperHeight": 11,
                    "marginTop": margins[0], "marginRight": margins[1],
                    "marginBottom": margins[2], "marginLeft": margins[3],
                    "generateTaggedPDF": False,
                })
                data = base64.b64decode(printed["data"])
                if args.pdfs:
                    args.pdfs.mkdir(parents=True, exist_ok=True)
                    (args.pdfs / f"{name}.pdf").write_bytes(data)
                try:
                    pages = read(data)
                except SystemExit as problem:
                    problems.append(f"{name}: {problem}")
                    continue
                results[name] = {**case, "css": RESET + case["css"], "pages": pages}
    for problem in problems:
        print(problem, file=sys.stderr)
    rows = [f" {json.dumps(name)}: {json.dumps(value, separators=(',', ':'))}" for name, value in results.items()]
    head = json.dumps({"chromium": base.CHROMIUM_VERSION, "platform": "linux"})[:-1]
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with open(args.output, "x", encoding="utf-8", newline="\n") as output:
        output.write(f"{head}, \"cases\": {{\n" + ",\n".join(rows) + "\n}}\n")
    print(f"{len(results)} cases")
    return 1 if problems else 0


if __name__ == "__main__":
    raise SystemExit(main())
