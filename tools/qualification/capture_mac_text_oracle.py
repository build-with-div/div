#!/usr/bin/env python3
"""Record how Chrome for Testing 147.0.7727.50 sets text in a Mac's own fonts.

Three things are recorded, all with CoreText and the fonts of this Mac:

- `metrics`: for each font family and size or style, the height and baseline
  of a line, the box of its text, the size of a text field with `size=20`
  and of a text area with `cols=20 rows=2`, and 100 `ex` and 100 `ch`, in
  CSS pixels.
- pictures: lines of text in several colours, for each value of
  `-webkit-font-smoothing`, at one and two device pixels to a CSS pixel.
  `subpixel-antialiased` must look like `auto` and has no picture of its own.
- `faces.json`: under `faces` the PostScript name of the face that each weight,
  width and slant takes in families with many faces. A weight not named takes
  the face of the next lower one that is. Under `fallback` the face of each
  character for families of which most lack it. Chinese and Japanese are left
  out, whose fonts depend on the languages of the Mac's user.
- `sizes.json`: the size of the text in nested elements with small, relative
  font sizes, and how wide `1em` is in the innermost.

The fonts belong to macOS and change with it, so the recording names the
version it was made on, and `crates/divui/tests/mac_text_oracle.rs` compares
only on a Mac with the same major version. `faces.json` and `sizes.json` are read by
`crates/div-text/src/font/macos_faces.rs` and
`crates/div-engine/src/font_size_defaults.rs`. Only numbers and pictures of a few
words are stored, no font data. Each capture runs twice and must match.

    python tools/qualification/capture_mac_text_oracle.py --chrome <binary> --output <new directory>
"""

from __future__ import annotations

import argparse
import base64
import io
import json
from pathlib import Path
import platform
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_ua_sheet_oracle as harness  # noqa: E402

GENERIC = ("monospace", "sans-serif", "serif", "cursive", "fantasy", "system-ui", "BlinkMacSystemFont")
FAMILIES = (*GENERIC, "American Typewriter", "Apple Chancery", "Arial", "Arial Black", "Arial Narrow", "Avenir",
            "Baskerville", "Charter", "Comic Sans MS", "Courier", "Courier New", "Didot", "Futura", "Geneva", "Georgia",
            "Gill Sans", "Helvetica", "Helvetica Neue", "Hiragino Mincho ProN", "Hiragino Sans", "Impact", "Lucida Grande",
            "Menlo", "Monaco", "Noteworthy", "Optima", "Palatino", "Papyrus", "PingFang SC", "Seravek", "Tahoma", "Times",
            "Times New Roman", "Trebuchet MS", "Verdana", "Apple Color Emoji")
SIZES = ("10px", "13px", "13.333px", "16px", "20px", "37.5px")
STYLES = ("100 16px", "200 16px", "300 16px", "500 16px", "600 16px", "700 16px", "800 16px", "900 16px",
          "italic 16px", "italic 700 16px")
FACE_FAMILIES = ("American Typewriter", "Apple SD Gothic Neo", "Avenir", "Avenir Next", "Avenir Next Condensed", "Charter",
                 "Futura", "Gill Sans", "Helvetica Neue", "Hiragino Mincho ProN", "Hiragino Sans", "Lantinghei SC",
                 "Noto Sans Armenian", "Optima", "Papyrus", "PingFang SC", "Seravek", "Skia", "Sukhumvit Set", "Times New Roman")
FACE_STYLES = ("normal", "italic", "oblique")
FACE_WIDTHS = ("normal", "semi-condensed", "ultra-condensed", "semi-expanded", "ultra-expanded")
# Each hundred, and both sides of the steps between them.
FACE_WEIGHTS = tuple(sorted({1, 1000, *range(100, 1000, 100), *range(99, 950, 50), *range(101, 950, 50), *range(150, 950, 100)}))
FALLBACK_FAMILIES = ("'Apple Color Emoji'", "'Zapf Dingbats'", "Symbol", "'Noto Sans Armenian'", "Papyrus", "Menlo", "Arial",
                     "Times", "system-ui", "'No such font'", "'No such font', 'Zapf Dingbats'", "'Zapf Dingbats', monospace")
FALLBACK_STYLES = ("normal 400", "normal 700", "italic 400")
CHARACTERS = "a1é\u0101Жα€−∑→✓₹☃กאب\u13a0\u0570"
# The styles of elements, each in the one before.
NESTED = (["font-size: 50%"], ["font-size: 0.5em"], ["font-family: Times", "font-size: 0.5ex"], ["font-size: calc(50%)"],
          ["font-size: 0.001%"], ["font-size: 0.0em"], ["font-size: 56%"], ["font-size: 57%"], ["font-size: 8px"],
          ["font-size: 0.5rem"], ["font-size: calc(0.5em)"], ["font-size: calc(1px + 40%)"], ["font-size: max(8px, 0.1em)"],
          ["font-size: 16px", "font-size: 50%"], ["font-size: medium", "font-size: 50%"], ["font-size: 2em", "font-size: 25%"],
          ["font-size: 50%", "font-size: 50%"], ["font-size: 50%", "font-size: 100%"], ["font-size: 50%", ""],
          ["font-size: 50%", "font-size: inherit"], ["font-size: 50%", "font-size: larger"], ["font-size: 50%", "font-size: 2em"],
          ["font-size: 50%", "font-size: calc(1em)"], ["font-size: 50%", "font-family: monospace"],
          ["font-size: 50%", "font-family: monospace", "font-family: serif"],
          ["font-size: 5px", "font-size: medium", "font-size: .5em"], ["font-size: 7px", "font-size: 120%"],
          # A size that is absolute stays as it is in `monospace` too.
          ["font-size: calc(1em); font-family: monospace"], ["font-size: calc(1px + 99%); font-family: monospace"],
          ["font-size: calc(100%); font-family: monospace"], ["font-size: 1em; font-family: monospace"])
SMOOTHING = ("auto", "antialiased", "none")
COLORS = (("#000", "#fff"), ("#fff", "#000"), ("#333", "#f4f4f5"), ("#71717a", "#fff"), ("#dc2626", "#fef2f2"))
FONTS = ("13px Helvetica", "16px Times", "14px Menlo")
TEXT = "Hamburg 0123 Waffle"
PAGE = (800, 600)
PICTURE = (170, 330)

MEASURE = """[...document.querySelectorAll('div.line')].map(line => {
    const input = line.nextElementSibling, area = input.nextElementSibling;
    const [l, t, b, i, a] = [line, ...line.children, input, area].map(e => e.getBoundingClientRect());
    const units = [...area.nextElementSibling.children].map(e => e.getBoundingClientRect().width);
    return [l.height, b.top - l.top, t.top - l.top, t.height, t.width, i.width, i.height, a.width, a.height, ...units]; })"""


LOADED = """(async () => {
    while (location.href !== %s || document.readyState !== 'complete') await new Promise(next => setTimeout(next, 20));
    await new Promise(next => requestAnimationFrame(() => requestAnimationFrame(next)));
    return ''; })()"""


def fonts() -> list[str]:
    return [f"{style} {family}" if family in GENERIC else f"{style} '{family}'"
            for family in FAMILIES for style in (*SIZES, *STYLES)]


def metrics_page() -> str:
    """One group per font. `mac_text_oracle.rs` builds the same elements."""
    bare = "display:block;padding:0;border:0;overflow:hidden"
    return "<!DOCTYPE html><html><body style='margin:0'>" + "".join(
        f'<div class=line style="font:{font}"><span>0x Hamburg</span><b style="display:inline-block;width:1px;height:0"></b></div>'
        f'<input size=20 style="{bare};font:{font}"><textarea cols=20 rows=2 style="{bare};font:{font}"></textarea>'
        f'<div style="font:{font}"><div style="width:100ex"></div><div style="width:100ch"></div></div>'
        for font in fonts()) + "</body></html>"


def lines() -> list[str]:
    return [f"font:{font};color:{color};background-color:{back};height:22px;line-height:22px;white-space:nowrap"
            for color, back in COLORS for font in FONTS]


def picture_page(smoothing: str) -> str:
    return (f"<!DOCTYPE html><html><body style='margin:0;-webkit-font-smoothing:{smoothing}'>"
            + "".join(f'<div style="{line}">{TEXT}</div>' for line in lines()) + "</body></html>")


def capture(chrome: Path, page: str, scale: float, picture: bool):
    """The page's picture as a PNG, or the boxes of its lines and fields."""
    width, height = PICTURE if picture else PAGE
    harness.WIDTH, harness.HEIGHT = width, height
    with tempfile.TemporaryDirectory(prefix="div-mac-text-") as directory:
        path = Path(directory) / "page.html"
        path.write_text(page, encoding="utf-8")
        browser = harness.LinuxChrome(chrome)
        launch = browser.harness.device_scale_launch
        browser.harness.device_scale_launch = lambda width, height, _: launch(width, height, scale)
        with browser:
            browser.client.command("Page.navigate", {"url": path.as_uri()})
            browser.evaluate(LOADED % json.dumps(path.as_uri()), await_promise=True)
            size = browser.evaluate("[innerWidth, innerHeight, devicePixelRatio]")
            if size != [width, height, scale]:
                raise RuntimeError(f"the viewport is {size}")
            if not picture:
                return browser.evaluate(MEASURE)
            return base64.b64decode(browser.client.command("Page.captureScreenshot", {"format": "png"})["data"])


def faces_of(chrome: Path, lines: list[tuple[str, str]]) -> list[str]:
    """The one face in which each line of a style and a text is set."""
    page = "<!DOCTYPE html><html><meta charset=utf-8><body>" + "".join(
        f'<p style="{style}">{text}</p>' for style, text in lines) + "</body></html>"
    found = []
    with tempfile.TemporaryDirectory(prefix="div-mac-faces-") as directory:
        path = Path(directory) / "page.html"
        path.write_text(page, encoding="utf-8")
        with harness.LinuxChrome(chrome) as browser:
            command = browser.client.command
            command("Page.navigate", {"url": path.as_uri()})
            browser.evaluate(LOADED % json.dumps(path.as_uri()), await_promise=True)
            command("DOM.enable")
            command("CSS.enable")
            root = command("DOM.getDocument", {"depth": 0})["root"]["nodeId"]
            nodes = command("DOM.querySelectorAll", {"nodeId": root, "selector": "p"})["nodeIds"]
            for _, node in zip(lines, nodes, strict=True):
                face, = command("CSS.getPlatformFontsForNode", {"nodeId": node})["fonts"]
                found.append(face["postScriptName"])
    return found


def faces(chrome: Path) -> dict:
    """The faces by family, and by `<style> <width>`."""
    requests = [(family, f"{style} {width}", weight) for family in FACE_FAMILIES for style in FACE_STYLES
                for width in FACE_WIDTHS for weight in FACE_WEIGHTS]
    names = faces_of(chrome, [(f"font:{weight} 16px '{family}';font-style:{kind.split()[0]};font-stretch:{kind.split()[1]}", "Ho")
                              for family, kind, weight in requests])
    found: dict = {}
    for (family, kind, weight), name in zip(requests, names, strict=True):
        steps = found.setdefault(family, {}).setdefault(kind, {})
        if not steps or list(steps.values())[-1] != name:
            steps[str(weight)] = name
    return found


def fallback(chrome: Path) -> dict:
    """The faces by family list, style and weight, and character."""
    requests = [(family, style, text) for family in FALLBACK_FAMILIES for style in FALLBACK_STYLES for text in CHARACTERS]
    names = faces_of(chrome, [(f"font:{style} 16px {family}", text) for family, style, text in requests])
    found: dict = {}
    for (family, style, text), name in zip(requests, names, strict=True):
        found.setdefault(family, {}).setdefault(style, {})[text] = name
    return found


def sizes(chrome: Path) -> list:
    """The styles, the size of the text and the width of `1em`."""
    page = "<!DOCTYPE html><html><body>" + "".join(
        "".join(f'<div style="{style}">' for style in styles) + '<p style="width:1em">' + "</div>" * len(styles)
        for styles in NESTED) + "</body></html>"
    with tempfile.TemporaryDirectory(prefix="div-mac-sizes-") as directory:
        path = Path(directory) / "page.html"
        path.write_text(page, encoding="utf-8")
        with harness.LinuxChrome(chrome) as browser:
            browser.client.command("Page.navigate", {"url": path.as_uri()})
            browser.evaluate(LOADED % json.dumps(path.as_uri()), await_promise=True)
            found = browser.evaluate("""[...document.querySelectorAll('p')].map(p =>
                [p.parentElement, p].map((e, at) => parseFloat(getComputedStyle(e)[at ? 'width' : 'fontSize'])))""")
    return [[styles, *numbers] for styles, numbers in zip(NESTED, found, strict=True)]


def twice(chrome: Path, page: str, scale: float, picture: bool):
    first, second = (capture(chrome, page, scale, picture) for _ in range(2))
    if first != second:
        raise RuntimeError("two captures of one page differ")
    return first


def main() -> int:
    from PIL import Image

    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True, help="a directory that does not exist yet")
    args = parser.parse_args()
    if sys.platform != "darwin":
        raise SystemExit("this records the fonts of a Mac")
    args.output.mkdir(parents=True)
    measured = twice(args.chrome, metrics_page(), 1.0, False)
    for smoothing in SMOOTHING:
        for scale in (1, 2):
            picture = twice(args.chrome, picture_page(smoothing), float(scale), True)
            if smoothing == "auto" and picture != capture(args.chrome, picture_page("subpixel-antialiased"), float(scale), True):
                raise RuntimeError("subpixel-antialiased is not auto")
            image = Image.open(io.BytesIO(picture)).convert("RGB")
            if image.size != (PICTURE[0] * scale, PICTURE[1] * scale):
                raise RuntimeError(f"the picture is {image.size}")
            image.save(args.output / f"{smoothing}-{scale}x.png", optimize=True)
    record = {
        "chromium": harness.CHROMIUM_VERSION,
        "macos": platform.mac_ver()[0],
        "text": TEXT,
        "lines": lines(),
        "metrics": dict(zip(fonts(), measured, strict=True)),
    }
    text = json.dumps(record, indent=0, ensure_ascii=False)
    (args.output / "chromium.json").write_text(text.replace(",\n", ", ").replace("], ", "],\n") + "\n", encoding="utf-8")
    text = f'{{"chromium": "{harness.CHROMIUM_VERSION}", "macos": "{platform.mac_ver()[0]}"'
    for name, record in (("faces", faces), ("fallback", fallback)):
        found = record(args.chrome)
        if found != record(args.chrome):
            raise RuntimeError(f"two captures of the {name} differ")
        families = ",\n".join(f"{json.dumps(family)}: {json.dumps(kinds, ensure_ascii=False)}" for family, kinds in found.items())
        text += f', "{name}": {{\n{families}\n}}'
    (args.output / "faces.json").write_text(text + "}\n", encoding="utf-8")
    found = sizes(args.chrome)
    if found != sizes(args.chrome):
        raise RuntimeError("two captures of the sizes differ")
    rows = ",\n".join(json.dumps(row) for row in found)
    text = f'{{"chromium": "{harness.CHROMIUM_VERSION}", "macos": "{platform.mac_ver()[0]}", "sizes": [\n{rows}\n]}}\n'
    (args.output / "sizes.json").write_text(text, encoding="utf-8")
    print(f"{len(measured)} fonts, {len(SMOOTHING) * 2} pictures")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
