"""Record pinned Chromium 147 on Windows for `divui/tests/datalist_oracle.rs`:
the picker indicator of a text field with a `list` (pixels unfocused,
hovered and focused, beside a field without one) and the events of a press
on it.

The suggestion list is browser UI that headless Chrome doesn't have; the
capture records that ArrowDown and Enter then pick nothing. Trusted input
goes through the DevTools input domain and the page is emulated as focused.
Windows only.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests/fidelity/fixtures/datalist-v1/chromium-windows.json"
VIEWPORT = (800, 600)

PAGE = """<!DOCTYPE html>
<html><head><style>
body { margin: 0; font: 16px/20px sans-serif; }
input { width: 200px; }
</style></head><body>
<input id="field" list="fruit"><input id="plain">
<datalist id="fruit">
<option value="apple">
<option value="Apricot jam">
<option value="pineapple" label="Pine">
<option value="banana">Yellow</option>
<option value="grape" label="purple ape">
<option value="apex" disabled>
<option>cherry text</option>
<option value="">empty</option>
<option value="apple">
</datalist>
<script>
window.log = [];
const name = el => el ? (el.id || el.nodeName) : null;
for (const type of ['keydown', 'keyup', 'beforeinput', 'input', 'change', 'focus', 'blur',
                    'pointerdown', 'mousedown', 'mouseup', 'click']) {
  window.addEventListener(type, e => {
    const entry = [type, name(e.target)];
    if (e.key) entry.push(e.key);
    if (e.inputType !== undefined) entry.push(e.inputType, e.data);
    if (type === 'input' || type === 'change') entry.push(e.target.value);
    log.push(entry);
  }, true);
}
window.box = id => {
  const r = document.getElementById(id).getBoundingClientRect();
  return [r.left, r.top, r.width, r.height];
};
window.settle = () => new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve, 50)));
</script>
</body></html>
"""

KEYS = {"ArrowDown": ("ArrowDown", 40), "Enter": ("Enter", 13)}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import windows_chrome

    results = {}
    with tempfile.TemporaryDirectory(prefix="div-datalist-oracle-") as directory:
        with windows_chrome.WindowsChrome(
            args.chrome or windows_chrome.DEFAULT_CHROME, *VIEWPORT, 1.0
        ) as browser:
            command = browser.client.command

            def settle():
                browser.evaluate("settle()", await_promise=True)

            def page():
                path = Path(directory) / "page.html"
                path.write_text(PAGE, encoding="utf-8")
                browser.load(path)
                command("Emulation.setFocusEmulationEnabled", {"enabled": True})
                settle()
                browser.evaluate("document.getElementById('field').focus(); log = []")
                settle()

            def key(name):
                code_key, code = KEYS[name]
                command("Input.dispatchKeyEvent", {"type": "rawKeyDown", "key": code_key,
                                                   "code": code_key, "windowsVirtualKeyCode": code})
                command("Input.dispatchKeyEvent", {"type": "keyUp", "key": code_key,
                                                   "code": code_key, "windowsVirtualKeyCode": code})
                settle()

            def type_text(text):
                for char in text:
                    command("Input.dispatchKeyEvent", {"type": "keyDown", "key": char,
                                                       "text": char, "unmodifiedText": char})
                    command("Input.dispatchKeyEvent", {"type": "keyUp", "key": char})
                    settle()

            def mouse(kind, x, y):
                params = {"type": kind, "x": x, "y": y, "button": "left",
                          "buttons": 1 if kind == "mousePressed" else 0, "clickCount": 1}
                if kind == "mouseMoved":
                    params["button"] = "none"
                command("Input.dispatchMouseEvent", params)

            def value():
                return browser.evaluate("document.getElementById('field').value")

            def events():
                return browser.evaluate("log.splice(0)")

            # Headless Chrome has no suggestion list: ArrowDown and Enter
            # after typing reach the page and pick nothing. Recorded so that
            # a Chrome that grows one shows up here.
            page()
            type_text("ap")
            events()
            key("ArrowDown")
            key("Enter")
            results["headless_list"] = {"events": events(), "value": value()}

            # The picker indicator: the field with and without a list, as
            # pixels, unfocused, hovered and focused.
            def shot(id):
                left, top, width, height = browser.evaluate(f"box('{id}')")
                return command("Page.captureScreenshot", {
                    "format": "png", "clip": {"x": left, "y": top, "width": width,
                                              "height": height, "scale": 1}})["data"]
            page()
            browser.evaluate("document.activeElement.blur()")
            mouse("mouseMoved", 700, 500)
            settle()
            indicator = {"box": browser.evaluate("box('field')"), "unfocused": shot("field"),
                         "plain": shot("plain")}
            left, top, width, height = indicator["box"]
            mouse("mouseMoved", left + 20, top + height / 2)
            settle()
            indicator["hovered"] = shot("field")
            mouse("mouseMoved", 700, 500)
            browser.evaluate("document.getElementById('field').focus()")
            settle()
            indicator["focused"] = shot("field")
            results["indicator"] = indicator
            # A press on the indicator opens the list in an unfocused field.
            page()
            browser.evaluate("document.activeElement.blur(); log = []")
            mouse("mouseMoved", left + width - 8, top + height / 2)
            mouse("mousePressed", left + width - 8, top + height / 2)
            mouse("mouseReleased", left + width - 8, top + height / 2)
            settle()
            press = {"events": events()}
            key("ArrowDown")
            key("Enter")
            press["down_enter_value"] = value()
            results["indicator_press"] = press

            results["user_agent"] = browser.evaluate("navigator.userAgent")

    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps({"results": results}, indent=1) + "\n", encoding="utf-8")
    print(args.output)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
