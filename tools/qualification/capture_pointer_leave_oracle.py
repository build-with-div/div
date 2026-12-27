#!/usr/bin/env python3
"""Record what pinned Chromium 147 does when the mouse leaves the page.

A page with two nested boxes logs every pointer and mouse event that reaches
an element or the document as its target: type, target, `relatedTarget`,
`buttons` and client point. After each input it also reports which elements
match `:hover` and `:active` and which box has the pointer's capture.

The inputs go through the DevTools protocol (`Input.dispatchMouseEvent`) to a
headless browser. A step is `["move" | "leave" | "down" | "up", x, y]`. A
`leave` is a move to a point outside the page with no button held. With a
button held the same move is no leave (the page still gets the mouse), so it is
recorded as `move`. In the `frame` scenarios the page is in an `<iframe>` and
the mouse goes to the page around it, so that the frame's own document is left.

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
    "mouseup", "mouseout", "mouseleave", "click",
]

PAGE = """<!DOCTYPE html><html id="html"><head><style>
html, body { margin: 0 } body { height: 250px }
div { position: absolute; left: 20px; top: 20px }
#outer { width: 160px; height: 160px } #inner { width: 100px; height: 100px }
</style></head><body id="body"><div id="outer"><div id="inner"></div></div><script>
const capture = %(capture)s;
const name = (node) => !node ? null : node === document ? "document" : node.id;
let log = [];
for (const node of [document, ...document.querySelectorAll("[id]")]) {
  for (const type of %(types)s) {
    node.addEventListener(type, (e) => {
      if (e.eventPhase !== Event.AT_TARGET) return;
      log.push([type, name(e.target), name(e.relatedTarget), e.buttons, e.clientX, e.clientY]);
      if (capture && type === "pointerdown") node.setPointerCapture(e.pointerId);
    });
  }
}
function report() {
  const events = log;
  log = [];
  const all = [...document.querySelectorAll("[id]")];
  const mouse = 1;
  return {
    events,
    hover: all.filter((e) => e.matches(":hover")).map(name),
    active: all.filter((e) => e.matches(":active")).map(name),
    captured: all.filter((e) => e.hasPointerCapture(mouse)).map(name),
  };
}
</script></body></html>"""

FRAME = ('<!DOCTYPE html><html><body style="margin: 0"><iframe style="position: absolute; left: 0;'
         ' top: 0; width: 250px; height: 250px; border: 0" srcdoc="%s"></iframe></body></html>')

IN, AGAIN, OUTER, BODY, HTML = (60, 60), (70, 65), (30, 150), (300, 60), (300, 280)
LEFT, RIGHT, BELOW = (-20, 60), (500, 60), (60, 400)

# name: (in a frame, capture on pointerdown, steps)
SCENARIOS = {
    "leave": (False, False, [
        ("move", *IN), ("leave", *LEFT), ("move", *IN), ("leave", *RIGHT),
        ("move", *IN), ("leave", *BELOW)]),
    "leave-from-ancestors": (False, False, [
        ("move", *OUTER), ("leave", *LEFT), ("move", *BODY), ("leave", *RIGHT),
        ("move", *HTML), ("leave", *BELOW)]),
    "leave-twice": (False, False, [
        ("move", *IN), ("leave", *LEFT), ("leave", *BELOW), ("move", *AGAIN)]),
    "pressed-released-outside": (False, False, [
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("up", *LEFT), ("leave", *BELOW),
        ("move", *IN)]),
    "pressed-released-inside": (False, False, [
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("move", *AGAIN), ("up", *AGAIN),
        ("leave", *LEFT)]),
    "captured-released-outside": (False, True, [
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("move", *BELOW), ("up", *BELOW),
        ("leave", *LEFT), ("move", *IN)]),
    "captured-released-inside": (False, True, [
        ("move", *IN), ("down", *IN), ("move", *LEFT), ("up", *AGAIN), ("leave", *LEFT)]),
    "frame-leave": (True, False, [
        ("move", *IN), ("leave", *BODY), ("move", *OUTER), ("leave", *HTML), ("move", *IN)]),
}

FRAMES = ("new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() =>"
          " setTimeout(done, 30))))")
MOUSE = {"move": "mouseMoved", "leave": "mouseMoved", "down": "mousePressed",
         "up": "mouseReleased"}


def run(windows_chrome, chrome: Path, in_frame: bool, capture: bool, steps) -> list[dict]:
    page = PAGE % {"capture": json.dumps(capture), "types": json.dumps(TYPES)}
    if in_frame:
        page = FRAME % html.escape(page)
    records = []
    with tempfile.TemporaryDirectory(prefix="div-pointer-leave-") as directory:
        path = Path(directory) / "page.html"
        path.write_text(page, encoding="utf-8")
        with windows_chrome.WindowsChrome(chrome, *VIEWPORT, 1.0) as browser:
            browser.load(path)
            held = False
            for kind, x, y in steps:
                if kind == "leave" and held:
                    raise ValueError("a held button keeps the mouse in the page")
                changes = kind in ("down", "up")
                held = kind == "down" or (held and kind != "up")
                browser.client.command("Input.dispatchMouseEvent", {
                    "type": MOUSE[kind], "x": x, "y": y,
                    "button": "left" if changes or held else "none",
                    "buttons": int(held), **({"clickCount": 1} if changes else {}),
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
    for name, (in_frame, capture, steps) in SCENARIOS.items():
        first, second = (future.result() for future in runs[name])
        if first != second:
            raise RuntimeError(f"{name}: the two captures differ")
        scenarios[name] = {
            "frame": in_frame,
            "capture": capture,
            "steps": [{"input": step, **record} for step, record in zip(steps, first)],
        }
    result = {
        "chromium": windows_chrome.CHROMIUM_VERSION,
        "chrome_sha256": windows_chrome.CHROME_SHA256,
        "platform": "windows",
        "method": "headless CDP mouse input, 1x",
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
