"""Record pinned Chromium 147's `contextmenu` event for
`divui/tests/contextmenu_oracle.rs`: its target and moment for the secondary
mouse button, and its target and client point for Shift+F10 and the menu
key.

Mouse scenarios press the secondary button on one point and release it on
another (or the same) point; one makes `body` `pointer-events: none` until
the `pointerdown` handler removes it. Key scenarios focus a button, a text
field with its caret placed, or nothing, and press Shift+F10 or the
ContextMenu key. Every `contextmenu` is cancelled, so no menu opens.

Trusted input goes through the DevTools input domain, and the page is
emulated as focused. Windows only: the pinned Windows Chrome-for-Testing,
at device scale 1, so the moment recorded is Windows Chromium's.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests/fidelity/fixtures/contextmenu-v1/chromium-windows.json"
VIEWPORT = (800, 600)

PAGE = """<!DOCTYPE html>
<html><head><style>
body { margin: 0; font: 16px/20px sans-serif; }
.box { position: absolute; width: 160px; height: 40px; margin: 0; padding: 0; border: 0; }
</style></head>
<body>
<div id="wrap" style="position: absolute; left: 0; top: 0; width: 600px; height: 200px">
  <div id="a" class="box" style="left: 20px; top: 20px">a</div>
  <div id="b" class="box" style="left: 300px; top: 20px">b</div>
</div>
<button id="button" class="box" style="left: 20px; top: 300px">button</button>
<input id="field" class="box" style="left: 300px; top: 300px; font: 16px monospace" value="abcdefghij">
<textarea id="area" class="box" style="left: 500px; top: 300px; height: 100px; font: 16px/20px monospace">first
second line
third</textarea>
<button id="odd" class="box" style="left: 20.5px; top: 400.25px; width: 101px; height: 31px">odd</button>
<script>
window.log = [];
const name = el => el ? (el.id || el.nodeName) : null;
for (const type of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click', 'auxclick',
                    'keydown', 'keyup']) {
  window.addEventListener(type, e => log.push([type, name(e.target)]), true);
}
window.prevent = null;
for (const type of ['keydown', 'keyup']) {
  window.addEventListener(type, e => {
    if (prevent && prevent[0] === type && prevent[1] === e.key) e.preventDefault();
  });
}
window.addEventListener('contextmenu', e => {
  e.preventDefault();
  log.push(['contextmenu', name(e.target), e.clientX, e.clientY, e.button, e.buttons]);
}, true);
window.settle = () => new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve, 0)));
window.rects = () => Object.fromEntries(['a', 'b', 'wrap', 'button', 'field', 'area', 'odd'].map(id => {
  const r = document.getElementById(id).getBoundingClientRect();
  return [id, [r.x, r.y, r.width, r.height]];
}));
</script>
</body></html>
"""

# name: (press point, release point, script before the press)
MOUSE = {
    "same_element": ((100, 40), (100, 40), None),
    "press_a_release_b": ((100, 40), (380, 40), None),
    "press_a_release_outside_wrap": ((100, 40), (700, 500), None),
    "body_pointer_events_none": (
        (100, 40), (100, 40),
        "document.body.style.pointerEvents = 'none';"
        "window.addEventListener('pointerdown', () => { document.body.style.pointerEvents = ''; },"
        " {capture: true, once: true})",
    ),
    "body_pointer_events_none_release_b": (
        (100, 40), (380, 40),
        "document.body.style.pointerEvents = 'none';"
        "window.addEventListener('pointerdown', () => { document.body.style.pointerEvents = ''; },"
        " {capture: true, once: true})",
    ),
}

# name: (focus script, key)
KEYS = {
    "button_shift_f10": ("document.getElementById('button').focus()", "shift_f10"),
    "button_menu_key": ("document.getElementById('button').focus()", "menu"),
    "field_shift_f10": ("const f = document.getElementById('field'); f.focus(); f.setSelectionRange(4, 4)",
                        "shift_f10"),
    "field_menu_key": ("const f = document.getElementById('field'); f.focus(); f.setSelectionRange(4, 4)",
                       "menu"),
    "field_selection_menu_key": (
        "const f = document.getElementById('field'); f.focus(); f.setSelectionRange(2, 6)", "menu"),
    "area_line_two_menu_key": (
        "const f = document.getElementById('area'); f.focus(); f.setSelectionRange(9, 9)", "menu"),
    "odd_button_menu_key": ("document.getElementById('odd').focus()", "menu"),
    "button_menu_key_keydown_prevented": (
        "document.getElementById('button').focus(); prevent = ['keydown', 'ContextMenu']", "menu"),
    "button_menu_key_keyup_prevented": (
        "document.getElementById('button').focus(); prevent = ['keyup', 'ContextMenu']", "menu"),
    "button_shift_f10_keydown_prevented": (
        "document.getElementById('button').focus(); prevent = ['keydown', 'F10']", "shift_f10"),
    "nothing_shift_f10": ("document.activeElement && document.activeElement.blur()", "shift_f10"),
    "nothing_menu_key": ("document.activeElement && document.activeElement.blur()", "menu"),
}


def mouse(browser, kind: str, x: float, y: float, buttons: int) -> None:
    params = {"type": kind, "x": x, "y": y, "buttons": buttons}
    if kind != "mouseMoved":
        params.update({"button": "right", "clickCount": 1})
    browser.client.command("Input.dispatchMouseEvent", params)


def key(browser, which: str) -> None:
    if which == "shift_f10":
        events = [("rawKeyDown", "Shift", "ShiftLeft", 16, 8), ("rawKeyDown", "F10", "F10", 121, 8),
                  ("keyUp", "F10", "F10", 121, 8), ("keyUp", "Shift", "ShiftLeft", 16, 0)]
    else:
        events = [("rawKeyDown", "ContextMenu", "ContextMenu", 93, 0),
                  ("keyUp", "ContextMenu", "ContextMenu", 93, 0)]
    for kind, key_name, code, vk, modifiers in events:
        browser.client.command("Input.dispatchKeyEvent", {
            "type": kind, "key": key_name, "code": code, "windowsVirtualKeyCode": vk,
            "modifiers": modifiers})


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

    mouse_results, key_results = {}, {}
    with tempfile.TemporaryDirectory(prefix="div-contextmenu-oracle-") as directory:
        page_path = Path(directory) / "contextmenu.html"
        page_path.write_text(PAGE, encoding="utf-8")
        with windows_chrome.WindowsChrome(
            args.chrome or windows_chrome.DEFAULT_CHROME, *VIEWPORT, 1.0
        ) as browser:
            fresh(browser, page_path)
            rects = browser.evaluate("rects()")
            for name, (press, release, script) in MOUSE.items():
                fresh(browser, page_path)
                if script:
                    browser.evaluate(script)
                mouse(browser, "mouseMoved", *press, 0)
                browser.evaluate("log = []")
                mouse(browser, "mousePressed", *press, 2)
                log_after_press = browser.evaluate("log.length")
                if release != press:
                    mouse(browser, "mouseMoved", *release, 2)
                mouse(browser, "mouseReleased", *release, 0)
                browser.evaluate("settle()", await_promise=True)
                mouse_results[name] = {
                    "press": press, "release": release,
                    "events_after_press": log_after_press,
                    "log": browser.evaluate("log"),
                }
            for name, (script, which) in KEYS.items():
                fresh(browser, page_path)
                browser.evaluate(script)
                browser.evaluate("log = []")
                key(browser, which)
                browser.evaluate("settle()", await_promise=True)
                key_results[name] = {"log": browser.evaluate("log")}
    oracle = {
        "chromium": windows_chrome.CHROMIUM_VERSION,
        "platform": "windows",
        "viewport": VIEWPORT,
        "page": PAGE,
        "rects": rects,
        "mouse": mouse_results,
        "keys": key_results,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(oracle, indent=1) + "\n", encoding="utf-8", newline="\n")
    print("rects", json.dumps(rects))
    for section in ("mouse", "keys"):
        for name, result in oracle[section].items():
            print(section, name, json.dumps(result))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
