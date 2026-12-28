#!/usr/bin/env python3
"""Record what pinned Chromium 147 does when the mouse leaves the page.

A page with two nested boxes logs every pointer and mouse event that reaches
an element or the document as its target: type, target, `relatedTarget`,
`buttons` and client point. After each input it also reports which elements
match `:hover` and `:active` and which box has the pointer's capture.

The inputs go through the DevTools protocol (`Input.dispatchMouseEvent`, or
`Input.dispatchTouchEvent` for a finger) to a headless browser. A step is
`["move" | "leave" | "down" | "up" | "down2" | "up2", x, y]`, where `down2` and
`up2` are the secondary button, and a finger also has `cancel`. A `leave` is a move to a point outside the page
with no button held. With a button held the same move is no leave (the page
still gets the mouse), so it is recorded as `move`. In the `frame` scenarios the
page is in an `<iframe>` and the mouse goes to the page around it, so that the
frame's own document is left. The steps in `SCRIPTS` are no input: a script
changes the inner element, or a capture, while the pointer is at x, y. The
step `missed` is a move with no button held although no release came, as when
the button came up over another program that had taken the mouse.

A step's record has everything up to 250 ms after its input, so also what the
browser sends by itself once the page is laid out again.

Every scenario runs twice, each time in a fresh browser, and must match. The
test `crates/divui/tests/pointer_leave_oracle.rs` replays the inputs in Div.

Windows only: it uses the pinned Windows Chrome-for-Testing.
"""

from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
import html
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests/fidelity/fixtures/pointer-leave-v1/chromium-windows.json"
VIEWPORT = (400, 300)

TYPES = [
    "pointerover", "pointerenter", "pointerdown", "pointermove", "pointerup",
    "pointercancel", "pointerout", "pointerleave", "gotpointercapture",
    "lostpointercapture", "mouseover", "mouseenter", "mousedown", "mousemove",
    "mouseup", "mouseout", "mouseleave", "click", "auxclick", "contextmenu",
    "input", "change",
]

PAGE = """<!DOCTYPE html><html id="html"><head><style>
html, body { margin: 0 } body { height: 250px }
#outer, #inner { position: absolute; left: 20px; top: 20px }
#outer { width: 160px; height: 160px } #inner { width: 100px; height: 100px }
#inner { box-sizing: border-box; margin: 0; border: 0; padding: 0 } %(style)s
</style></head><body id="body"><div id="outer">%(inner)s</div><script>
const capture = %(capture)s;
const name = (node) => !node ? null : node === document ? "document" : node.id;
let log = [], pointer = 1;
for (const node of [document, ...document.querySelectorAll("[id]")]) {
  for (const type of %(types)s) {
    node.addEventListener(type, (e) => {
      if (e.eventPhase !== Event.AT_TARGET) return;
      log.push([type, name(e.target), name(e.relatedTarget), e.buttons, e.clientX, e.clientY]);
      if (type !== "pointerdown") return;
      if (capture === true) node.setPointerCapture(e.pointerId);
      if (capture === "release") node.releasePointerCapture(e.pointerId);
      pointer = e.pointerId;
    });
  }
}
function report() {
  const events = log;
  log = [];
  const all = [...document.querySelectorAll("[id]")];
  return {
    events,
    hover: all.filter((e) => e.matches(":hover")).map(name),
    active: all.filter((e) => e.matches(":active")).map(name),
    captured: all.filter((e) => e.hasPointerCapture(pointer)).map(name),
  };
}
</script></body></html>"""

FRAME = ('<!DOCTYPE html><html><body style="margin: 0"><iframe style="position: absolute; left: 0;'
         ' top: 0; width: 250px; height: 250px; border: 0" srcdoc="%s"></iframe></body></html>')

IN, AGAIN, OUTER, BODY, HTML = (60, 60), (70, 65), (30, 150), (300, 60), (300, 280)
LEFT, RIGHT, BELOW = (-20, 60), (500, 60), (60, 400)

DIV, BUTTON = '<div id="inner"></div>', '<button id="inner"></button>'
RANGE = '<input id="inner" type="range">'
TEXT = '<input id="inner" value="some words in a field">'
LIST = ('<select id="inner" size="4"><option>a<option>b<option>c<option>d<option>e<option>f'
        '</select>')
ROW = (60, 100)
WIDE = "#outer { width: 900px }"
TOUCH = {"pointer": "touch", "style": "html { touch-action: none }"}

# name: (steps, what differs from a mouse on the page without a capture)
SCENARIOS = {
    "leave": ([
        ("move", *IN), ("leave", *LEFT), ("move", *IN), ("leave", *RIGHT),
        ("move", *IN), ("leave", *BELOW)], {}),
    "leave-from-ancestors": ([
        ("move", *OUTER), ("leave", *LEFT), ("move", *BODY), ("leave", *RIGHT),
        ("move", *HTML), ("leave", *BELOW)], {}),
    "leave-twice": ([
        ("move", *IN), ("leave", *LEFT), ("leave", *BELOW), ("move", *AGAIN)], {}),
    "pressed-released-outside": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("up", *LEFT), ("leave", *BELOW),
        ("move", *IN)], {}),
    "pressed-released-inside": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("move", *AGAIN), ("up", *AGAIN),
        ("leave", *LEFT)], {}),
    "pressed-two-buttons": ([
        ("move", *IN), ("down", *IN), ("down2", *IN), ("move", *LEFT), ("up", *LEFT),
        ("move", *BELOW), ("up2", *BELOW), ("leave", *BELOW)], {}),
    "pressed-secondary": ([
        ("move", *IN), ("down2", *IN), ("move", *LEFT), ("move", *BELOW), ("up2", *BELOW),
        ("leave", *BELOW)], {}),
    "pressed-secondary-first-up": ([
        ("move", *IN), ("down", *IN), ("down2", *IN), ("move", *LEFT), ("up2", *LEFT),
        ("move", *BELOW), ("move", *AGAIN), ("move", *LEFT), ("up", *LEFT), ("leave", *LEFT)],
        {}),
    "captured-two-buttons": ([
        ("move", *IN), ("down", *IN), ("down2", *IN), ("move", *LEFT), ("up", *LEFT),
        ("move", *BELOW), ("up2", *BELOW), ("leave", *BELOW)], {"capture": True}),
    "pressed-release-missed": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("missed", *AGAIN), ("move", *IN),
        ("leave", *LEFT)], {}),
    "captured-release-missed": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("missed", *AGAIN), ("move", *IN),
        ("leave", *LEFT), ("move", *IN), ("down", *IN), ("up", *IN)], {"capture": True}),
    "range-release-missed": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("missed", *AGAIN), ("move", *IN),
        ("leave", *LEFT)], {"inner": RANGE}),
    "pressed-content-outside": ([
        ("move", *IN), ("down", *IN), ("move", *RIGHT), ("up", *RIGHT), ("leave", *RIGHT)],
        {"style": WIDE}),
    "pressed-then-removed": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("remove", *LEFT), ("move", *BELOW),
        ("up", *BELOW), ("leave", *BELOW)], {}),
    "pressed-button": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("up", *LEFT), ("leave", *LEFT)],
        {"inner": BUTTON}),
    "pressed-range": ([
        ("move", *IN), ("down", *IN), ("move", *AGAIN), ("move", *RIGHT), ("move", *AGAIN),
        ("move", *LEFT), ("up", *LEFT), ("leave", *LEFT)], {"inner": RANGE}),
    "pressed-text-field": ([
        ("move", *IN), ("down", *IN), ("move", *AGAIN), ("move", *RIGHT), ("up", *RIGHT),
        ("leave", *RIGHT)], {"inner": TEXT}),
    "captured-released-outside": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("move", *BELOW), ("up", *BELOW),
        ("leave", *LEFT), ("move", *IN)], {"capture": True}),
    "captured-released-inside": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("up", *AGAIN), ("leave", *LEFT)],
        {"capture": True}),
    "captured-back-released-inside": ([
        ("move", *IN), ("down", *IN), ("move", *AGAIN), ("move", *LEFT), ("move", *BELOW),
        ("move", *BODY), ("move", *AGAIN), ("up", *AGAIN), ("leave", *LEFT)],
        {"capture": True}),
    "captured-back-released-outside": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("move", *AGAIN), ("move", *RIGHT),
        ("up", *RIGHT), ("leave", *RIGHT), ("move", *IN)], {"capture": True}),
    "captured-then-removed": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("remove", *LEFT), ("move", *BELOW),
        ("up", *BELOW), ("leave", *BELOW), ("move", *IN)], {"capture": True}),
    "captured-then-disabled": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("disable", *LEFT), ("move", *BELOW),
        ("up", *BELOW), ("leave", *BELOW), ("move", *IN)],
        {"capture": True, "inner": BUTTON}),
    "prevented-mouse": ([
        ("prevent-mouse", *IN), ("move", *IN), ("down", *IN), ("move", *LEFT), ("move", *AGAIN),
        ("move", *LEFT), ("up", *LEFT), ("leave", *LEFT), ("move", *IN)], {}),
    "prevented-pointer-captured": ([
        ("prevent-pointer", *IN), ("move", *IN), ("down", *IN), ("move", *LEFT),
        ("move", *AGAIN), ("move", *LEFT), ("up", *LEFT), ("leave", *LEFT), ("move", *IN)],
        {"capture": True}),
    "released-only": ([("move", *OUTER), ("up", *IN), ("leave", *LEFT)], {}),
    "again-without-leave": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("up", *LEFT), ("move", *IN),
        ("down", *IN), ("up", *IN), ("leave", *LEFT)], {}),
    "pressed-again-other-held": ([
        ("move", *IN), ("down", *IN), ("down2", *IN), ("up", *IN), ("down", *IN),
        ("move", *LEFT), ("up2", *LEFT), ("move", *BELOW), ("up", *BELOW), ("leave", *BELOW)],
        {}),
    "missed-outside": ([
        ("move", *IN), ("down", *IN), ("missed", *LEFT), ("move", *IN)], {}),
    "captured-missed-outside": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("missed", *BELOW), ("move", *IN)],
        {"capture": True}),
    "captured-secondary-first-up": ([
        ("move", *IN), ("down", *IN), ("down2", *IN), ("move", *LEFT), ("up2", *LEFT),
        ("move", *BELOW), ("up", *BELOW), ("leave", *BELOW), ("move", *IN)], {"capture": True}),
    "captured-then-hidden": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("hide", *LEFT), ("move", *BELOW),
        ("move", *AGAIN), ("up", *AGAIN), ("leave", *LEFT)], {"capture": True}),
    "capture-released": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("release", *LEFT), ("move", *BELOW),
        ("move", *AGAIN), ("up", *AGAIN), ("leave", *LEFT)], {"capture": True}),
    "capture-set-outside": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("capture", *LEFT), ("move", *BELOW),
        ("up", *BELOW), ("leave", *BELOW), ("move", *IN)], {}),
    "capture-outer": ([
        ("move", *IN), ("down", *IN), ("capture-outer", *IN), ("move", *LEFT), ("move", *AGAIN),
        ("move", *LEFT), ("up", *LEFT), ("leave", *LEFT), ("move", *IN)], {}),
    "range-two-buttons": ([
        ("move", *IN), ("down", *IN), ("down2", *IN), ("move", *LEFT), ("up", *LEFT),
        ("move", *RIGHT), ("move", *AGAIN), ("up2", *AGAIN), ("leave", *LEFT)],
        {"inner": RANGE}),
    "range-disabled": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("disable", *LEFT), ("move", *RIGHT),
        ("move", *AGAIN), ("up", *AGAIN), ("leave", *LEFT)], {"inner": RANGE}),
    "range-removed": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("remove", *LEFT), ("move", *RIGHT),
        ("up", *RIGHT), ("leave", *LEFT)], {"inner": RANGE}),
    "list-released-outside": ([
        ("move", *IN), ("down", *IN), ("move", *ROW), ("move", *BELOW), ("up", *BELOW),
        ("leave", *BELOW)], {"inner": LIST}),
    "list-release-missed": ([
        ("move", *IN), ("down", *IN), ("move", *ROW), ("move", *LEFT), ("missed", *AGAIN),
        ("move", *ROW), ("move", *IN), ("leave", *LEFT)], {"inner": LIST}),
    "pen-captured": ([
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("move", *AGAIN), ("move", *LEFT),
        ("up", *LEFT), ("leave", *LEFT), ("move", *IN)], {"capture": True, "pointer": "pen"}),
    "touch-cancelled": ([
        ("down", *IN), ("move", *LEFT), ("cancel", *LEFT)], {"capture": "release", **TOUCH}),
    "touch-range": ([
        ("down", *IN), ("move", *LEFT), ("move", *RIGHT), ("up", *RIGHT)],
        {"capture": "keep", "inner": RANGE, **TOUCH}),
    "pen": ([
        ("move", *IN), ("leave", *LEFT), ("move", *IN), ("down", *IN), ("move", *LEFT),
        ("up", *LEFT), ("leave", *LEFT)], {"pointer": "pen"}),
    "touch": ([
        ("down", *IN), ("move", *LEFT), ("move", *BELOW), ("up", *BELOW)],
        {"capture": "keep", **TOUCH}),
    "touch-without-capture": ([
        ("down", *IN), ("move", *LEFT), ("move", *AGAIN), ("move", *BELOW), ("up", *BELOW)],
        {"capture": "release", **TOUCH}),
    "frame-leave": ([
        ("move", *IN), ("leave", *BODY), ("move", *OUTER), ("leave", *HTML), ("move", *IN)],
        {"frame": True}),
}
DEFAULTS = {"frame": False, "capture": False, "pointer": "mouse", "inner": DIV, "style": ""}

# After a layout the browser looks again at what is under a resting mouse, and
# sends what follows from that a moment later. The wait should include it, or the
# load of the machine decides which step gets those events: at 30 ms
# `captured-then-removed` came out in two ways, 2 to 2. At 250 ms one run in
# about 50 still differed. Then the two runs aren't equal and nothing is written:
# run the script again.
FRAMES = ("new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() =>"
          " setTimeout(done, 250))))")
MOUSE = {"move": "mouseMoved", "leave": "mouseMoved", "down": "mousePressed",
         "up": "mouseReleased", "down2": "mousePressed", "up2": "mouseReleased"}
TOUCHES = {"down": "touchStart", "move": "touchMove", "up": "touchEnd", "cancel": "touchCancel"}
INNER = 'document.getElementById("inner")'
SCRIPTS = {
    "remove": f"{INNER}.remove()",
    "disable": f"{INNER}.disabled = true",
    "hide": f'{INNER}.style.display = "none"',
    "capture": f"{INNER}.setPointerCapture(pointer)",
    "capture-outer": 'document.getElementById("outer").setPointerCapture(pointer)',
    "release": f"{INNER}.releasePointerCapture(pointer)",
    "prevent-pointer": f'{INNER}.addEventListener("pointerdown", (e) => e.preventDefault())',
    "prevent-mouse": f'{INNER}.addEventListener("mousedown", (e) => e.preventDefault())',
}


def run(windows_chrome, chrome: Path, steps, options: dict) -> list[dict]:
    options = {**DEFAULTS, **options}
    page = PAGE % {"capture": json.dumps(options["capture"]), "types": json.dumps(TYPES),
                   "inner": options["inner"], "style": options["style"]}
    in_frame = options["frame"]
    if in_frame:
        page = FRAME % html.escape(page)
    records = []
    with tempfile.TemporaryDirectory(prefix="div-pointer-leave-") as directory:
        path = Path(directory) / "page.html"
        path.write_text(page, encoding="utf-8")
        with windows_chrome.WindowsChrome(chrome, *VIEWPORT, 1.0) as browser:
            browser.load(path)
            held = 0
            for kind, x, y in steps:
                if kind == "leave" and held:
                    raise ValueError("a held button keeps the mouse in the page")
                bit = 2 if kind.endswith("2") else 1
                if kind == "missed":
                    held, kind = 0, "move"
                if kind in SCRIPTS:
                    browser.evaluate(SCRIPTS[kind])
                elif options["pointer"] == "touch":
                    browser.client.command("Input.dispatchTouchEvent", {
                        "type": TOUCHES[kind],
                        "touchPoints": [] if kind in ("up", "cancel")
                        else [{"x": x, "y": y, "id": 0}],
                    })
                else:
                    changes = kind not in ("move", "leave")
                    held = held | bit if kind.startswith("down") else (
                        held & ~bit if kind.startswith("up") else held)
                    button = {0: "none", 1: "left", 2: "right"}[
                        bit if changes else held & 1 or held]
                    browser.client.command("Input.dispatchMouseEvent", {
                        "type": MOUSE[kind], "x": x, "y": y, "button": button,
                        "buttons": held, "pointerType": options["pointer"],
                        **({"clickCount": 1} if changes else {}),
                    })
                browser.evaluate(FRAMES, await_promise=True)
                records.append(browser.evaluate("frames[0].report()" if in_frame else "report()"))
    return records


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import windows_chrome

    chrome = args.chrome or windows_chrome.DEFAULT_CHROME
    with ThreadPoolExecutor(4) as pool:
        runs = {name: [pool.submit(run, windows_chrome, chrome, *scenario) for _ in range(2)]
                for name, scenario in SCENARIOS.items()}
    scenarios = {}
    for name, (steps, options) in SCENARIOS.items():
        first, second = (future.result() for future in runs[name])
        if first != second:
            raise RuntimeError(f"{name}: the two captures differ")
        scenarios[name] = {
            **DEFAULTS,
            **options,
            "steps": [{"input": step, **record} for step, record in zip(steps, first)],
        }
    result = {
        "chromium": windows_chrome.CHROMIUM_VERSION,
        "chrome_sha256": windows_chrome.CHROME_SHA256,
        "platform": "windows",
        "method": "headless CDP mouse, pen and touch input, 1x",
        "viewport": list(VIEWPORT),
        "page": PAGE,
        "event": "type, target, relatedTarget, buttons, clientX, clientY",
    }
    blocks = []
    for name, scenario in scenarios.items():
        steps = ",\n".join("   " + json.dumps(step) for step in scenario.pop("steps"))
        head = json.dumps(scenario)[:-1]
        blocks.append(f'  {json.dumps(name)}: {head}, "steps": [\n{steps}\n  ]}}')
    text = json.dumps(result, indent=1)[:-2] + ',\n "scenarios": {\n' + ",\n".join(blocks) + "\n }\n}"
    scenarios = json.loads(text)["scenarios"]
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(text + "\n", encoding="utf-8", newline="\n")
    events = sum(len(step["events"]) for s in scenarios.values() for step in s["steps"])
    print(f"{len(scenarios)} scenarios, {events} events")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
