"""Record pinned Chromium 147 on Windows for `divui/tests/form_extras_oracle.rs`:
the `inert` attribute (focus, pointer, selection, `window.find`), a
`details` element without a `summary`, the clear button of a search field,
and how a held arrow of a number field repeats.

Trusted input goes through the DevTools input domain and the page is
emulated as focused. Windows only: the pinned Windows Chrome-for-Testing.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests/fidelity/fixtures/form-extras-v1/chromium-windows.json"
VIEWPORT = (800, 600)

COMMON = """<!DOCTYPE html>
<html><head><style>
body { margin: 0; font: 16px/20px sans-serif; }
</style></head><body>
%s
<script>
window.log = [];
const name = el => el ? (el.id || el.nodeName) : null;
for (const type of ['pointerdown', 'mousedown', 'mouseup', 'click', 'dblclick', 'focus', 'blur',
                    'input', 'change', 'search', 'toggle']) {
  window.addEventListener(type, e => {
    log.push([type, name(e.target), Math.round(performance.now())]);
  }, true);
}
window.box = id => {
  const r = document.getElementById(id).getBoundingClientRect();
  return [r.left, r.top, r.width, r.height];
};
window.settle = () => new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve, 0)));
</script>
</body></html>
"""

INERT = """
<button id="before">before</button>
<div id="zone" inert><button id="inner">inner</button>
<input id="field" value="field text"><p id="para">Inert words here</p></div>
<button id="after">after</button>
<p id="live">Live words here</p>
"""

DETAILS = """
<button id="first">first</button>
<details id="details"><p id="content">content</p></details>
<p id="next">next</p>
"""

SEARCH = """
<input type="search" id="search" value="abc" style="width: 200px">
<input id="other" value="other">
"""

NUMBER = """
<input type="number" id="number" value="0" style="width: 120px; height: 24px; font: 16px sans-serif">
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import windows_chrome

    results = {}
    with tempfile.TemporaryDirectory(prefix="div-form-extras-oracle-") as directory:
        with windows_chrome.WindowsChrome(
            args.chrome or windows_chrome.DEFAULT_CHROME, *VIEWPORT, 1.0
        ) as browser:
            command = browser.client.command

            def page(body):
                path = Path(directory) / "page.html"
                path.write_text(COMMON % body, encoding="utf-8")
                browser.load(path)
                command("Emulation.setFocusEmulationEnabled", {"enabled": True})
                browser.evaluate("settle()", await_promise=True)
                browser.evaluate("log = []")

            def mouse(kind, x, y, count=1):
                params = {"type": kind, "x": x, "y": y, "button": "left",
                          "buttons": 1 if kind == "mousePressed" else 0, "clickCount": count}
                if kind == "mouseMoved":
                    params["button"] = "none"
                command("Input.dispatchMouseEvent", params)

            def click(x, y, count=1):
                mouse("mouseMoved", x, y)
                for n in range(1, count + 1):
                    mouse("mousePressed", x, y, n)
                    mouse("mouseReleased", x, y, n)
                browser.evaluate("settle()", await_promise=True)

            def tab(times):
                seen = []
                for _ in range(times):
                    command("Input.dispatchKeyEvent", {"type": "rawKeyDown", "key": "Tab",
                                                       "code": "Tab", "windowsVirtualKeyCode": 9})
                    command("Input.dispatchKeyEvent", {"type": "keyUp", "key": "Tab",
                                                       "code": "Tab", "windowsVirtualKeyCode": 9})
                    seen.append(browser.evaluate("name(document.activeElement)"))
                return seen

            def centre(id):
                left, top, width, height = browser.evaluate(f"box('{id}')")
                return left + width / 2, top + height / 2

            def events():
                return [entry[:2] for entry in browser.evaluate("log.splice(0)")]

            # inert
            page(INERT)
            inert = {"boxes": {id: browser.evaluate(f"box('{id}')")
                               for id in ["before", "zone", "inner", "field", "para", "after", "live"]}}
            inert["tab"] = tab(3)
            browser.evaluate("document.activeElement.blur(); log = []")
            browser.evaluate("document.getElementById('inner').focus()")
            inert["focus_call"] = browser.evaluate("name(document.activeElement)")
            click(*centre("inner"))
            inert["click_inner"] = {"events": events(),
                                    "focused": browser.evaluate("name(document.activeElement)")}
            click(*centre("para"), count=2)
            inert["dblclick_para"] = {"events": events(),
                                      "selection": browser.evaluate("getSelection().toString()")}
            px, py = centre("para")
            plx = browser.evaluate("box('para')[0]")
            mouse("mouseMoved", plx + 2, py)
            mouse("mousePressed", plx + 2, py)
            mouse("mouseMoved", plx + 100, py)
            mouse("mouseReleased", plx + 100, py)
            browser.evaluate("settle()", await_promise=True)
            inert["drag_para"] = {"selection": browser.evaluate("getSelection().toString()")}
            browser.evaluate("getSelection().removeAllRanges()")
            inert["find_inert"] = browser.evaluate("window.find('Inert words')")
            inert["find_inert_selection"] = browser.evaluate("getSelection().toString()")
            browser.evaluate("getSelection().removeAllRanges()")
            inert["find_live"] = browser.evaluate("window.find('Live words')")
            inert["find_live_selection"] = browser.evaluate("getSelection().toString()")
            inert["find_field_text"] = browser.evaluate(
                "getSelection().removeAllRanges(), window.find('field text')")
            # A focused element that becomes inert loses the focus.
            page(INERT)
            browser.evaluate("document.getElementById('zone').inert = false")
            browser.evaluate("document.getElementById('field').focus(); log = []")
            browser.evaluate("document.getElementById('zone').inert = true")
            browser.evaluate("settle()", await_promise=True)
            inert["focused_becomes_inert"] = {
                "focused": browser.evaluate("name(document.activeElement)"),
                "events": events()}
            results["inert"] = inert

            # details without a summary
            page(DETAILS)
            details = {"closed": browser.evaluate("box('details')")}
            details["tab"] = tab(2)
            browser.evaluate("document.activeElement.blur(); log = []")
            left, top, _, _ = details["closed"]
            click(left + 10, top + 10)
            details["click"] = {"events": events(),
                                "open": browser.evaluate("details.open"),
                                "box": browser.evaluate("box('details')"),
                                "content": browser.evaluate("box('content')"),
                                "focused": browser.evaluate("name(document.activeElement)")}
            click(left + 10, top + 10)
            details["click_again"] = {"events": events(),
                                      "open": browser.evaluate("details.open")}
            # Where the marker and text end: a press past them still toggles?
            click(left + 300, top + 10)
            details["click_far"] = {"events": events(),
                                    "open": browser.evaluate("details.open")}
            results["details"] = details

            # search field clear button
            search = {}
            for focused in [True, False]:
                page(SEARCH)
                left, top, width, height = browser.evaluate("box('search')")
                if focused:
                    browser.evaluate("document.getElementById('search').focus(); log = []")
                shot = command("Page.captureScreenshot", {
                    "format": "png", "clip": {"x": left, "y": top, "width": width,
                                              "height": height, "scale": 1}})
                key = "focused" if focused else "unfocused"
                search[key + "_png"] = shot["data"]
                hits = {}
                for inset in range(3, 23):
                    page(SEARCH)
                    if focused:
                        browser.evaluate("document.getElementById('search').focus(); log = []")
                    click(left + width - inset, top + height / 2)
                    hits[str(inset)] = {
                        "value": browser.evaluate("document.getElementById('search').value"),
                        "events": events(),
                        "focused": browser.evaluate("name(document.activeElement)")}
                search[key] = hits
            page(SEARCH)
            browser.evaluate("const s = document.getElementById('search'); s.value = '';"
                             "s.focus(); log = []")
            left, top, width, height = browser.evaluate("box('search')")
            search["empty_png"] = command("Page.captureScreenshot", {
                "format": "png", "clip": {"x": left, "y": top, "width": width,
                                          "height": height, "scale": 1}})["data"]
            search["box"] = [left, top, width, height]
            # Enter and Escape in a search field, and how `search` is sent.
            for key, code, vk in [("Enter", "Enter", 13), ("Escape", "Escape", 27)]:
                page(SEARCH)
                browser.evaluate(
                    "window.searchKind = []; document.getElementById('search').addEventListener("
                    "'search', e => searchKind.push([e.bubbles, e.cancelable, e.isTrusted]));"
                    "document.getElementById('search').focus(); log = []")
                params = {"key": key, "code": code, "windowsVirtualKeyCode": vk}
                if key == "Enter":
                    params["text"] = "\r"
                command("Input.dispatchKeyEvent", {"type": "keyDown", **params})
                command("Input.dispatchKeyEvent", {"type": "keyUp", **params})
                browser.evaluate("settle()", await_promise=True)
                search["key_" + key.lower()] = {
                    "value": browser.evaluate("document.getElementById('search').value"),
                    "events": events(),
                    "search_event": browser.evaluate("searchKind"),
                }
            results["search"] = search

            # a held number arrow
            page(NUMBER)
            left, top, width, height = browser.evaluate("box('number')")
            ux, uy = left + width - 6, top + height / 4
            mouse("mouseMoved", ux, uy)
            start = browser.evaluate("performance.now()")
            mouse("mousePressed", ux, uy)
            time.sleep(2.0)
            mouse("mouseReleased", ux, uy)
            browser.evaluate("settle()", await_promise=True)
            held = browser.evaluate("log.splice(0)")
            results["number"] = {
                "box": [left, top, width, height],
                "arrow": [ux, uy],
                "held_ms": 2000,
                "value": browser.evaluate("document.getElementById('number').value"),
                "input_times": [round(entry[2] - start) for entry in held if entry[0] == "input"],
                "events": [entry[:2] for entry in held],
            }
    oracle = {
        "chromium": windows_chrome.CHROMIUM_VERSION,
        "platform": "windows",
        "viewport": VIEWPORT,
        "pages": {"common": COMMON, "inert": INERT, "details": DETAILS, "search": SEARCH,
                  "number": NUMBER},
        "results": results,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(oracle, indent=1) + "\n", encoding="utf-8", newline="\n")
    summary = json.loads(json.dumps(results))
    for key in ["focused_png", "unfocused_png", "empty_png"]:
        summary["search"].pop(key, None)
    print(json.dumps(summary, indent=1))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
