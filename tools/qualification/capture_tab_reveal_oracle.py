#!/usr/bin/env python3
"""Capture how far the Tab key scrolls in pinned Chromium 147.

Each page has a scroll box with elements that take the focus. The script
presses Tab or Shift+Tab step by step, or calls `focus()` on one element after
the other, and records which element has the focus and where the box, the box
around it and the page stand.
`crates/divui/tests/tab_reveal.rs` replays it.

Run it where the pinned Linux Chrome has no network:
`unshare --user --map-root-user --net`, then bring `lo` up. Each capture runs
twice and must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/tab-reveal-v1/chromium-linux.json"

# (left, top, width, height) of what takes the focus, in a content of 900x2000.
PLACES = [(10, 10, 80, 20), (10, 60, 80, 20), (10, 115, 80, 20), (10, 150, 80, 20), (10, 600, 80, 20),
          (10, 640, 80, 300), (300, 960, 80, 20), (10, 1000, 700, 30), (10, 1040, 80, 20),
          (700, 1055, 80, 40), (10, 1900, 80, 20)]
# Some of each shows at the left or right edge, for `sideways`.
SIDEWAYS = [(10, 10, 80, 20), (190, 35, 80, 20), (10, 60, 80, 20), (150, 10, 80, 20), (165, 35, 80, 20),
            (50, 60, 300, 20), (410, 10, 80, 20), (320, 35, 80, 20), (355, 60, 60, 20), (260, 85, 170, 20),
            (600, 85, 80, 20)]
KINDS = {"box": '<div class="t" id="t{0}" tabindex="0" style="{1}"></div>',
         "button": '<button class="t" id="t{0}" style="{1}"></button>',
         "field": '<input class="t" id="t{0}" value="abc" style="{1}">',
         "area": '<textarea class="t" id="t{0}" style="{1}">abc</textarea>'}
BOX = "position:relative;width:200px;height:120px;overflow:auto;scrollbar-width:none"
# The style of the box, of what is around it, and of the elements.
STYLES = {
    "plain": (BOX, "", ""),
    "border": (BOX + ";border:7px solid;padding:5px", "", ""),
    "scroll-padding": (BOX + ";scroll-padding:15px 5px", "", ""),
    "scroll-margin": (BOX, "", ";scroll-margin:12px"),
    "sideways": (BOX, "", ""),
    "sideways-margin": (BOX, "", ";scroll-margin:12px"),
    "uneven": (BOX, "", ";height:31px"),
    "tall": (BOX, "", ";height:301px"),
    "hidden": (BOX.replace("overflow:auto", "overflow:hidden"), "", ""),
    "nested": (BOX + ";margin:150px 0 400px 150px", "width:220px;height:140px;overflow:auto;scrollbar-width:none", ""),
    "page": ("position:relative;width:900px;height:2000px", "", ""),
}


def pages() -> dict:
    found = {}
    for kind in KINDS:
        for style in STYLES if kind == "box" else ("plain", "scroll-margin", "uneven", "tall"):
            found[f"{style}/{kind}"] = (kind, style, "tab")
        found[f"script/{kind}"] = (kind, "plain", "script")
        found[f"script-uneven/{kind}"] = (kind, "uneven", "script")
        found[f"script-tall/{kind}"] = (kind, "tall", "script")
        found[f"sideways/{kind}"] = (kind, "sideways", "tab")
        found[f"script-sideways/{kind}"] = (kind, "sideways", "script")
    return found


def page(kind: str, style: str) -> str:
    box, around, own = STYLES[style]
    items = "".join(
        KINDS[kind].format(at, f"left:{x}px;top:{y}px;width:{w}px;height:{h}px{own}")
        for at, (x, y, w, h) in enumerate(SIDEWAYS if style.startswith("sideways") else PLACES))
    return ('<!DOCTYPE html><style>body{margin:0}*{box-sizing:border-box}html{scrollbar-width:none}'
            '.t{position:absolute;margin:0;padding:0;border:0;font:16px/20px monospace;resize:none}</style>'
            f'<div id="around" style="{around}"><div id="scroller" style="{box}">'
            f'<div style="width:900px;height:2000px"></div>{items}</div></div>')


STATE = """(() => { const s = id => { const e = document.getElementById(id); return [e.scrollLeft, e.scrollTop] };
const p = document.scrollingElement;
return [document.activeElement.id, ...s("scroller"), ...s("around"), p.scrollLeft, p.scrollTop] })()"""


def record(chrome: Path, directory: Path) -> dict:
    result = {}
    with offsets.LinuxChrome(chrome) as browser:
        command = browser.client.command
        command("Emulation.setFocusEmulationEnabled", {"enabled": True})
        command("Emulation.setDeviceMetricsOverride",
                {"width": 400, "height": 300, "deviceScaleFactor": 1, "mobile": False})
        for name, (kind, style, how) in pages().items():
            path = directory / "page.html"
            path.write_text(page(kind, style), encoding="utf-8")
            browser.load(path)
            records = []
            last = len(PLACES) - 1
            for step in range(2 * last + 1):
                if how == "script":
                    browser.evaluate(f"document.getElementById('t{min(step, 2 * last - step)}').focus()")
                modifiers = 0 if step <= last else 8
                for event in ("keyDown", "keyUp") if how == "tab" else ():
                    command("Input.dispatchKeyEvent", {
                        "type": event, "key": "Tab", "code": "Tab", "windowsVirtualKeyCode": 9,
                        "modifiers": modifiers})
                browser.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))",
                                 await_promise=True)
                records.append(browser.evaluate(STATE))
            result[name] = {"kind": kind, "style": style, "how": how, "steps": records}
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-tab-reveal-") as name:
        runs = [record(args.chrome, Path(name)) for _ in range(2)]
    if runs[0] != runs[1]:
        raise RuntimeError("two captures differ")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    lines = [f"  {json.dumps(key)}: {json.dumps(value)}" for key, value in runs[0].items()]
    args.output.write_text(
        f'{{\n "chromium": "{offsets.CHROMIUM_VERSION}",\n "platform": "linux",\n "viewport": [400, 300],\n'
        f' "places": {json.dumps(PLACES)},\n "sideways": {json.dumps(SIDEWAYS)},\n "styles": {json.dumps(STYLES)},\n'
        ' "step": "after Tab, then Shift+Tab, or `focus()` in the same order: the focused element, then scrollLeft and scrollTop of the box,'
        ' the box around it and the page",\n "pages": {\n' + ",\n".join(lines) + "\n }\n}\n",
        encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
