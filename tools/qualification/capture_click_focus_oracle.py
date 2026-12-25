"""Record pinned Chromium 147's focus on a mouse click and the light dismiss
of a popover shown from a source button, for `divui/tests/link_focus.rs`
and the focus navigation rewrite.

Part one clicks each kind of element once in a fresh page and records which
element is focused after the press and after the release, whether it
matches `:focus-visible`, and the `focusin` targets. Part two shows a
popover with `showPopover({source})` and presses its source, and compares
that with a `popovertarget` button. Part three presses Enter and Space on a
focused link and records whether it is clicked.

Trusted input goes through the DevTools input domain, and the page is
emulated as focused. Windows only: the pinned Windows Chrome-for-Testing,
at device scale 1.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests/fidelity/fixtures/click-focus-v1/chromium-windows.json"
VIEWPORT = (800, 600)

PAGE = """<!DOCTYPE html>
<html><head><style>
body { margin: 0; font: 16px/20px sans-serif; }
.box { position: absolute; left: 20px; width: 160px; height: 30px; margin: 0; }
</style></head>
<body>
<a id="link" class="box" style="top: 0" href="#target">link</a>
<a id="plain-a" class="box" style="top: 40px">anchor without href</a>
<select id="select" class="box" style="top: 80px"><option>one</option><option>two</option></select>
<select id="listbox" class="box" style="left: 220px; top: 80px; height: 60px" size="3"><option>one</option><option>two</option><option>three</option></select>
<select id="multiple" class="box" style="left: 220px; top: 160px; height: 60px" multiple><option>one</option><option>two</option><option>three</option></select>
<details id="details" class="box" style="top: 120px"><summary id="summary">summary</summary>body</details>
<div id="editable" class="box" style="top: 160px" contenteditable>editable</div>
<iframe id="frame" class="box" style="top: 200px; height: 60px; border: 0"
  srcdoc="<body style='margin:0;height:60px'>frame</body>"></iframe>
<div id="tabindex" class="box" style="top: 280px" tabindex="0">tabindex 0</div>
<div id="tabindex-1" class="box" style="top: 320px" tabindex="-1">tabindex -1</div>
<button id="button" class="box" style="top: 360px">button</button>
<img id="map-img" class="box" style="top: 400px; height: 40px" usemap="#map"
  src="data:image/gif;base64,R0lGODlhAQABAAAAACw=">
<map name="map"><area id="area" shape="rect" coords="0,0,160,40" href="#target"></map>
<div id="target" style="position: absolute; top: 460px">target</div>
<button id="src" class="box" style="left: 400px; top: 0">source</button>
<button id="invoker" class="box" style="left: 400px; top: 40px" popovertarget="p2">invoker</button>
<div id="p1" popover style="left: 400px; top: 200px; margin: 0; width: 100px; height: 50px">p1</div>
<div id="p2" popover style="left: 400px; top: 300px; margin: 0; width: 100px; height: 50px">p2</div>
<script>
window.log = [];
const name = el => el ? (el.id || el.nodeName) : null;
for (const type of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click', 'keydown', 'keyup']) {
  document.addEventListener(type, e => log.push([type, name(e.target)]), true);
}
document.addEventListener('focusin', e => log.push(['focusin', name(e.target)]), true);
for (const id of ['p1', 'p2']) {
  const el = document.getElementById(id);
  for (const type of ['beforetoggle', 'toggle']) {
    el.addEventListener(type, e => log.push([type, id, e.newState, e.source ? name(e.source) : null]));
  }
}
// Links must not navigate: the page records, it does not move.
for (const el of document.querySelectorAll('a, area')) el.addEventListener('click', e => e.preventDefault());
document.addEventListener('pointerdown', () => log.push(['after-pointerdown', name(document.activeElement),
  document.activeElement ? document.activeElement.matches(':focus-visible') : null]));
window.state = () => [name(document.activeElement),
  document.activeElement ? document.activeElement.matches(':focus-visible') : null];
window.openState = () => ['p1', 'p2'].filter(id => document.getElementById(id).matches(':popover-open'));
window.settle = () => new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve, 0)));
</script>
</body></html>
"""

CLICK_TARGETS = ["link", "plain-a", "select", "listbox", "multiple", "summary", "editable", "frame", "tabindex",
                 "tabindex-1", "button", "area"]


def centre(browser, element_id: str) -> tuple[float, float]:
    if element_id == "area":
        element_id = "map-img"
    rect = browser.evaluate(
        f"(() => {{ const r = document.getElementById('{element_id}').getBoundingClientRect();"
        " return [r.x + r.width / 2, r.y + r.height / 2]; })()")
    return rect[0], rect[1]


def mouse(browser, kind: str, x: float, y: float) -> None:
    browser.client.command("Input.dispatchMouseEvent", {
        "type": kind, "x": x, "y": y, "button": "left",
        "buttons": 1 if kind == "mousePressed" else 0, "clickCount": 1,
    })


def key(browser, name: str) -> None:
    codes = {"Enter": (13, "Enter", "\r"), " ": (32, "Space", " ")}
    code, dom_code, text = codes[name]
    browser.client.command("Input.dispatchKeyEvent", {
        "type": "rawKeyDown", "key": name, "code": dom_code, "windowsVirtualKeyCode": code})
    browser.client.command("Input.dispatchKeyEvent", {
        "type": "char", "key": name, "code": dom_code, "text": text, "windowsVirtualKeyCode": code})
    browser.client.command("Input.dispatchKeyEvent", {
        "type": "keyUp", "key": name, "code": dom_code, "windowsVirtualKeyCode": code})


def fresh(browser, page_path: Path) -> None:
    browser.load(page_path)
    browser.client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
    browser.evaluate("settle()", await_promise=True)
    browser.evaluate("log = []")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import windows_chrome

    clicks, popovers, keys = {}, {}, {}
    with tempfile.TemporaryDirectory(prefix="div-click-focus-oracle-") as directory:
        page_path = Path(directory) / "click-focus.html"
        page_path.write_text(PAGE, encoding="utf-8")
        with windows_chrome.WindowsChrome(
            args.chrome or windows_chrome.DEFAULT_CHROME, *VIEWPORT, 1.0
        ) as browser:
            for target in CLICK_TARGETS:
                fresh(browser, page_path)
                x, y = centre(browser, target)
                mouse(browser, "mousePressed", x, y)
                after_press = browser.evaluate("state()")
                mouse(browser, "mouseReleased", x, y)
                browser.evaluate("settle()", await_promise=True)
                clicks[target] = {
                    "after_press": after_press,
                    "after_click": browser.evaluate("state()"),
                    "log": browser.evaluate("log"),
                }
            scenarios = {
                # The source shows the popover by script, as a component does.
                "source_press": ("src", "p1",
                                 "document.getElementById('p1').showPopover({source: document.getElementById('src')})",
                                 None),
                "source_press_toggling": ("src", "p1",
                                          "document.getElementById('p1').showPopover({source: document.getElementById('src')})",
                                          "document.getElementById('src').addEventListener('click', () =>"
                                          " document.getElementById('p1').togglePopover({source: document.getElementById('src')}))"),
                "invoker_press": ("invoker", "p2", None, None),
            }
            for name, (button, popover, show, listener) in scenarios.items():
                fresh(browser, page_path)
                x, y = centre(browser, button)
                if show is None:
                    mouse(browser, "mousePressed", x, y)
                    mouse(browser, "mouseReleased", x, y)
                else:
                    browser.evaluate(show)
                if listener:
                    browser.evaluate(listener)
                browser.evaluate("settle()", await_promise=True)
                browser.evaluate("log = []")
                opened = browser.evaluate("openState()")
                mouse(browser, "mousePressed", x, y)
                after_press = browser.evaluate("openState()")
                mouse(browser, "mouseReleased", x, y)
                browser.evaluate("settle()", await_promise=True)
                popovers[name] = {
                    "open_before": opened,
                    "open_after_press": after_press,
                    "open_after_click": browser.evaluate("openState()"),
                    "log": browser.evaluate("log"),
                }
            for name in ["Enter", " "]:
                fresh(browser, page_path)
                browser.evaluate("document.getElementById('link').focus()")
                browser.evaluate("log = []")
                key(browser, name)
                browser.evaluate("settle()", await_promise=True)
                keys[name] = {"log": browser.evaluate("log"), "state": browser.evaluate("state()")}
    oracle = {
        "chromium": windows_chrome.CHROMIUM_VERSION,
        "platform": "windows",
        "viewport": VIEWPORT,
        "page": PAGE,
        "clicks": clicks,
        "popovers": popovers,
        "keys": keys,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(oracle, indent=1) + "\n", encoding="utf-8", newline="\n")
    for section in ("clicks", "popovers", "keys"):
        for name, result in oracle[section].items():
            print(section, name, json.dumps(result))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
