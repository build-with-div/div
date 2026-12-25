"""Record pinned Chromium 147's HTML drag and drop for
`divui/tests/drag_drop_oracle.rs`: the events a mouse drag of a
`draggable` element sends, with their targets, points, buttons and
`DataTransfer` state, and the events a file dragged in from outside sends.

The mouse drives the drag through the DevTools input domain with drags
intercepted: Chromium fires `dragstart` itself, hands the drag data to the
client, and the client then moves it with `Input.dispatchDragEvent`, as the
system's drag loop would. Files from outside come the same way. The page is
emulated as focused. Windows only: the pinned Windows Chrome-for-Testing at
device scale 1.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests/fidelity/fixtures/drag-drop-v1/chromium-windows.json"
VIEWPORT = (800, 600)

PAGE = """<!DOCTYPE html>
<html><head><style>
body { margin: 0; font: 16px/20px sans-serif; }
.box { position: absolute; width: 160px; height: 60px; margin: 0; }
</style></head>
<body>
<div id="src" class="box" style="left: 20px; top: 20px" draggable="true">source</div>
<div id="dst" class="box" style="left: 300px; top: 20px">target</div>
<div id="other" class="box" style="left: 300px; top: 200px">other</div>
<script>
window.log = [];
window.mode = {};
const name = el => el ? (el.id || el.nodeName) : null;
const dt = e => e.dataTransfer ? {
  types: [...e.dataTransfer.types],
  dropEffect: e.dataTransfer.dropEffect,
  effectAllowed: e.dataTransfer.effectAllowed,
  text: e.dataTransfer.getData('text/plain'),
  files: [...e.dataTransfer.files].map(f => [f.name, f.size, f.type]),
} : null;
for (const type of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click', 'pointercancel',
                    'pointerover', 'pointerout', 'pointerleave', 'mouseover', 'mouseout']) {
  window.addEventListener(type, e => log.push([type, name(e.target), e.clientX, e.clientY, e.buttons]), true);
}
for (const type of ['pointermove', 'mousemove']) {
  window.addEventListener(type, e => log.push([type, name(e.target), e.clientX, e.clientY, e.buttons]), true);
}
for (const type of ['dragstart', 'drag', 'dragenter', 'dragover', 'dragleave', 'drop', 'dragend']) {
  window.addEventListener(type, e => {
    if (type === 'dragstart') {
      if (mode.cancelStart) { e.preventDefault(); }
      else {
        e.dataTransfer.setData('text/plain', 'hello');
        if (mode.effectAllowed) e.dataTransfer.effectAllowed = mode.effectAllowed;
      }
    }
    if ((type === 'dragover' || type === 'dragenter') && mode.accept && name(e.target) === mode.accept) {
      e.preventDefault();
      if (mode.dropEffect) e.dataTransfer.dropEffect = mode.dropEffect;
    }
    if (type === 'drop') e.preventDefault();
    log.push([type, name(e.target), e.clientX, e.clientY, e.buttons, dt(e)]);
  }, true);
}
window.settle = () => new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve, 0)));
</script>
</body></html>
"""

# name: (mode, mouse path after the press, drag path, end)
# The press is at (100, 50) on `src`. `end` is "drop" to drop at the last
# drag point, "cancel" to cancel the drag there.
SCENARIOS = {
    "drop_accepted": ({"accept": "dst"}, [(101, 50), (102, 50), (103, 50), (104, 50), (105, 50),
                                          (106, 50), (107, 50), (108, 50)],
                      [(200, 50), (380, 50), (381, 51)], "drop"),
    "drop_accepted_move": ({"accept": "dst", "effectAllowed": "move", "dropEffect": "move"},
                           [(110, 50)], [(380, 50)], "drop"),
    "drop_refused": ({}, [(110, 50)], [(380, 50), (380, 230)], "drop"),
    "drop_cancelled": ({"accept": "dst"}, [(110, 50)], [(380, 50)], "cancel"),
    "leave_target": ({"accept": "dst"}, [(110, 50)], [(380, 50), (380, 230)], "drop"),
    "dragstart_cancelled": ({"cancelStart": True}, [(110, 50), (380, 50)], [], "release"),
}


class Client:
    """The page's DevTools socket, keeping the events that commands skip."""

    def __init__(self, socket):
        self.socket = socket
        self.events = []

    def command(self, method, params=None):
        socket = self.socket
        command_id = socket.next_id
        socket.next_id += 1
        request = {"id": command_id, "method": method}
        if params is not None:
            request["params"] = params
        socket._send_frame(json.dumps(request).encode())
        while True:
            message = json.loads(socket._read_message())
            if "method" in message:
                self.events.append(message)
                continue
            if message.get("id") != command_id:
                continue
            if "error" in message:
                raise RuntimeError(f"CDP {method} failed: {message['error']}")
            return message.get("result", {})

    def take(self, method):
        found = [event["params"] for event in self.events if event["method"] == method]
        self.events = [event for event in self.events if event["method"] != method]
        return found


# Controls inside a draggable element: the ones that use a press themselves
# keep it, and no drag starts.
CONTROLS = """<div id="src" draggable="true"
  style="position: absolute; left: 20px; top: 20px; width: 260px; height: 200px">
<select id="list" size="4" style="position: absolute; left: 0; top: 0; width: 100px; height: 80px">
<option>a</option><option>b</option><option>c</option><option>d</option></select>
<input id="num" type="number" value="5"
  style="position: absolute; left: 0; top: 100px; width: 100px; height: 30px; box-sizing: border-box">
<select id="drop" style="position: absolute; left: 120px; top: 0; width: 100px; height: 30px">
<option>a</option><option>b</option></select>
</div>
"""
CONTROLS_PAGE = PAGE[:PAGE.index('<div id="src"')] + CONTROLS + PAGE[PAGE.index("<script>"):]
# Where each press goes, and the four moves' step.
CONTROL_PRESSES = {
    "beside_controls": ((270, 210), (-5, 0)),
    "list_box": ((50, 30), (5, 12)),
    "spin_button": ((112, 128), (-5, 0)),
    "number_text": ((40, 135), (5, 0)),
    "drop_down": ((180, 35), (5, 0)),
}
CONTROL_STATE = """({list: list.selectedIndex, num: num.value,
  open: document.getElementById('drop').matches(':open'), focus: document.activeElement.id})"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import windows_chrome

    results = {}
    with tempfile.TemporaryDirectory(prefix="div-drag-oracle-") as directory:
        page_path = Path(directory) / "drag.html"
        page_path.write_text(PAGE, encoding="utf-8")
        dropped = Path(directory) / "notes.txt"
        dropped.write_text("twelve bytes", encoding="utf-8")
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

            def fresh(mode):
                browser.load(page_path)
                client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
                client.command("Input.setInterceptDrags", {"enabled": True})
                browser.evaluate(f"mode = {json.dumps(mode)}")
                browser.evaluate("settle()", await_promise=True)

            def mouse(kind, x, y, buttons):
                params = {"type": kind, "x": x, "y": y, "buttons": buttons}
                if kind != "mouseMoved":
                    params.update({"button": "left", "clickCount": 1})
                elif buttons:
                    params["button"] = "left"
                client.command("Input.dispatchMouseEvent", params)

            for name, (mode, moves, drags, end) in SCENARIOS.items():
                fresh(mode)
                mouse("mouseMoved", 100, 50, 0)
                browser.evaluate("log = []")
                mouse("mousePressed", 100, 50, 1)
                started_after = None
                for index, (x, y) in enumerate(moves):
                    mouse("mouseMoved", x, y, 1)
                    # A round trip through the page lets the drag notice
                    # that this move caused arrive before the next move.
                    browser.evaluate("settle()", await_promise=True)
                    if started_after is None and client.take("Input.dragIntercepted"):
                        started_after = index
                        break
                data = None
                if started_after is not None:
                    # The operations the source allows, as the system's drag
                    # would carry them: copy 1, link 2, move 16.
                    mask = {"move": 16, "copy": 1, "link": 2}.get(mode.get("effectAllowed"), 1 | 2 | 16)
                    data = {"items": [{"mimeType": "text/plain", "data": "hello"}],
                            "dragOperationsMask": mask}
                drag_points = drags if data else []
                for x, y in drag_points:
                    kind = "dragEnter" if (x, y) == drag_points[0] else "dragOver"
                    client.command("Input.dispatchDragEvent",
                                   {"type": kind, "x": x, "y": y, "data": data})
                if data and end in ("drop", "cancel"):
                    x, y = drag_points[-1]
                    client.command("Input.dispatchDragEvent",
                                   {"type": "drop" if end == "drop" else "dragCancel",
                                    "x": x, "y": y, "data": data})
                if not data or end == "release":
                    last = (moves or [(100, 50)])[-1]
                    mouse("mouseReleased", *last, 0)
                browser.evaluate("settle()", await_promise=True)
                results[name] = {
                    "mode": mode, "moves": moves, "drags": drags, "end": end,
                    "drag_started_after_moves": None if started_after is None else started_after + 1,
                    "log": browser.evaluate("log"),
                }

            controls = {}
            scenario_page = page_path
            page_path = Path(directory) / "controls.html"
            page_path.write_text(CONTROLS_PAGE, encoding="utf-8")
            for name, ((x, y), (step_x, step_y)) in CONTROL_PRESSES.items():
                fresh({})
                mouse("mouseMoved", x, y, 0)
                browser.evaluate("log = []")
                mouse("mousePressed", x, y, 1)
                pressed = browser.evaluate(CONTROL_STATE)
                for index in range(1, 5):
                    mouse("mouseMoved", x + step_x * index, y + step_y * index, 1)
                    browser.evaluate("settle()", await_promise=True)
                controls[name] = {
                    "press": (x, y), "step": (step_x, step_y), "pressed": pressed,
                    "moved": browser.evaluate(CONTROL_STATE),
                    "dragstart": browser.evaluate("log.some(entry => entry[0] === 'dragstart')"),
                }
                client.take("Input.dragIntercepted")
            page_path = scenario_page

            # A file dragged in from outside the page and dropped on `dst`,
            # then one dragged over and taken away.
            for name, end in (("file_drop", "drop"), ("file_cancel", "dragCancel")):
                fresh({"accept": "dst"})
                browser.evaluate("log = []")
                data = {"items": [], "files": [str(dropped)], "dragOperationsMask": 1}
                for kind, (x, y) in (("dragEnter", (200, 50)), ("dragOver", (380, 50))):
                    client.command("Input.dispatchDragEvent",
                                   {"type": kind, "x": x, "y": y, "data": data})
                client.command("Input.dispatchDragEvent",
                               {"type": end, "x": 380, "y": 50, "data": data})
                browser.evaluate("settle()", await_promise=True)
                results[name] = {"end": end, "log": browser.evaluate("log")}
    oracle = {
        "chromium": windows_chrome.CHROMIUM_VERSION,
        "platform": "windows",
        "viewport": VIEWPORT,
        "page": PAGE,
        "scenarios": results,
        "controls_page": CONTROLS_PAGE,
        "controls": controls,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(oracle, indent=1) + "\n", encoding="utf-8", newline="\n")
    for name, result in results.items():
        print(name, result.get("drag_started_after_moves"))
        for entry in result["log"]:
            print("   ", json.dumps(entry))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
