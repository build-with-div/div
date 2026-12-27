"""Record pinned Chromium 147 on Windows for
`divui/tests/default_drag_oracle.rs`: what drags without a `draggable`
attribute (a link, an image, selected text), when the drag starts, the data
Chromium puts in it, and what a drop of text on a text field does.

Drags are intercepted through the DevTools input domain: Chromium fires
`dragstart` itself and hands the drag data to the client, which then moves
and drops it with `Input.dispatchDragEvent`, as the system's drag loop
would. The page is emulated as focused. Windows only, at device scale 1.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests/fidelity/fixtures/default-drag-v1/chromium-windows.json"
VIEWPORT = (800, 600)

# A 2x2 red PNG.
PIXEL = ("iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEklEQVR4nGP4z8DAwMDAxAAA"
         "BCUBBGwCWl0AAAAASUVORK5CYII=")

PAGE = """<!DOCTYPE html>
<html><head><style>
body { margin: 0; font: 16px/20px sans-serif; }
#link, #pic, #para, #plain, #nodrag, #field, #area { position: absolute; left: 20px; margin: 0; }
#link { top: 20px; }
#pic { top: 60px; width: 40px; height: 40px; }
#para { top: 120px; }
#plain { top: 160px; }
#nodrag { top: 200px; }
#field { top: 260px; width: 200px; }
#area { top: 300px; width: 200px; height: 40px; }
</style></head>
<body>
<a id="link" href="https://example.com/page">a link</a>
<img id="pic" src="data:image/png;base64,%s" alt="red">
<p id="para">drag these words please</p>
<p id="plain">plain words here</p>
<a id="nodrag" href="https://example.com/no" draggable="false">no drag</a>
<input id="field" value="abcd">
<textarea id="area"></textarea>
<script>
window.log = [];
const name = el => el ? (el.id || el.nodeName) : null;
const dt = e => e.dataTransfer ? {
  types: [...e.dataTransfer.types],
  effectAllowed: e.dataTransfer.effectAllowed,
  dropEffect: e.dataTransfer.dropEffect,
  data: Object.fromEntries([...e.dataTransfer.types].filter(t => t !== 'Files')
                           .map(t => [t, e.dataTransfer.getData(t)])),
} : null;
for (const type of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click', 'pointercancel',
                    'focus', 'blur', 'select', 'selectstart', 'change']) {
  window.addEventListener(type, e => log.push([type, name(e.target)]), true);
}
for (const type of ['beforeinput', 'input']) {
  window.addEventListener(type, e => log.push([type, name(e.target), e.inputType, e.data]), true);
}
for (const type of ['dragstart', 'dragenter', 'dragover', 'dragleave', 'drop', 'dragend']) {
  window.addEventListener(type, e => {
    log.push([type, name(e.target), e.clientX, e.clientY, type === 'dragstart' || type === 'drop' || type === 'dragend' ? dt(e) : null]);
  }, true);
}
// A click on a link that didn't drag stays on the page.
document.addEventListener('click', e => { if (e.target.closest('a')) e.preventDefault(); });
window.state = () => ({
  field: document.getElementById('field').value,
  area: document.getElementById('area').value,
  selection: getSelection().toString(),
  active: name(document.activeElement),
  fieldSelection: [document.getElementById('field').selectionStart,
                   document.getElementById('field').selectionEnd],
});
window.box = id => {
  const r = document.getElementById(id).getBoundingClientRect();
  return [r.left, r.top, r.width, r.height];
};
window.selectWords = (id, from, to) => {
  const text = document.getElementById(id).firstChild;
  getSelection().setBaseAndExtent(text, from, text, to);
};
window.settle = () => new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve, 0)));
</script>
</body></html>
""" % PIXEL


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import windows_chrome
    from capture_drag_drop_oracle import Client

    results = {}
    with tempfile.TemporaryDirectory(prefix="div-default-drag-oracle-") as directory:
        page_path = Path(directory) / "drag.html"
        page_path.write_text(PAGE, encoding="utf-8")
        with windows_chrome.WindowsChrome(
            args.chrome or windows_chrome.DEFAULT_CHROME, *VIEWPORT, 1.0
        ) as browser:
            client = Client(browser.client)

            def evaluate(expression, await_promise=False):
                result = client.command("Runtime.evaluate", {
                    "expression": expression, "awaitPromise": await_promise,
                    "returnByValue": True})
                if "exceptionDetails" in result:
                    raise RuntimeError(json.dumps(result["exceptionDetails"])[:500])
                return result.get("result", {}).get("value")
            browser.evaluate = evaluate

            def fresh(setup=""):
                browser.load(page_path)
                client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
                client.command("Input.setInterceptDrags", {"enabled": True})
                evaluate("settle()", await_promise=True)
                if setup:
                    evaluate(setup)
                evaluate("log = []")
                client.take("Input.dragIntercepted")

            def mouse(kind, x, y, buttons):
                params = {"type": kind, "x": x, "y": y, "buttons": buttons}
                if kind != "mouseMoved":
                    params.update({"button": "left", "clickCount": 1})
                elif buttons:
                    params["button"] = "left"
                client.command("Input.dispatchMouseEvent", params)

            def press_and_move(x, y, steps=12):
                """Press at (x, y) and move right a pixel at a time until a
                drag starts. Returns the move that started it and its data."""
                mouse("mouseMoved", x, y, 0)
                mouse("mousePressed", x, y, 1)
                for step in range(1, steps + 1):
                    mouse("mouseMoved", x + step, y, 1)
                    evaluate("settle()", await_promise=True)
                    intercepted = client.take("Input.dragIntercepted")
                    if intercepted:
                        return step, intercepted[0]["data"]
                mouse("mouseReleased", x + steps, y, 0)
                evaluate("settle()", await_promise=True)
                return None, None

            def drop(data, points, end="drop"):
                for index, (x, y) in enumerate(points):
                    client.command("Input.dispatchDragEvent", {
                        "type": "dragEnter" if index == 0 else "dragOver",
                        "x": x, "y": y, "data": data})
                x, y = points[-1]
                client.command("Input.dispatchDragEvent", {
                    "type": end, "x": x, "y": y, "data": data})
                evaluate("settle()", await_promise=True)

            def centre(id):
                left, top, width, height = evaluate(f"box('{id}')")
                return left + 10, top + height / 2

            boxes = {}
            fresh()
            for id in ["link", "pic", "para", "plain", "nodrag", "field", "area"]:
                boxes[id] = evaluate(f"box('{id}')")
            results["boxes"] = boxes

            # What starts a drag, after how many one-pixel moves, with what.
            starts = {}
            for name, setup, id in [
                ("link", "", "link"),
                ("image", "", "pic"),
                ("selection", "selectWords('para', 5, 16)", None),
                ("unselected_text", "", "plain"),
                ("draggable_false_link", "", "nodrag"),
            ]:
                fresh(setup)
                if id is None:
                    left, top, _, height = boxes["para"]
                    # Inside "these words".
                    x, y = left + 70, top + height / 2
                else:
                    x, y = centre(id)
                step, data = press_and_move(x, y)
                starts[name] = {"press": [x, y], "started_after_moves": step, "data": data,
                                "log": evaluate("log"), "state": evaluate("state()")}
                if data:
                    client.command("Input.dispatchDragEvent", {
                        "type": "dragCancel", "x": x + step, "y": y, "data": data})
                    evaluate("settle()", await_promise=True)
                    starts[name]["after_cancel"] = evaluate("log.splice(0)")
            results["starts"] = starts

            # Selected text dropped into the field, at a point inside its text
            # and past its end, and into the textarea.
            drops = {}
            field_left, field_top, _, field_height = boxes["field"]
            area_left, area_top, _, area_height = boxes["area"]
            for name, point in [
                ("field_middle", (field_left + 4 + 17, field_top + field_height / 2)),
                ("field_end", (field_left + 150, field_top + field_height / 2)),
                ("area", (area_left + 20, area_top + 10)),
            ]:
                fresh("selectWords('para', 5, 16)")
                left, top, _, height = boxes["para"]
                step, data = press_and_move(left + 70, top + height / 2)
                evaluate("log = []")
                drop(data, [(300, 400), point])
                drops[name] = {"point": list(point), "log": evaluate("log"),
                               "state": evaluate("state()")}
            # A link dropped into the field: its URL goes in.
            fresh()
            x, y = centre("link")
            step, data = press_and_move(x, y)
            evaluate("log = []")
            drop(data, [(300, 400), (field_left + 150, field_top + field_height / 2)])
            drops["link_into_field"] = {"log": evaluate("log"), "state": evaluate("state()")}
            # A cancelled drop listener keeps the field as it was.
            fresh("selectWords('para', 5, 16); document.getElementById('field')"
                  ".addEventListener('drop', e => e.preventDefault())")
            left, top, _, height = boxes["para"]
            step, data = press_and_move(left + 70, top + height / 2)
            evaluate("log = []")
            drop(data, [(300, 400), (field_left + 150, field_top + field_height / 2)])
            drops["drop_prevented"] = {"log": evaluate("log"), "state": evaluate("state()")}
            # A read-only field takes no drop.
            fresh("selectWords('para', 5, 16); document.getElementById('field').readOnly = true")
            step, data = press_and_move(left + 70, top + height / 2)
            evaluate("log = []")
            drop(data, [(300, 400), (field_left + 150, field_top + field_height / 2)])
            drops["read_only"] = {"log": evaluate("log"), "state": evaluate("state()")}
            results["drops"] = drops
            results["user_agent"] = evaluate("navigator.userAgent")

    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps({"results": results}, indent=1) + "\n", encoding="utf-8")
    print(args.output)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
