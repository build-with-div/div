#!/usr/bin/env python3
"""Capture where pinned Chromium 147 moves focus on Tab and Shift+Tab after a
scroll container with `::scroll-button()`s is removed.

HTML's sequential focus navigation starts from the "sequential focus
navigation starting point". When the node that holds it leaves the document,
the point moves to where that node was. This oracle records what
Chrome-for-Testing 147.0.7727.50 does when the removed node is a scroll
container whose scroll buttons can take focus.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_tab_after_detach_oracle.py --chrome PATH

All input is real input through CDP (`Input.dispatchKeyEvent`,
`Input.dispatchMouseEvent`). The capture runs twice and the two runs must
match. It records three things:

- `after_removal`: for three layouts (the container between two buttons, as
  the last child, as the first child), with plain text or a button inside the
  container, and three starting points (a click on the text, focus on the
  button inside, Tab to the container's first scroll button), the element
  focused before the removal, after it, and after one Tab or Shift+Tab.
- `tab_sequence`: the Tab stops from `#a` through the `between` layout with a
  button inside. A stop on a scroll button reports `#sc` as the active element
  while `#sc` does not match `:focus`.
- `tab_order`: the same for both contents and both directions, Shift+Tab from
  `#z`. It shows the scroll buttons before the container, and the container
  itself as a stop only when nothing in it is one.
- `which_button`: on the same page, which scroll button each stop is: press
  Enter there and read the container's scroll offsets.

In `crates/div-engine/src/focus_navigation.rs`, the unit test
`a_scroller_that_leaves_the_tree_leaves_the_starting_point_in_its_place` holds
the `after_removal` values, and
`scroll_buttons_come_before_their_scroller_in_the_tab_order` the `tab_order`.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile
import time

# `python -I` leaves the script's directory off the path; the CDP browser
# comes from the offset-metrics capture.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/tab-after-detach-v1/chromium-linux.json"

STYLE = """<style>
body{margin:0;font:16px sans-serif} button{display:block;margin:4px}
.sc{overflow:auto;width:160px;height:60px;white-space:nowrap;border:1px solid #000}
.sc::scroll-button(left){content:"<"} .sc::scroll-button(right){content:">"}
.sc::scroll-button(up){content:"^"} .sc::scroll-button(down){content:"v"}
.wide{display:inline-block;width:600px}
</style>"""
# The parent's children around the scroll container; `{inside}` is what the
# container holds.
LAYOUTS = {
    "between": '<div id=p><button id=a>a</button><div class=sc id=sc>{inside}</div><button id=b>b</button></div>'
               '<button id=z>z</button>',
    "last-child": '<div id=p><button id=a>a</button><div class=sc id=sc>{inside}</div></div><button id=z>z</button>',
    "first-child": '<button id=y>y</button><div id=p><div class=sc id=sc>{inside}</div><button id=b>b</button></div>'
                   '<button id=z>z</button>',
}
INSIDE = {
    "text": '<span id=t class=wide>plain text</span>',
    "button": '<button id=in>in</button><span class=wide>w</span>',
}
STARTS = ("click-text", "focus-inner", "tab-to-scroll-button")
DESCRIBE = """(() => { const e = document.activeElement; if (!e || e === document.body) return 'body';
  return e.id ? '#' + e.id : e.tagName.toLowerCase(); })()"""
STOP = """(() => { const e = document.activeElement, s = document.getElementById('sc');
  return [e.id || e.tagName, s.matches(':focus'), s.scrollLeft]; })()"""
SCROLL = """(() => { const e = document.activeElement, s = document.getElementById('sc');
  return [e.id || e.tagName, s.scrollLeft, s.scrollTop, s.scrollWidth - s.clientWidth,
          s.scrollHeight - s.clientHeight]; })()"""


def page(layout: str, inside: str) -> str:
    return "<!doctype html><meta charset=utf-8>" + STYLE + LAYOUTS[layout].replace("{inside}", INSIDE[inside])


def tab(browser, shift: bool = False) -> None:
    for kind in ("rawKeyDown", "keyUp"):
        browser.client.command("Input.dispatchKeyEvent", {
            "type": kind, "key": "Tab", "code": "Tab", "windowsVirtualKeyCode": 9,
            "nativeVirtualKeyCode": 9, "modifiers": 8 if shift else 0,
        })


def enter(browser) -> None:
    for kind in ("rawKeyDown", "char", "keyUp"):
        browser.client.command("Input.dispatchKeyEvent", {
            "type": kind, "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13,
            "text": "\r" if kind == "char" else "",
        })


def click(browser, x: float, y: float) -> None:
    for kind in ("mousePressed", "mouseReleased"):
        browser.client.command("Input.dispatchMouseEvent", {
            "type": kind, "x": x, "y": y, "button": "left", "clickCount": 1,
        })


def load(browser, directory: Path, layout: str, inside: str) -> None:
    html = directory / f"{layout}-{inside}.html"
    html.write_text(page(layout, inside), encoding="utf-8")
    browser.load(html)


def after_removal(browser, directory: Path, layout: str, inside: str, start: str, shift: bool):
    load(browser, directory, layout, inside)
    if start == "click-text":
        if inside != "text":
            return None
        x, y = browser.evaluate("(() => { const r = document.getElementById('t').getBoundingClientRect();"
                                " return [r.left + 10, r.top + r.height / 2]; })()")
        click(browser, x, y)
    elif start == "focus-inner":
        if inside != "button":
            return None
        browser.evaluate("document.getElementById('in').focus()")
    else:
        # Tab from the element before the container until focus leaves it.
        first = "#y" if layout == "first-child" else "#a"
        browser.evaluate(f"document.querySelector('{first}').focus()")
        seen = []
        for _ in range(6):
            tab(browser)
            seen.append(browser.evaluate(DESCRIBE))
            if seen[-1] != first:
                break
        if seen[-1] != "#sc":
            raise RuntimeError(f"{layout}/{inside}: Tab did not reach the container: {seen}")
    before = browser.evaluate(DESCRIBE)
    browser.evaluate("document.getElementById('sc').remove()")
    removed = browser.evaluate(DESCRIBE)
    tab(browser, shift)
    return {"focused_before_removal": before, "focused_after_removal": removed,
            "focused_after_key": browser.evaluate(DESCRIBE)}


def which_button(browser, directory: Path, stops: int, scrolled_to_end: bool):
    load(browser, directory, "between", "button")
    if scrolled_to_end:
        browser.evaluate("(() => { const s = document.getElementById('sc'); s.scrollLeft = s.scrollWidth; })()")
        time.sleep(0.3)
    browser.evaluate("document.getElementById('a').focus()")
    for _ in range(stops):
        tab(browser)
    before = browser.evaluate(SCROLL)
    enter(browser)
    time.sleep(1.0)
    return {"before_enter": before, "after_enter": browser.evaluate(SCROLL)}


def capture(chrome: Path, directory: Path) -> dict:
    result = {"after_removal": {}, "tab_sequence": [], "tab_order": {}, "which_button": {}}
    with offsets.LinuxChrome(chrome) as browser:
        for layout in LAYOUTS:
            for inside in INSIDE:
                for start in STARTS:
                    for shift in (False, True):
                        record = after_removal(browser, directory, layout, inside, start, shift)
                        if record is not None:
                            key = f"{layout}/{inside}/{start}/{'shift-tab' if shift else 'tab'}"
                            result["after_removal"][key] = record
        load(browser, directory, "between", "button")
        browser.evaluate("document.getElementById('a').focus()")
        for _ in range(7):
            tab(browser)
            result["tab_sequence"].append(browser.evaluate(STOP))
        for inside in INSIDE:
            for shift in (False, True):
                load(browser, directory, "between", inside)
                browser.evaluate(f"document.getElementById('{'z' if shift else 'a'}').focus()")
                stops = []
                for _ in range(7):
                    tab(browser, shift)
                    stops.append(browser.evaluate(STOP))
                result["tab_order"][f"{inside}/{'shift-tab' if shift else 'tab'}"] = stops
        for stops in (1, 2):
            result["which_button"][f"start/stop{stops}"] = which_button(browser, directory, stops, False)
        result["which_button"]["scrolled-to-end/stop1"] = which_button(browser, directory, 1, True)
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-tab-after-detach-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP, real key and mouse input, no network",
        "page": {"style": STYLE, "layouts": LAYOUTS, "inside": INSIDE},
        "after_removal": first["after_removal"],
        "tab_sequence": {
            "record": "per Tab from #a on between/button: [active element id or tag, #sc matches :focus, #sc scrollLeft]",
            "stops": first["tab_sequence"],
        },
        "tab_order": {
            "record": "per Tab from #a, or Shift+Tab from #z, on the between layout: as in tab_sequence",
            "stops": first["tab_order"],
        },
        "which_button": {
            "record": "[active element id or tag, scrollLeft, scrollTop, max scrollLeft, max scrollTop]",
            "cases": first["which_button"],
        },
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
