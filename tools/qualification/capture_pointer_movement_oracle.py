#!/usr/bin/env python3
"""Capture `movementX` and `movementY` of pinned Chromium 147's mouse and pointer events.

The page logs every mouse and pointer event of two boxes with its client point
and its movement, while CDP moves, presses and drags the mouse and a finger
over it. `crates/divui/tests/pointer_movement.rs` replays the inputs.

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
FIXTURE = ROOT / "tests/fidelity/fixtures/pointer-movement-v1/chromium-linux.json"
WIDTH, HEIGHT = 400, 300

PAGE = """<!DOCTYPE html>
<style>body { margin: 0 } div { position: absolute; width: 100px; height: 100px }</style>
<div id="a" style="left: 20px; top: 20px"></div>
<div id="b" style="left: 120px; top: 20px"></div>
<script>
window.log = [];
for (const type of ["pointerover", "pointerenter", "pointerdown", "pointermove", "pointerup",
                    "pointerout", "pointerleave", "pointercancel", "mouseover", "mouseenter",
                    "mousedown", "mousemove", "mouseup", "mouseout", "mouseleave", "click",
                    "dblclick", "auxclick", "contextmenu"])
  for (const id of ["a", "b"])
    document.getElementById(id).addEventListener(type, e => {
      if (e.target === e.currentTarget)
        log.push([type, id, e.clientX, e.clientY, e.movementX, e.movementY]);
    });
</script>
"""

SCENARIOS = {
    "hover": [["move", 30, 30], ["move", 45, 33], ["move", 45, 33], ["move", 130, 60],
              ["move", 126, 70]],
    "fraction": [["move", 30, 30], ["move", 40.5, 30.25], ["move", 41, 31]],
    "drag": [["move", 30, 30], ["down", 30, 30], ["move", 50, 40], ["move", 140, 45],
             ["up", 140, 45], ["move", 141, 47]],
    "jump": [["move", 30, 30], ["down", 60, 60], ["up", 70, 65], ["move", 80, 80]],
    "outside": [["move", 30, 30], ["move", 300, 250], ["move", 40, 40]],
    "touch": [["touch", "touchStart", 40, 40], ["touch", "touchMove", 80, 45],
              ["touch", "touchMove", 90, 60], ["touch", "touchEnd", 90, 60]],
}


def record(chrome: Path, directory: Path, steps: list) -> list:
    page = directory / "page.html"
    page.write_text(PAGE, encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(page)
        command = browser.client.command
        command("Emulation.setTouchEmulationEnabled", {"enabled": True, "maxTouchPoints": 1})
        records, held = [], 0
        for step in steps:
            if step[0] == "touch":
                _, kind, x, y = step
                points = [] if kind == "touchEnd" else [{"x": x, "y": y, "id": 1}]
                command("Input.dispatchTouchEvent", {"type": kind, "touchPoints": points})
            else:
                kind, x, y = step
                held = {"down": 1, "up": 0}.get(kind, held)
                command("Input.dispatchMouseEvent", {
                    "type": {"move": "mouseMoved", "down": "mousePressed", "up": "mouseReleased"}[kind],
                    "x": x, "y": y, "buttons": held,
                    "button": "none" if kind == "move" and not held else "left",
                    "clickCount": 0 if kind == "move" else 1})
            browser.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))",
                             await_promise=True)
            records.append(browser.evaluate("log.splice(0)"))
        return records


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-pointer-movement-") as name:
        runs = [{key: record(args.chrome, Path(name), steps) for key, steps in SCENARIOS.items()}
                for _ in range(2)]
    if runs[0] != runs[1]:
        raise RuntimeError("two captures differ")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    lines = [f'  {json.dumps(key)}: {{"steps": {json.dumps(steps)},\n   "events": [\n    '
             + ",\n    ".join(json.dumps(row) for row in runs[0][key]) + "]}"
             for key, steps in SCENARIOS.items()]
    args.output.write_text(
        f'{{\n "chromium": "{offsets.CHROMIUM_VERSION}",\n "platform": "linux",\n'
        ' "method": "headless CDP; each event is [type, target, clientX, clientY, movementX, movementY]",\n'
        f' "viewport": [{WIDTH}, {HEIGHT}],\n "scenarios": {{\n' + ",\n".join(lines) + "\n }\n}\n",
        encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
