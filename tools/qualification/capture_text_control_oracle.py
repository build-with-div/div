#!/usr/bin/env python3
"""Capture where pinned Chromium 147 puts text, caret and selection in text
controls, and how the mouse and the arrow keys move them.

Every control uses the bundled Ahem font, whose glyphs are one em squares, so
positions are whole pixels on each platform. The control's border box starts
at (20, 20). Text is blue, the caret red and the page white.

Steps:

- `["click", x, y, count, shift]`: press and release `count` times at a point
  relative to the border box.
- `["drag", x, y, x2, y2, count]`: press (after `count - 1` clicks), move, release.
- `["key", name]`, `["type", text]`: as in the text-entry capture.
- `["select", start, end, direction]`, `["value", text]`, `["blur"]`, `["focus"]`.
- `["scroll", left, top]`: set `scrollLeft` and `scrollTop`.
- `["shot"]`: no input; also record what is painted.

Each record holds the value's selection, the scroll offsets, and the scroll
and client sizes. A `shot` adds, for the control's padding box, each colour
that covers at least one whole pixel row or column run, with its bounding box
`[x, y, width, height]` relative to the border box and its pixel count.
"""

from __future__ import annotations

import argparse
import base64
import json
from pathlib import Path
import shutil
import struct
import sys
import tempfile
import zlib

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402
import capture_text_entry_oracle as entry  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/text-control-v1/chromium-linux.json"
FONT = ROOT / "crates/div-text/fonts/Ahem.ttf"

BASE = "width:100px;height:40px;padding:3px;border:2px solid #000;"
AREA = "width:100px;height:60px;padding:3px;border:2px solid #000;"


def field(value="", css="", **attributes):
    return {"tag": "input", "css": BASE + css, "attributes": attributes, "value": value}


def area(value="", css="", **attributes):
    return {"tag": "textarea", "css": AREA + css, "attributes": attributes, "value": value}


def click(x, y, count=1, shift=False):
    return ["click", x, y, count, shift]


SHOT = ["shot"]
# The first character of a control's text starts 5px in; an input's line is
# centred in its content box.
WORDS = "foo bar  baz-qux"
LINES = "ab\ncdef\n\nghi jkl mno pqr"


def scenarios() -> dict:
    out = {}
    out["input_click"] = [field("abcdef"), [
        click(5 + x, 25) for x in (0, 4, 5, 6, 14, 16, 59, 61, 95)] + [
        click(1, 25), click(30, 2), click(30, 46), click(30, 25, 1, True), click(6, 25, 1, True)]]
    out["input_type_scrolls"] = [field(""), [
        SHOT, ["type", "abcdefghi"], ["type", "j"], SHOT, ["type", "k"], SHOT, ["type", "lmnopqrst"],
        SHOT, ["key", "ArrowLeft"], ["key", "Home"], SHOT, ["key", "End"], ["select", 5, 5, "none"],
        ["key", "ArrowRight"], ["key", "ArrowLeft"], ["key", "ArrowLeft"], click(50, 25),
        ["key", "End"], click(7, 25), ["key", "ArrowLeft"], ["key", "Backspace"], ["key", "End"],
        ["key", "Backspace"], ["blur"], SHOT, ["focus"], SHOT]]
    out["input_scroll_set"] = [field("abcdefghijklmnopqrst"), [
        ["scroll", 30, 0], SHOT, click(5, 25), ["scroll", 500, 0], ["value", "abc"], SHOT]]
    out["input_selection"] = [field("abcdefghijklmnopqrst"), [
        ["select", 1, 3, "forward"], SHOT, ["key", "Shift+End"], SHOT, ["blur"], SHOT]]
    out["input_drag"] = [field("abcdef"), [
        ["drag", 16, 25, 47, 25, 1], SHOT, click(95, 25), ["drag", 47, 25, 16, 25, 1], click(95, 25),
        ["drag", 16, 25, 200, 25, 1], click(95, 25), ["drag", 47, 25, -10, 80, 1], click(95, 25),
        ["drag", 47, 25, 30, 47, 1], click(95, 25), ["drag", 47, 25, 30, 3, 1]]]
    # A press on the selection leaves it until the button is released.
    out["input_press_selection"] = [field("abcdef"), [["select", 1, 4, "none"], click(37, 25)]]
    out["input_readonly"] = [field("abcdef", readonly=""), [
        SHOT, ["type", "x"], click(27, 25), ["key", "ArrowRight"], ["key", "Shift+End"], SHOT]]
    out["area_readonly"] = [area("ab\ncd", readonly=""), [SHOT, click(16, 6), ["key", "ArrowDown"]]]
    out["area_outside"] = [area("ab\ncd"), [
        click(16, 3), click(66, 3), click(16, 30), click(16, 60), click(66, 60),
        ["drag", 16, 6, 16, 60, 1], click(66, 60), ["drag", 16, 16, 16, 2, 1]]]
    out["input_password_words"] = [field("ab cd", type="password"), [
        click(17, 25, 2), ["key", "Home"], ["key", "Ctrl+ArrowRight"], ["key", "Ctrl+ArrowLeft"]]]
    out["input_word_keys"] = [field(WORDS, "width:200px;"), [["key", "Home"]]
        + [["key", "Ctrl+ArrowRight"]] * 6 + [["key", "Ctrl+ArrowLeft"]] * 6 + [
        ["key", "Ctrl+Shift+ArrowRight"], ["key", "Ctrl+Delete"], ["key", "End"],
        ["key", "Ctrl+Backspace"], ["key", "Ctrl+Backspace"], ["key", "Ctrl+Backspace"],
        ["key", "Home"], ["key", "Ctrl+Delete"]]]
    out["area_word_keys"] = [area("foo  bar\n\nbaz."), [["key", "Ctrl+Home"]]
        + [["key", "Ctrl+ArrowRight"]] * 6 + [["key", "Ctrl+ArrowLeft"]] * 6]
    out["input_words"] = [field(WORDS, "width:200px;"), [
        click(17, 25, 2), click(37, 25, 2), click(57, 25, 2), click(87, 25, 2), click(105, 25, 2),
        click(130, 25, 2), click(190, 25, 2), click(57, 25, 3), ["drag", 57, 25, 17, 25, 2],
        ["drag", 17, 25, 57, 25, 2], ["drag", 17, 25, 107, 25, 2], ["drag", 57, 25, 17, 25, 3],
        click(57, 25, 2), click(150, 25, 1, True)]]
    out["input_click_rows"] = [field("abcdef"), [
        click(30, 6), click(30, 15), click(30, 19), click(30, 20), click(30, 29), click(30, 30),
        click(30, 40), ["drag", 30, 25, 30, 12, 1], click(95, 25), ["drag", 30, 25, 40, 38, 1]]]
    out["input_word_halves"] = [field(WORDS, "width:200px;"), [
        click(34, 25, 2), click(44, 25, 2), click(74, 25, 2), click(6, 25, 1, True), click(77, 25, 4)]]
    out["input_vertical_keys"] = [field("abcdef"), [
        step for key in ("ArrowUp", "ArrowDown", "Shift+ArrowUp", "Shift+ArrowDown", "Ctrl+ArrowUp",
                         "Ctrl+ArrowDown", "PageUp", "PageDown", "Ctrl+Home", "Ctrl+Shift+End")
        for step in (["select", 3, 3, "none"], ["key", key])]]
    out["area_paragraph_keys"] = [area("abcd efghi jklmn\nab\n\ncdefg", "height:100px;"), [
        ["select", 12, 12, "none"], ["key", "Ctrl+ArrowUp"], ["key", "Ctrl+ArrowDown"],
        ["key", "Ctrl+ArrowDown"], ["key", "Ctrl+Shift+ArrowUp"], ["key", "PageDown"], ["key", "PageUp"]]]
    out["area_word_lines"] = [area("ab  \n cd\n\nef"), [["key", "Ctrl+Home"]]
        + [["key", "Ctrl+ArrowRight"]] * 8 + [["key", "Ctrl+ArrowLeft"]] * 3
        + [["select", 9, 9, "none"]] + [["key", "Ctrl+ArrowLeft"]] * 6]
    tall = "\n".join("abcdefghijklmnopqrstuvwxyz")
    out["area_focus_reveal"] = [area(tall), [
        ["key", "Ctrl+Home"], ["blur"], ["select", 26, 26, "none"], ["focus"], ["blur"],
        ["scroll", 0, 0], ["select", 12, 12, "none"], ["focus"], ["select", 40, 40, "none"],
        ["key", "ArrowRight"], ["blur"], ["scroll", 0, 0], ["focus"]]]
    out["input_focus_reveal"] = [field("abcdefghijklmnopqrstuvwxyzabcdefghijklmn"), [
        ["blur"], ["select", 20, 20, "none"], ["focus"], ["blur"], ["select", 5, 5, "none"], ["focus"],
        ["select", 2, 25, "forward"], ["blur"], ["focus"], ["select", 2, 25, "backward"], ["blur"],
        ["focus"]]]
    out["input_drop"] = [field("abcdef"), [
        ["select", 1, 3, "none"], ["drag", 20, 25, 57, 25, 1], ["drag", 50, 25, 7, 25, 1],
        ["key", "Ctrl+z"], ["key", "Ctrl+z"], ["select", 1, 5, "none"], ["drag", 20, 25, 40, 25, 1],
        click(95, 25), ["select", 1, 5, "none"], ["drag", 20, 25, 22, 25, 1]]]
    for height in (24, 100):
        out[f"area_pages_{height}"] = [area(tall, f"height:{height}px;"), [
            ["key", "Ctrl+Home"], ["key", "PageDown"], ["key", "PageDown"], ["key", "PageUp"],
            ["key", "ArrowDown"], ["key", "Shift+PageUp"]]]
    for align in ("center", "right"):
        out[f"input_{align}"] = [field("abc", f"text-align:{align};"), [
            SHOT, click(50, 25), ["type", "defghijkl"], SHOT, ["key", "Home"], SHOT]]
    out["input_rtl"] = [field("abc", "direction:rtl;"), [
        SHOT, click(80, 25), ["key", "Home"], ["key", "ArrowLeft"], ["key", "ArrowRight"],
        ["type", "defghijkl"], SHOT, ["key", "Home"], SHOT, ["key", "End"]]]
    out["input_placeholder"] = [field("", placeholder="abcdefghijklmno"), [SHOT, ["type", "x"], SHOT]]
    out["input_password"] = [field("abcdef", type="password"), [
        ["select", 2, 2, "none"], ["key", "Ctrl+a"], ["blur"]]]
    out["input_line_height"] = [field("abc", "line-height:24px;"), [
        SHOT, ["select", 0, 2, "none"], SHOT]]
    out["input_spacing"] = [field("abcd", "letter-spacing:5px;"), [
        SHOT, click(20, 25), click(28, 25), click(47, 25), ["select", 1, 3, "none"], SHOT]]
    out["input_default_caret"] = [field("ab", "caret-color:auto;"), [SHOT]]
    out["input_transform"] = [field("abc", "text-transform:uppercase;text-indent:20px;"), [
        SHOT, click(30, 25)]]
    out["input_short"] = [field("abc", "height:6px;"), [SHOT]]

    out["area_lines"] = [area(LINES), [
        SHOT] + [click(5 + x, 6 + y) for y in (0, 10, 20, 30, 40, 48) for x in (0, 16, 60)] + [
        ["key", "ArrowUp"], ["key", "ArrowUp"], ["key", "ArrowUp"], ["key", "ArrowUp"],
        ["key", "ArrowUp"], ["key", "ArrowDown"], ["key", "ArrowDown"], ["key", "ArrowDown"],
        ["key", "ArrowDown"], ["key", "ArrowDown"], ["key", "ArrowDown"]]]
    out["area_goal_column"] = [area("abcdefgh\nab\nabcdefgh"), [
        ["select", 6, 6, "none"], ["key", "ArrowDown"], ["key", "ArrowDown"], ["key", "ArrowUp"],
        ["key", "ArrowUp"], ["key", "ArrowUp"], ["key", "ArrowDown"], ["key", "Shift+ArrowDown"],
        ["key", "Shift+ArrowDown"], ["key", "Shift+ArrowDown"], ["key", "ArrowUp"],
        ["key", "Shift+ArrowUp"], ["key", "ArrowDown"]]]
    out["area_home_end"] = [area(LINES), [
        ["select", 14, 14, "none"], ["key", "Home"], ["key", "End"], ["key", "End"], ["key", "ArrowRight"],
        ["key", "Home"], ["key", "ArrowLeft"], ["key", "Shift+Home"], ["key", "Ctrl+Home"],
        ["key", "Ctrl+End"], ["key", "Ctrl+Shift+Home"], ["select", 4, 4, "none"], ["key", "End"],
        ["key", "ArrowDown"]]]
    out["area_wrap"] = [area("aaaa bbbbb ccc    ddd eeeeeeeeeeeeeee f\n\n"), [
        SHOT, click(5, 16), click(104, 6), SHOT, ["key", "ArrowDown"], click(104, 26),
        ["select", 11, 11, "none"], SHOT, ["select", 10, 10, "none"], SHOT]]
    out["area_wrap_scrollbar"] = [area("aaaa bbbbb ccc    ddd eeeeeeeeeeeeeee f\n\n", "width:115px;overflow-y:scroll;"), [
        SHOT, click(5, 16)]]
    out["area_type_scrolls"] = [area(""), [
        SHOT, ["type", "abc"], ["key", "Enter"], ["key", "Enter"], SHOT, ["type", "d"], ["key", "Enter"],
        ["key", "Enter"], ["key", "Enter"], SHOT, ["key", "Enter"], ["type", "xy"], SHOT,
        ["key", "ArrowUp"], ["key", "ArrowUp"], ["key", "ArrowUp"], ["key", "ArrowUp"], ["key", "ArrowUp"],
        ["key", "ArrowUp"], ["key", "ArrowUp"], ["key", "Ctrl+End"], ["scroll", 0, 5], SHOT,
        ["type", "z"], ["blur"]]]
    out["area_wrap_off"] = [area("abcdefghijklmnopqrst\nabc", wrap="off"), [
        SHOT, ["key", "Ctrl+Home"], ["key", "End"], SHOT, ["key", "ArrowDown"]]]
    out["area_selection"] = [area("ab\ncdef\n\nghi"), [
        ["select", 1, 9, "forward"], SHOT, ["select", 0, 12, "backward"], SHOT, ["key", "ArrowLeft"],
        ["drag", 16, 6, 26, 26, 1], ["drag", 16, 16, 7, 38, 1], ["blur"], SHOT]]
    out["area_words"] = [area("foo bar\nbaz qux\n\nend"), [
        click(17, 6, 2), click(57, 6, 2), click(95, 6, 2), click(17, 6, 3), click(17, 16, 3),
        click(17, 26, 3), click(17, 36, 3), ["drag", 17, 6, 17, 16, 3], ["drag", 57, 16, 17, 6, 2]]]
    out["area_line_height"] = [area("ab\ncd", "line-height:18px;"), [
        SHOT, ["select", 1, 4, "none"], SHOT, click(16, 24)]]
    out["area_align"] = [area("ab\nabcd", "text-align:right;"), [
        SHOT, ["key", "ArrowUp"], SHOT, click(90, 6)]]
    out["area_tab"] = [area("a\tb\n\tc"), [SHOT, click(48, 6), click(80, 6), ["key", "ArrowLeft"]]]
    out["area_placeholder"] = [area("", placeholder="abc def ghi jkl\nmno"), [SHOT, ["type", "x"], SHOT]]
    out["area_pages"] = [area("\n".join("abcdefghijklmnop")), [
        ["key", "Ctrl+Home"], ["key", "PageDown"], ["key", "PageDown"], ["key", "PageUp"],
        ["key", "Shift+PageDown"], ["key", "Ctrl+End"], ["key", "PageUp"]]]
    out["area_empty"] = [area("", "height:20px;"), [SHOT, ["key", "Enter"], SHOT]]
    out["area_overflow_hidden"] = [area("\n".join("abcdefgh"), "overflow:hidden;"), [
        SHOT, ["key", "Ctrl+Home"], ["key", "Ctrl+End"]]]
    # The caret is at the end, out of view, when the pointer brings the focus.
    out["area_press_far_from_caret"] = [area("\n".join("abcdefghijklmnop")), [
        ["key", "Ctrl+End"], ["blur"], ["scroll", 0, 0], click(5, 16), ["key", "Ctrl+End"], ["blur"],
        ["scroll", 0, 25], click(5, 16), ["key", "Ctrl+End"], ["blur"], ["scroll", 0, 0],
        ["drag", 5, 16, 8, 36, 1], ["key", "Ctrl+End"], ["blur"], ["scroll", 0, 0], ["focus"]]]
    out["input_press_far_from_caret"] = [field("abcdefghijklmnopqrst"), [
        ["key", "End"], ["blur"], click(30, 25), ["key", "End"], ["blur"], click(30, 25, 2),
        ["key", "End"], ["blur"], ["focus"], ["blur"], click(30, 25, 3)]]
    # Presses on a line that is only partly in view, and on long paragraphs.
    out["area_press_at_edge"] = [area("ab\nabcdefghijklmnopqrst uvwxyz\n" * 5), [
        ["scroll", 0, 5], click(16, 6), ["scroll", 0, 5], click(16, 64), ["scroll", 0, 5],
        click(16, 64, 2), ["scroll", 0, 5], click(16, 64, 3), ["scroll", 0, 5], click(16, 6, 3)]]
    return out


SCENARIOS = scenarios()

PAGE = """<!DOCTYPE html><html><head><style>
@font-face { font-family: Ahem; src: url(Ahem.ttf); }
body { margin: 0; background: #fff; }
#field { position: absolute; left: 20px; top: 20px; margin: 0; box-sizing: content-box;
  font: 10px/1 Ahem; color: #00f; caret-color: #f00; background: #fff; outline: none;
  border-radius: 0; resize: none; }
</style></head><body><script>
"use strict";
let field = null;
async function start(description) {
  await document.fonts.load("10px Ahem");
  if (field) field.remove();
  field = document.createElement(description.tag);
  field.id = "field";
  field.style.cssText = description.css;
  for (const [name, value] of Object.entries(description.attributes))
    field.setAttribute(name, value);
  document.body.appendChild(field);
  field.value = description.value;
  field.focus();
  field.setSelectionRange(field.value.length, field.value.length);
  await frames();
  return document.activeElement === field && document.hasFocus();
}
const frames = () => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
async function read() {
  await frames();
  return [field.selectionStart, field.selectionEnd, field.selectionDirection,
          field.scrollLeft, field.scrollTop, field.scrollWidth, field.scrollHeight,
          field.clientWidth, field.clientHeight, field.value.length];
}
</script></body></html>"""

entry.KEYS.update({
    "ArrowUp": ("ArrowUp", "ArrowUp", 38),
    "ArrowDown": ("ArrowDown", "ArrowDown", 40), "PageUp": ("PageUp", "PageUp", 33),
    "PageDown": ("PageDown", "PageDown", 34),
})
WIDTH, HEIGHT = 250, 100


def pixels(png: bytes) -> list:
    """Rows of (r, g, b) from an 8-bit RGB or RGBA PNG."""
    at, data, size, channels = 8, b"", None, 0
    while at < len(png):
        length, kind = struct.unpack(">I4s", png[at:at + 8])
        body = png[at + 8:at + 8 + length]
        if kind == b"IHDR":
            width, height, depth, colour = struct.unpack(">IIBB", body[:10])
            assert depth == 8 and colour in (2, 6), (depth, colour)
            size, channels = (width, height), 3 if colour == 2 else 4
        elif kind == b"IDAT":
            data += body
        at += 12 + length
    raw, (width, height) = zlib.decompress(data), size
    stride = width * channels
    before, rows = bytearray(stride), []
    for y in range(height):
        start = y * (stride + 1)
        kind, line = raw[start], bytearray(raw[start + 1:start + 1 + stride])
        for i in range(stride):
            a = line[i - channels] if i >= channels else 0
            b = before[i]
            c = before[i - channels] if i >= channels else 0
            if kind == 1:
                line[i] = (line[i] + a) & 255
            elif kind == 2:
                line[i] = (line[i] + b) & 255
            elif kind == 3:
                line[i] = (line[i] + (a + b) // 2) & 255
            elif kind == 4:
                p = a + b - c
                near = min((abs(p - a), 0, a), (abs(p - b), 1, b), (abs(p - c), 2, c))[2]
                line[i] = (line[i] + near) & 255
        rows.append([tuple(line[x * channels:x * channels + 3]) for x in range(width)])
        before = line
    return rows


def painted(browser) -> dict:
    result = browser.client.command("Page.captureScreenshot", {
        "format": "png", "clip": {"x": 20, "y": 20, "width": WIDTH, "height": HEIGHT, "scale": 1}})
    rows = pixels(base64.b64decode(result["data"]))
    seen = {}
    for y, row in enumerate(rows):
        for x, colour in enumerate(row):
            if colour in ((255, 255, 255), (0, 0, 0)):
                continue
            box = seen.setdefault("#%02x%02x%02x" % colour, [x, y, x, y, 0])
            box[0], box[1] = min(box[0], x), min(box[1], y)
            box[2], box[3], box[4] = max(box[2], x), max(box[3], y), box[4] + 1
    return {name: [b[0], b[1], b[2] - b[0] + 1, b[3] - b[1] + 1, b[4]]
            for name, b in sorted(seen.items())}


def mouse(browser, kind: str, x: float, y: float, count: int, shift: bool = False,
          buttons: int = 1) -> None:
    browser.client.command("Input.dispatchMouseEvent", {
        "type": kind, "x": 20 + x, "y": 20 + y, "clickCount": count,
        "button": "left", "buttons": buttons, "modifiers": 8 if shift else 0})


def apply(browser, step: list) -> None:
    kind, *rest = step
    if kind == "click":
        x, y, count, shift = rest
        for index in range(1, count + 1):
            mouse(browser, "mousePressed", x, y, index, shift)
            mouse(browser, "mouseReleased", x, y, index, shift, 0)
    elif kind == "drag":
        x, y, x2, y2, count = rest
        for index in range(1, count):
            mouse(browser, "mousePressed", x, y, index)
            mouse(browser, "mouseReleased", x, y, index, buttons=0)
        mouse(browser, "mousePressed", x, y, count)
        mouse(browser, "mouseMoved", (x + x2) / 2, (y + y2) / 2, 0)
        mouse(browser, "mouseMoved", x2, y2, 0)
        mouse(browser, "mouseReleased", x2, y2, count, buttons=0)
    elif kind == "select":
        browser.evaluate(f"field.setSelectionRange({rest[0]}, {rest[1]}, {json.dumps(rest[2])})")
    elif kind == "focus":
        browser.evaluate("field.focus()")
    elif kind == "scroll":
        browser.evaluate(f"field.scrollLeft = {rest[0]}; field.scrollTop = {rest[1]}")
    elif kind != "shot":
        entry.apply(browser, step)


def capture(chrome: Path, directory: Path) -> dict:
    page = directory / "text-control.html"
    page.write_text(PAGE, encoding="utf-8")
    shutil.copyfile(FONT, directory / "Ahem.ttf")
    out = {}
    with offsets.LinuxChrome(chrome) as browser:
        browser.client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
        browser.client.command("Page.bringToFront")
        for name, (description, steps) in SCENARIOS.items():
            browser.load(page)
            if not browser.evaluate(f"start({json.dumps(description)})", await_promise=True):
                raise RuntimeError(f"{name}: the control did not take focus")
            records = []
            for step in steps:
                apply(browser, step)
                record = {"state": browser.evaluate("read()", await_promise=True)}
                if step == SHOT:
                    # A timed blink may hide the caret; moving nothing shows it again.
                    record["painted"] = painted(browser)
                records.append(record)
            out[name] = records
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-text-control-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        differing = [(name, [i for i, (a, b) in enumerate(zip(first[name], second[name])) if a != b])
                     for name in first if first[name] != second[name]]
        raise RuntimeError(f"the two captures differ: {differing}")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP mouse and keys, bundled Ahem at 10px, device scale 1, no network",
        "state": ["selectionStart", "selectionEnd", "selectionDirection", "scrollLeft", "scrollTop",
                  "scrollWidth", "scrollHeight", "clientWidth", "clientHeight", "value.length"],
        "painted": "colour: [x, y, width, height, pixels], white and black left out",
        "scenarios": {name: {"control": description, "steps": steps, "records": first[name]}
                      for name, (description, steps) in SCENARIOS.items()},
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    lines = ",\n".join(f"  {json.dumps(name)}: {json.dumps(value)}"
                       for name, value in document.pop("scenarios").items())
    head = json.dumps(document, indent=1)[:-2]
    args.output.write_text(f'{head},\n "scenarios": {{\n{lines}\n }}\n}}\n',
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
