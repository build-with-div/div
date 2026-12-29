#!/usr/bin/env python3
"""Capture text widths and lines beside floats in pinned Chromium 147.

Two sets, each a list of boxes built from inline styles and Ahem text, whose
glyphs are squares:

* `widths`: how wide Ahem text is at several sizes and display scales, in
  shrink-to-fit boxes, in lines and beside floats. The advance of a glyph is
  not always a whole number of 64ths of a pixel, so the widths show where
  Chromium rounds. `web` loads Ahem with `@font-face`.
* `floats`: which room a line gets when a float starts between the top and the
  bottom of the line (CSS 2.2, section 9.5).

`crates/divui/tests/inline_gaps.rs` builds the same boxes in Div.

Run it where the pinned Linux Chrome has no network:
`unshare --user --map-root-user --net`, then bring `lo` up. Each capture runs
twice and must match.
"""

from __future__ import annotations

import argparse
import base64
import importlib.util
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import urllib.request

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
AHEM = ROOT / "crates/div-text/fonts/Ahem.ttf"
FIXTURES = ROOT / "tests/fidelity/fixtures/inline-gaps-v1"
WIDTH, HEIGHT = 1600, 900

SIZES = ["10", "12", "13", "15", "16", "17", "20", "24", "32"]
SCALES = [1, 1.25, 1.5, 2]
INLINE = "display:inline-block"
END = ["i", "display:inline-block;width:1px;height:1px", []]
FLOAT = ["span", "float:left;width:3px;height:1px", []]
WIDTHS = {
    "one": [INLINE, ["X"]],
    "seven": [INLINE, ["XXXXXXX"]],
    "hundred": [INLINE, ["X" * 100]],
    "cell": ["display:table", [["div", "display:table-row", [["div", "display:table-cell", ["XXXXXXX"]]]]]],
    "row": ["display:table-row", ["XXX", ["div", "", ["XXXXXXX"]]]],
    "row-alone": ["display:table-row", [["div", "", ["XXXXXXX"]]]],
    "float-fits": ["float:left", ["XXXXXXX"]],
    "flex-items": ["display:inline-flex", [["div", "", ["XXXXXXX"]], ["div", "", ["XXX"]]]],
    "words": [INLINE, ["XXX XXXX XX"]],
    "words-min": ["width:min-content", ["XXX XXXX XX"]],
    "min-first": ["width:min-content", ["XXXXXXXX X"]],
    "min-middle": ["width:min-content", ["X XXXXXXXX X"]],
    "line": ["", ["XXXXXXX", END]],
    "line-words": ["", ["XXX XXXX XX", END]],
    "wrapped": ["width:8em", ["XXX XXXX XX XXXXX", END]],
    "wrapped-a-unit-short": ["width:calc(8em - 0.015625px)", ["XXX XXXX XX XXXXX", END]],
    "wrapped-anywhere": ["width:4em;overflow-wrap:anywhere", ["XXXXXXXXX", END]],
    "wrapped-anywhere-spans": ["width:4em;overflow-wrap:anywhere",
                               [["span", "", ["XX"]], ["span", "", ["XXXXXXX"]], END]],
    "wrapped-box": ["width:8em", ["XXX", ["i", INLINE + ";width:5em;height:1em", []]]],
    "wrapped-box-after-spans": ["width:8em", [["span", "", ["XX"]], ["span", "", ["X"]],
                                              ["i", INLINE + ";width:5em;height:1em", []]]],
    "boxes-alone": ["width:6em;line-height:1.5", [["i", INLINE + ";width:2em;height:1em", []],
                                                  ["i", INLINE + ";width:3em;height:1.25em", []],
                                                  ["i", INLINE + ";width:4em;height:0.5em", []]]],
    "wrapped-after-box": ["width:8em", [["i", INLINE + ";width:5em;height:1em", []], "XXX"]],
    "wrapped-at-newline": ["width:8em;white-space:pre-line", ["XXX XXXX\nXX XXXXX\nX", END]],
    "wrapped-spans": ["width:8em", [["span", "", ["XXX"]], " ", ["span", "", ["XXXX"]], " ",
                                    ["span", "", ["XX"]], " ", ["span", "", ["XXXXX"]]]],
    "spans": [INLINE, [["span", "", ["XXX"]], ["span", "", ["XXXX"]]]],
    "spans-spaced": ["", [["span", "", ["XXX"]], " ", ["span", "", ["XXXX"]], " ", ["span", "", ["XX"]]]],
    "space-in-span": ["", [["span", "", ["XXX "]], ["span", "", ["XXXX "]], ["span", "", ["XX"]]]],
    "padded-span": ["", ["XXX", ["span", "padding:0 3px", ["XXXXXXX"]], "X", END]],
    "after-float": ["", [FLOAT, ["span", "", ["XXXX"]], END]],
    "after-float-words": ["", [FLOAT, "XXX XX", END]],
    "after-float-spans": ["", [FLOAT, ["span", "", ["XXX"]], " ", ["span", "", ["XX"]], END]],
    "float-in-text": ["", ["XXX", FLOAT, "XX", END]],
    "space-before-break": ["", [["span", "", ["XX "]], ["br", "", []], " ", ["span", "", ["X"]]]],
    "spaces-before-break": ["", ["XXX ", ["br", "", []], " X"]],
    "space-before-nowrap": ["", ["XXX ", ["span", "white-space:nowrap", ["XXXX"]], " XX", END]],
    "wrapped-trailing-space": ["width:8em;text-align:right", [["span", "", ["XXX XXXX XXXXX "]]]],
    "hanging-spaces": ["width:20em;text-align:right;white-space:pre-wrap", [["span", "", ["XXX  "]]]],
    "hanging-spaces-overflow": ["width:4em;text-align:right;white-space:pre-wrap",
                                [["span", "", ["XXX   "]]]],
    "hanging-spaces-overflow-wrapped": ["width:4em;text-align:right;white-space:pre-wrap",
                                        [["span", "", ["XXX   "]], ["span", "", ["XX    XXX"]]]],
    "hanging-spaces-overflow-newline": ["width:4em;text-align:right;white-space:pre-wrap",
                                        [["span", "", ["XXX   \n"]], ["span", "", ["X"]]]],
    "hanging-spaces-newline": ["width:20em;text-align:right;white-space:pre-wrap",
                               [["span", "", ["XXX  \nX"]]]],
    "hanging-spaces-wrapped": ["width:8em;text-align:right;white-space:pre-wrap",
                               [["span", "", ["XXX  "]], ["span", "", ["XXXX   "]], ["span", "", ["XX"]]]],
    "pre": [INLINE + ";white-space:pre", ["XX  XXX "]],
    "nowrap": [INLINE + ";white-space:nowrap", ["XXX XXXX"]],
    "spaced-letters": [INLINE + ";letter-spacing:1px", ["XXXXXXX"]],
    "right": ["text-align:right;width:20em", [["span", "", ["XXXXXXX"]]]],
    "center": ["text-align:center;width:20em", [["span", "", ["XXXXXXX"]]]],
    "hyphen": ["width:5em", [["span", "", ["XXX\u00adXXX"]]]],
    "hyphen-center": ["width:5em;text-align:center", [["span", "", ["XXX\u00adXXX"]]]],
    "hyphen-right": ["width:5em;text-align:right", [["span", "", ["XXX\u00adXXX"]]]],
    "hyphen-a-unit-short": ["width:calc(4em - 0.015625px)", [["span", "", ["XXX\u00adXXX"]], END]],
    "hyphen-or-space": ["width:6em", [["span", "", ["X XXX\u00adXXX"]], END]],
    "hyphen-or-space-a-unit-short": ["width:calc(6em - 0.015625px)", [["span", "", ["X XXX\u00adXXX"]], END]],
    "hyphen-or-space-two-units-short": ["width:calc(6em - 0.03125px)", [["span", "", ["X XXX\u00adXXX"]], END]],
    "hyphen-narrow": ["width:2em", [["span", "", ["XXX\u00adXXX\u00adX X"]], END]],
    "hyphen-narrow-newline": ["width:2em;white-space:pre-line", [["span", "", ["XXX\u00adXXX\nX"]], END]],
    "hyphen-just-fits": ["width:4em", [["span", "", ["XXX\u00adXXX"]], END]],
}


def floating(side: str, width: int, height: int, clear: bool = False) -> list:
    more = f";clear:{side}" if clear else ""
    return ["div", f"float:{side};width:{width}px;height:{height}px{more}", []]


def words(*texts: str) -> list:
    out: list = []
    for text in texts:
        out += ([" "] if out else []) + [["span", "", [text]]]
    return out


def block(style: str, content: list) -> list:
    return ["div", style, content]


def item(text: str) -> list:
    return [["span", "", [text]]]


def atomic(width: int, height: int = 20) -> list:
    return ["span", f"display:inline-block;width:{width}px;height:{height}px;vertical-align:top", []]


LEFT = [floating("left", 40, 10), floating("left", 100, 30, True)]
RIGHT = [floating("right", 40, 10), floating("right", 100, 30, True)]
LOWER = [floating("left", 40, 30), floating("left", 100, 40, True)]
FIVE = words("XX", "XX", "XX", "XX", "XX")
TALL = ["span", "font-size:40px;line-height:40px", ["X"]]
FLOATS = {
    "left": ["", LEFT + [block("", words("XX"))]],
    "left-center": ["", LEFT + [block("text-align:center", words("XX"))]],
    "right-end": ["", RIGHT + [block("text-align:right", words("XX"))]],
    "right-start": ["", RIGHT + [block("", words("XX"))]],
    "right-center": ["", RIGHT + [block("text-align:center", words("XX"))]],
    "word-too-wide": ["", LEFT + [block("", words("XXXXXXX"))]],
    "word-too-wide-right": ["", RIGHT + [block("", words("XXXXXXX"))]],
    "word-then-more": ["", LEFT + [block("", words("XXXXXXX", "XX", "XX"))]],
    "breaks-again": ["", LEFT + [block("", FIVE)]],
    "breaks-again-right": ["", RIGHT + [block("", FIVE)]],
    "breaks-again-plain": ["", LEFT + [block("", ["XX XX XX XX XX", END])]],
    "justified": ["", LEFT + [block("text-align:justify", FIVE)]],
    "second-line": ["", LOWER + [block("", FIVE + [" "] + FIVE)]],
    "inline-floats": ["", LEFT + words("XX", "XX", "XX")],
    "float-after-text": ["", words("XX") + [floating("left", 100, 30)] + words("XX")],
    "float-after-wide-text": ["", words("XXXXXXX") + [floating("left", 100, 30)] + words("XX")],
    "float-inside-line": ["", [floating("left", 40, 10)] + words("XX", "XX")
                          + [floating("left", 100, 30, True)] + words("XX")],
    "float-after-wide-line": ["", [floating("left", 40, 10)] + words("XXXXXXX")
                              + [floating("left", 100, 30, True)] + words("XX")],
    "clear-right-inside-line": ["", [floating("right", 40, 10)] + words("XX", "XX")
                                + [floating("right", 60, 30, True)] + words("XX")],
    "clear-at-line-top": ["", [floating("left", 40, 20)] + words("XX") + [["br", "", []]]
                          + words("XX") + [floating("left", 100, 30, True)] + words("XX")],
    "no-room-beside-float": ["", [floating("left", 60, 30)] + words("XX")
                             + [floating("left", 120, 30)] + words("XX")],
    "room-beside-float": ["", [floating("left", 40, 30)] + words("XX")
                          + [floating("left", 60, 30)] + words("XX")],
    "after-block-wide-text": ["", [block("height:5px", [])] + words("XXXXXXX")
                              + [floating("left", 100, 30)] + words("XX")],
    "after-block-inside-line": ["", [block("height:5px", []), floating("left", 40, 10)]
                                + words("XX", "XX") + [floating("left", 100, 30, True)] + words("XX")],
    "below-an-earlier-float": ["", LEFT + [block("height:1px", []), "XX ", floating("right", 50, 25),
                                           "XX XX XX", END]],
    "earlier-float-in-same-text": ["", LEFT + ["XX ", floating("right", 50, 25), "XX XX XX", END]],
    "float-fits-over-space": ["", ["XX XX ", floating("left", 100, 25), "XX XX XX", END]],
    "float-over-space-too-wide": ["", ["XX XX ", floating("left", 101, 25), "XX XX XX", END]],
    "float-over-preserved-space": ["white-space:pre-wrap",
                                   ["XX XX ", floating("left", 100, 25), "XX XX XX", END]],
    "float-fits-over-space-after-block": ["", [block("height:5px", []), "XX XX ",
                                               floating("left", 100, 25), "XX XX XX", END]],
    "float-in-word": ["", ["X XX", floating("left", 60, 30), "XXXXX XX", END]],
    "float-with-negative-margin": ["", [
        "XX XX ", ["div", "float:left;width:80px;height:25px;margin-right:-60px", []], "XX XX XX", END]],
    "word-over-elements": ["width:160px", item("XXXXXXX") + item("XX")],
    "word-over-elements-moves": ["width:160px", ["XX "] + item("XXXX") + item("XXX")],
    "word-over-comma": ["width:160px", ["XX "] + item("XXXXX") + [", XX"]],
    "word-over-padding": ["width:160px", ["XX ", ["b", "padding:0 2px", ["XXX"]], "XXX XX", END]],
    "word-over-after-atomic": ["width:160px", [atomic(40), "XX"] + item("XXXX") + item("X")],
    "word-over-min-content": ["width:min-content", ["X"] + item("XX") + item("XXX") + [" X", END]],
    "word-over-nowrap": ["width:160px", ["X ", ["b", "white-space:nowrap", ["XX XX"]], "XXX", END]],
    "word-over-break-word": ["width:160px;overflow-wrap:break-word",
                             ["X "] + item("XXXXX") + item("XXXXX")],
    "word-over-then-space": ["width:160px", ["XXXXXX"] + item("XXXX ") + item("XX")],
    "word-over-no-break-space": ["width:160px", ["X XX\u00a0"] + item("XXXX") + [" X", END]],
    "word-over-no-break-space-alone": ["width:160px", ["XX\u00a0"] + item("XXXXXXX") + [" X", END]],
    "word-over-no-break-space-inside": ["width:160px", ["X XX"] + item("\u00a0XXXX") + [" X", END]],
    "word-over-no-break-space-break-word": ["width:160px;overflow-wrap:break-word",
                                            ["XX\u00a0"] + item("XXXXXXX") + [" X", END]],
    "word-over-anywhere-then-normal": ["width:160px;overflow-wrap:anywhere", [
        "XX ", *item("XXXX"), ["span", "overflow-wrap:normal", ["XXXXXX"]], " X", END]],
    "word-over-break-all-then-normal": ["width:160px", [
        "XX ", ["span", "word-break:break-all", ["XXXXX"]], *item("XXXX"), " X", END]],
    "word-over-normal-then-break-all": ["width:160px", [
        "XX ", *item("XXXXX"), ["span", "word-break:break-all", ["XXXX"]], " X", END]],
    "word-over-normal-then-nowrap": ["width:160px", [
        "XX ", *item("XXXXX"), ["span", "white-space:nowrap", ["XXXX"]], " X", END]],
    "tall-word": ["", LOWER + [block("", words("XX") + [" ", TALL, " "] + words("XX"))]],
    "tall-word-drops": ["", LOWER + [block("", words("XX", "XX") + [" ", TALL])]],
    "nowrap": ["", LEFT + [block("white-space:nowrap", FIVE)]],
    "nowrap-short": ["", LEFT + [block("white-space:nowrap", words("XX", "XX", "XX"))]],
    "pre": ["", LEFT + [block("white-space:pre", ["XX XX", END, "\nXX", END])]],
    "rtl": ["direction:rtl", LEFT + [block("", words("XX", "XX"))]],
    "rtl-right": ["direction:rtl", RIGHT + [block("", words("XX", "XX"))]],
    "indent": ["", LEFT + [block("text-indent:20px", words("XX", "XX", "XX"))]],
    "indent-too-wide": ["", LEFT + [block("text-indent:20px", words("XXXXX"))]],
    "break-all": ["", LEFT + [block("word-break:break-all", ["XXXXXXXXXXXX", END])]],
    "break-word": ["", LEFT + [block("overflow-wrap:break-word", ["XXXXXXXXXXXX", END])]],
    "forced-break": ["", LEFT + [block("", words("XX") + [["br", "", []]] + words("XX"))]],
    "atomic": ["", LEFT + [block("", [atomic(40), " ", atomic(40), " ", atomic(40), " ", atomic(40)])]],
    "atomic-too-wide": ["", LEFT + [block("", [atomic(140)])]],
    "atomic-with-text": ["", LEFT + [block("", words("XX", "XX") + [" ", atomic(40), " "] + words("XX"))]],
    "tall-atomic": ["", LOWER + [block("", words("XX") + [" ", atomic(40, 40), " "] + words("XX"))]],
    "tall-atomic-drops": ["", LOWER + [block("", words("XX", "XX") + [" ", atomic(40, 40)])]],
    "small-lines": ["", LEFT + [block("font-size:10px;line-height:8px", words("XX", "XX"))]],
    "starts-at-line-end": ["", [floating("left", 40, 20), floating("left", 100, 30, True),
                                block("", FIVE)]],
    "both-sides": ["", [floating("left", 40, 10), floating("left", 60, 30, True),
                        floating("right", 30, 5), floating("right", 70, 30, True), block("", FIVE)]],
    "no-room": ["", [floating("left", 40, 10), floating("left", 200, 30, True),
                     block("", words("XX"))]],
    "no-room-no-text": ["", [floating("left", 40, 10), floating("left", 200, 30, True),
                             block("", [["span", "padding:0 2px", []]])]],
    "crossing": ["", [floating("left", 40, 10), floating("left", 120, 30, True),
                      floating("right", 120, 40), block("", words("XX"))]],
    "three-steps": ["", [floating("left", 20, 5), floating("left", 60, 5, True),
                         floating("left", 120, 20, True), block("", words("XX", "XX", "XX"))]],
    "after-a-block": ["", [block("height:15px", []), *LEFT, block("", FIVE)]],
    "in-vertical-text": ["writing-mode:vertical-rl;height:200px;width:120px",
                         [["div", "float:left;inline-size:40px;block-size:10px", []],
                          ["div", "float:left;clear:left;inline-size:100px;block-size:30px", []],
                          block("", FIVE)]],
}
MEASURE = """
Array.from(document.querySelectorAll("[data-box]"), box => {
  const rect = r => [r.left, r.top, r.width, r.height];
  const at = box.getBoundingClientRect();
  const inside = r => [r[0] - at.left, r[1] - at.top, r[2], r[3]];
  return [box.dataset.box, rect(at).slice(2),
          Array.from(box.querySelectorAll("*"), child => inside(rect(child.getBoundingClientRect())))];
})
"""


def markup(content: list) -> str:
    out = ""
    for part in content:
        if isinstance(part, str):
            out += part
        else:
            tag, style, inner = part
            given = f' style="{style}"' if style else ""
            out += f"<{tag}{given}>" + ("" if tag == "br" else f"{markup(inner)}</{tag}>")
    return out


class Chrome:
    """Headless Linux Chrome over CDP, at a real display scale."""

    def __init__(self, chrome: Path, scale: float):
        spec = importlib.util.spec_from_file_location("run_all_pixel_comparisons", offsets.HARNESS)
        self.harness = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.harness)
        self.chrome, self.scale = chrome, scale
        self.profile = tempfile.mkdtemp(prefix="div-inline-gaps-")
        self.process = self.client = None

    def __enter__(self) -> "Chrome":
        h = self.harness
        flags, override = h.device_scale_launch(WIDTH, HEIGHT, self.scale)
        self.process = subprocess.Popen(
            [str(self.chrome), "--headless", "--disable-gpu", "--no-sandbox", "--no-first-run",
             "--no-default-browser-check", "--disable-background-networking",
             "--disable-component-update", "--remote-debugging-port=0",
             f"--user-data-dir={self.profile}", *flags, "about:blank"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
        port = h._wait_for_devtools_endpoint(self.profile, self.process, timeout=30)
        self.client = h._CdpWebSocket(h._page_websocket_url(port, timeout=30))
        self.client.command("Page.enable")
        self.client.command("Emulation.setDeviceMetricsOverride", override)
        product = self.client.command("Browser.getVersion").get("product", "")
        if offsets.CHROMIUM_VERSION not in product:
            raise SystemExit(f"unexpected browser version: {product}")
        return self

    def evaluate(self, expression: str):
        answer = self.client.command("Runtime.evaluate", {
            "expression": expression, "awaitPromise": True, "returnByValue": True})
        if "exceptionDetails" in answer:
            raise RuntimeError(json.dumps(answer["exceptionDetails"])[:500])
        return answer["result"].get("value")

    def measure(self, page: Path) -> list:
        url = "file:" + urllib.request.pathname2url(str(page.resolve()))
        self.client.command("Page.navigate", {"url": url})
        self.evaluate("new Promise(done => { if (document.readyState === 'complete') done();"
                      " else addEventListener('load', done, {once: true}); })")
        if self.evaluate("document.fonts.load('10px Ahem').then(f => f.length)") != 1:
            raise RuntimeError("Ahem did not load")
        view = self.evaluate("[location.href.split('/').pop(), innerWidth, devicePixelRatio]")
        if view != [page.name, WIDTH, self.scale]:
            raise RuntimeError(f"the page or viewport is wrong: {view}")
        return self.evaluate(MEASURE)

    def __exit__(self, *_exc) -> None:
        if self.client is not None:
            self.harness._close_chromium_client(self.client)
        if self.process is not None:
            try:
                os.killpg(self.process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            self.process.wait(timeout=10)
        shutil.rmtree(self.profile, ignore_errors=True)


def write_page(page: Path, boxes: str) -> None:
    font = base64.b64encode(AHEM.read_bytes()).decode()
    page.write_text(
        "<!DOCTYPE html><meta charset=utf-8><style>@font-face{font-family:Ahem;src:url("
        f"data:font/ttf;base64,{font})}}body{{margin:0;overflow:hidden}}</style>{boxes}", encoding="utf-8")


def pages(name: str) -> dict[str, tuple[str, dict]]:
    """Page name to (base style, boxes)."""
    if name == "floats":
        return {"20": ("font:20px/20px Ahem;display:flow-root;width:200px", FLOATS)}
    return {size: (f"font:{size}px/1 Ahem", WIDTHS) for size in SIZES}


def record(chrome: Path, directory: Path, name: str) -> dict:
    result = {}
    for scale in (SCALES if name == "widths" else [1]):
        with Chrome(chrome, scale) as browser:
            for size, (base, boxes) in pages(name).items():
                page = directory / f"{name}-{size}.html"
                # A flow root around each box keeps its floats to itself.
                write_page(page, "".join(
                    f'<div style="display:flow-root"><div data-box="{box}" style="{base};{style}">'
                    f"{markup(content)}</div></div>" for box, (style, content) in boxes.items()))
                result[f"{size}@{scale:g}"] = {
                    box: [size_, inside] for box, size_, inside in browser.measure(page)}
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--set", choices=("widths", "floats"), required=True)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    output = args.output or FIXTURES / f"{args.set}-linux.json"
    with tempfile.TemporaryDirectory(prefix="div-inline-gaps-") as name:
        runs = [record(args.chrome, Path(name), args.set) for _ in range(2)]
    if runs[0] != runs[1]:
        raise RuntimeError("two captures differ")
    page_boxes = pages(args.set)
    first = next(iter(page_boxes.values()))
    document = {
        "chromium": offsets.CHROMIUM_VERSION, "platform": "linux",
        "method": "headless CDP, --force-device-scale-factor above 1, Ahem from @font-face, "
                  "two equal captures",
        "record": "pages are named size@scale; each box: [width, height], then [left, top, width, "
                  "height] of each element in it, in tree order, from the box's corner",
        "base": {size: base for size, (base, _) in page_boxes.items()},
        "boxes": {box: {"style": style, "content": content}
                  for box, (style, content) in first[1].items()},
        "pages": runs[0],
    }
    lines = [f" {json.dumps(key)}: {json.dumps(value)}" for key, value in document.items()
             if key not in ("boxes", "pages")]
    for key in ("boxes", "pages"):
        rows = ",\n".join(f"  {json.dumps(name)}: " + (
            json.dumps(value) if key == "boxes" else "{\n" + ",\n".join(
                f"   {json.dumps(box)}: {json.dumps(found)}" for box, found in value.items()) + "\n  }")
            for name, value in document[key].items())
        lines.append(f' "{key}": {{\n{rows}\n }}')
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text("{\n" + ",\n".join(lines) + "\n}\n", encoding="utf-8", newline="\n")
    print(f"wrote {output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
