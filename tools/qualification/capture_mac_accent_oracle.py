#!/usr/bin/env python3
"""Record what Chrome for Testing 147.0.7727.50 does with the accent colour and
the highlight colour that a Mac's user chose in System Settings.

Each setting is an argument of the one Chrome that it is for, so nothing in the
user's own settings changes. A page with a light and one with a dark
`color-scheme` is drawn with each, and the colour of single pixels is recorded:

- a check box at rest, under the mouse and pressed, a radio button, a slider and
  a progress bar,
- the highlight of selected text over four backgrounds, in a page with focus,
- a focus ring, and the system colours `Highlight` and `SelectedItem`.

The time for which the caret of a text field is shown, and then hidden, is
recorded with AppKit's two settings for it, rounded to 50 milliseconds.

`crates/divui/tests/mac_accent_oracle.rs` starts itself with the same arguments
and compares. The colours belong to macOS, so the recording names its version.
Each capture runs twice and must match.

    python tools/qualification/capture_mac_accent_oracle.py --chrome <binary> --output <new directory>
"""

from __future__ import annotations

import argparse
import base64
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import io
import json
from pathlib import Path
import platform
import statistics
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_ua_sheet_oracle as harness  # noqa: E402
import mac_chrome  # noqa: E402

# Headless Chrome takes the value as the address of its page too and opens one
# only, so a setting has one argument with a value.
SETTINGS = {
    "default": [],
    "blue": ["-AppleAccentColor", "4"],
    "graphite": ["-AppleAccentColor", "<integer>-1</integer>"],
    "red": ["-AppleAccentColor", "0"],
    "orange": ["-AppleAccentColor", "1"],
    "yellow": ["-AppleAccentColor", "2"],
    "green": ["-AppleAccentColor", "3"],
    "purple": ["-AppleAccentColor", "5"],
    "pink": ["-AppleAccentColor", "6"],
    "green highlight": ["-AppleHighlightColor", "0.752941 0.964706 0.678431 Green"],
    "dark highlight": ["-AppleHighlightColor", "0.1 0.2 0.3 Other"],
    "middle highlight": ["-AppleHighlightColor", "0.9 0.3 0.5 Other"],
}
CARETS = {
    "default": [],
    "on": ["-NSTextInsertionPointBlinkPeriodOn", "1500"],
    "off": ["-NSTextInsertionPointBlinkPeriodOff", "1500"],
}
CARET_PAGE = """<!DOCTYPE html><body style="margin:0"><input id=field style="position:absolute;top:10px;left:10px;
border:0;outline:0;padding:0;font-size:20px;caret-color:red">"""
WIDTH, HEIGHT = 300, 300
BACKGROUNDS = ("#fff", "#000", "#808080", "#c04000")
# `mac_accent_oracle.rs` builds the same elements.
PAGE = """<!DOCTYPE html><html><body style="margin:0;color-scheme:%s;background:Canvas">
<style>input,progress,p{position:absolute;box-sizing:border-box;margin:0;left:10px;width:100px;height:20px}
p{font:20px/20px Helvetica;color:transparent}</style>
<input id=check type=checkbox checked style="top:10px;width:20px">
<input type=radio checked style="top:10px;left:60px;width:20px">
<input type=range value=50 style="top:40px">
<progress value=0.5 style="top:70px"></progress>
<input id=field style="top:100px;outline-offset:4px">
<div id=text>""" + "".join(
    f'<p style="top:{140 + 30 * index}px;background:{color}">MMMMM</p>'
    for index, color in enumerate(BACKGROUNDS)) + "</div></body></html>"
# The box and its mark; the dot and what is around it; both ends of the tracks.
CHECK, RADIO, RING = [(13, 15), (14, 21)], [(70, 20), (63, 20)], (50, 96)
SLIDER, PROGRESS = [(30, 50), (95, 50)], [(30, 80), (95, 80)]
TEXT = [(60, 143 + 30 * index) for index in range(len(BACKGROUNDS))]


@contextmanager
def opened(chrome: Path, arguments: list[str], content: str):
    """A browser with `content` and the focus, and a function that draws it."""
    from PIL import Image

    harness.WIDTH, harness.HEIGHT = WIDTH, HEIGHT
    launch = mac_chrome.launch_command
    # Without the scrollbars' argument, which has a value as well.
    mac_chrome.launch_command = lambda command: [*launch(command)[:-2], *arguments]
    with harness.LinuxChrome(chrome) as browser, tempfile.TemporaryDirectory() as folder:
        page = Path(folder) / "page.html"
        page.write_text(content, encoding="utf-8")
        call = browser.client.command
        call("Emulation.setFocusEmulationEnabled", {"enabled": True})
        browser.load(page)

        def picture(**clip):
            data = call("Page.captureScreenshot", {"format": "png", **clip})["data"]
            return Image.open(io.BytesIO(base64.b64decode(data))).convert("RGB")

        yield browser, picture


def caret_time(chrome: Path, setting: str) -> int:
    """How long the caret is shown or hidden, in milliseconds."""
    clip = {"x": 8, "y": 8, "width": 10, "height": 30, "scale": 1}
    with opened(chrome, CARETS[setting], CARET_PAGE) as (browser, picture):
        browser.evaluate("(field.focus(), 0)")
        changes, shown, start = [], None, time.monotonic()
        while time.monotonic() - start < 5:
            now = any(red > 200 and green < 120 for red, green, _ in picture(clip=clip).getdata())
            if now != shown:
                shown = now
                changes.append(time.monotonic())
    # The first phase begins with the focus, before the first picture.
    times = [after - before for before, after in zip(changes[1:], changes[2:])]
    return round(statistics.median(times) * 20) * 50


def capture(chrome: Path, setting: str, scheme: str) -> dict:
    with opened(chrome, SETTINGS[setting], PAGE % scheme) as (browser, picture):
        call = browser.client.command

        def mouse(kind: str, x: int, y: int, **rest) -> None:
            call("Input.dispatchMouseEvent", {"type": kind, "x": x, "y": y, **rest})

        system = browser.evaluate("""(() => { const read = name => {
            document.body.style.color = name; return getComputedStyle(document.body).color; };
            const found = [read('Highlight'), read('SelectedItem'), read('SelectedItemText')];
            document.body.style.color = ''; return found; })()""")
        rest = picture()
        browser.evaluate("(getSelection().selectAllChildren(text), 0)")
        selected = picture()
        browser.evaluate("(getSelection().empty(), field.focus(), 0)")
        ring = picture()
        browser.evaluate("(field.blur(), 0)")
        mouse("mouseMoved", 20, 20)
        hovered = picture()
        mouse("mousePressed", 20, 20, button="left", buttons=1, clickCount=1)
        pressed = picture()
    return {
        "system": system,
        "check": [[picture.getpixel(point) for point in CHECK] for picture in (rest, hovered, pressed)],
        "radio": [rest.getpixel(point) for point in RADIO],
        "slider": [rest.getpixel(point) for point in SLIDER],
        "progress": [rest.getpixel(point) for point in PROGRESS],
        "selected": [selected.getpixel(point) for point in TEXT],
        "ring": ring.getpixel(RING),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--one", nargs=2, metavar=("SETTING", "SCHEME"), help=argparse.SUPPRESS)
    options = parser.parse_args()
    if sys.platform != "darwin":
        parser.error("this records a Mac's own colours")
    if options.one:
        setting, scheme = options.one
        found = caret_time(options.chrome, setting) if scheme == "caret" else capture(options.chrome, setting, scheme)
        print(json.dumps(found))
        return 0

    # Chrome gets its setting from the process that starts it, so each has one.
    def run(job: tuple[str, str]) -> dict:
        command = [sys.executable, __file__, "--chrome", str(options.chrome), "--output", str(options.output)]
        done = subprocess.run([*command, "--one", *job], capture_output=True, text=True, timeout=60)
        if done.returncode:
            raise SystemExit(f"{job}: {done.stderr[-600:]}")
        return json.loads(done.stdout)

    jobs = [(setting, scheme) for setting in SETTINGS for scheme in ("light", "dark")]
    jobs += [(setting, "caret") for setting in CARETS]
    with ThreadPoolExecutor(4) as pool:
        first = list(pool.map(run, jobs))
        second = list(pool.map(run, jobs))
    if first != second:
        raise SystemExit(f"two captures differ: {[job for job, a, b in zip(jobs, first, second) if a != b]}")
    options.output.mkdir(parents=True)
    recorded = {setting: {"arguments": arguments} for setting, arguments in SETTINGS.items()}
    carets = []
    for (setting, scheme), found in zip(jobs, first):
        if scheme == "caret":
            carets.append({"arguments": CARETS[setting], "milliseconds": found})
        else:
            recorded[setting][scheme] = found
    lines = ",\n".join(f"  {json.dumps(setting)}: {json.dumps(found)}" for setting, found in recorded.items())
    header = json.dumps({"browser": f"Chrome {harness.CHROMIUM_VERSION}", "macos": platform.mac_ver()[0]})
    (options.output / "chromium.json").write_text(
        f'{{"recorded": {header},\n"carets": {json.dumps(carets)},\n"settings": {{\n{lines}\n}}}}\n',
        encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
