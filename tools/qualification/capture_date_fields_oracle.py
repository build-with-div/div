#!/usr/bin/env python3
"""Record how pinned Chromium 147 edits date and time fields with the keyboard
and the mouse: after every step the parts a field shows, the one that is
edited, its value, the events and the focus.

HTML section 4.10.5.1.7 to 4.10.5.1.11 leaves all of that to the browser. Keys
and presses go through the DevTools protocol's `Input` domain, so Chromium
handles them as real input. The parts are read from the field's own tree; the
edited one is the one with a background.

The page is offline: a local file without references but the probe font. The
texts between the parts depend on the platform, so there is a record of
Windows and one of Linux, there in a network namespace with only a loopback.

    python tools/qualification/capture_date_fields_oracle.py \\
        --chrome <chrome> --output out/date-fields.json

`crates/divui/tests/date_fields_oracle.rs` plays the same steps to Div. A step
is a character or one of `KEYS`, `set:<value>` from a program, `blur`,
`focus`, `wait:<milliseconds>`, or `press:<index>`, the primary button in the
middle of the part with that index, counted with the texts between; `at` is
where that is in the field.
"""

from __future__ import annotations

import argparse
import datetime
import importlib.util
import json
import os
from pathlib import Path
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
KEYS = {
    "Up": ("ArrowUp", 38), "Down": ("ArrowDown", 40), "Left": ("ArrowLeft", 37), "Right": ("ArrowRight", 39),
    "Tab": ("Tab", 9), "ShiftTab": ("Tab", 9), "Back": ("Backspace", 8), "Del": ("Delete", 46), "Home": ("Home", 36),
    "End": ("End", 35), "PgUp": ("PageUp", 33), "PgDn": ("PageDown", 34),
}
# Type, attributes, steps after the field has got the focus.
RUNS = [
    ("date", "", "1 2 2 5 9 9 9 9 9 9"),
    ("month", "", "a m"),
    ("month", "", "a p"),
    ("month", "", "j x n"),
    ("month", "min=2022-05", "Right Up"),
    ("month", "min=2022-05 max=2024-01", "Right Up Up Up Up"),
    ("date", "", "1 2 5 2 0 2 6 Back"),
    ("date", "", "5 9 1 9 9 9 9 9 9 9"),
    ("date", "", "Up"),
    ("date", "", "Down"),
    ("date", "value=2026-12-25", "Up Up Right Up Right Down Left Left Left Down"),
    ("date", "value=2026-01-31", "2 Up"),
    ("date", "value=2026-12-25", "Back Back Right Del 3"),
    ("date", "value=2026-12-25", "Tab Tab Tab Tab"),
    ("date", "", "0 0 1 3"),
    ("date", "", "Right Up Right Up"),
    ("date", "", "Right Down Right Down Down"),
    ("date", "value=2026-12-25", "Home End / 4"),
    ("time", "", "1 3 0 p"),
    ("time", "", "9 5 a"),
    ("time", "value=13:45", "Up Right Up Right Up"),
    ("time", "", "Up Right Up Right Up"),
    ("time", "", "Down Right Down Right Down"),
    ("time", "value=13:45:07", "Right Right 9 Right Down"),
    ("month", "", "5 2 0 2 6"),
    ("month", "", "m a y Up"),
    ("month", "value=2026-05", "j Right Up"),
    ("month", "", "Up Right Up"),
    ("week", "", "5 2 2 0 2 6"),
    ("week", "", "Up Right Up"),
    ("week", "value=2026-W53", "Up Up Down"),
    ("datetime-local", "", "1 2 2 5 2 0 2 6 Right 1 1 5 a"),
    ("datetime-local", "value=2026-12-25T13:45", "Right Right Right Up Right Up Right Up"),
    ("date", "value=2026-12-25 readonly", "Up 3"),
    ("date", "value=2026-12-25 min=2026-01-01 max=2026-12-31", "Up"),
    ("time", "value=13:45 step=900", "Right Up Up"),
    ("date", "value=2026-12-25", "PgUp PgDn x"),
    ("time", "", "2 3"),
    ("time", "", "2 5"),
    ("time", "", "0 0 3"),
    ("time", "", "0 5"),
    ("time", "", "1 9"),
    ("time", "value=13:45", "1 2"),
    ("time", "value=13:45", "0"),
    ("time", "value=13:45", "Right 6 0 7"),
    ("time", "value=13:45", "Right Right a p P 1 Back"),
    ("time", "value=12:00", "Up Down Down"),
    ("time", "value=11:59", "Up Up Right Up"),
    ("time", "value=00:30", "Up Down Down"),
    ("week", "", "5 4"),
    ("week", "", "6 0"),
    ("week", "value=2026-W10", "0 5 Left 0"),
    ("date", "", "Right 3 2"),
    ("date", "", "Right 4 Left 0 5"),
    ("month", "", "j j j j"),
    ("month", "", "1 2"),
    ("month", "", "j u l Right 2"),
    ("month", "value=2026-05", "Back x d"),
    ("date", "value=2026-12-25", "Right Right Back 1 Left Right 2"),
    ("date", "value=0001-01-01", "Right Right Down Up"),
    ("date", "", "1 set: 2"),
    ("date", "value=2026-12-25", "1 set:2027-03-04 1 set: Up"),
    ("date", "", "1 blur focus 2"),
    ("date", "value=2026-12-25", "ShiftTab"),
    ("date", "value=2026-12-25", "Right Right Tab ShiftTab ShiftTab"),
    ("date", "value=2026-12-25", "press:2 Up"),
    ("date", "value=2026-12-25", "press:1 Up"),
    ("date", "value=2026-12-25", "press:0 Up press:4 Up"),
    ("date", "value=2026-12-25 min=2025-03-02 max=2026-12-31", "Right Up Right Up Up"),
    ("date", "min=2020-01-01 max=2022-12-31", "Right Right Up Up Up Up"),
    ("date", "min=2020-01-01 max=2022-12-31", "Right Right Down Down"),
    ("time", "value=13:45:07.250", "Right Right Right Up 5"),
    ("time", "step=1", "1 2 3 4 5 6 a"),
    ("time", "value=10:10 step=3600", "Up Right Up"),
    ("time", "value=10:10 min=09:00 max=17:00", "Up Up Up Up Up Up Up Up"),
    ("date", "value=2026-03-31", "Down"),
    ("datetime-local", "value=2026-12-25T13:45", "Tab Tab Tab Tab Tab Tab Tab"),
    ("date", "value=2026-12-25 disabled", "Up"),
    ("date", "required", "1 Tab Tab Tab Tab"),
    ("month", "", "m wait:700 a wait:700 y"),
    ("month", "", "m wait:1300 a"),
    ("month", "", "5 wait:1300 2"),
    ("month", "", "5 2"),
    ("date", "", "1 wait:700 2"),
    ("date", "", "1 wait:1300 2"),
    ("date", "", "1 wait:3000 2"),
    ("date", "value=2026-12-25", "Right Right 2 0 wait:1300 2 6"),
    ("time", "step=any", "Right Up"),
    ("time", "step=90", "1 Right 2 Right Up Up"),
    ("time", "min=10:00:30", ""),
    ("time", "value=10:10 min=10:00:30", "Right Up"),
    ("time", "step=0.5", "Right Right Right Up Up"),
    ("time", "step=1 value=13:45:07", "Right Right 0 0"),
    ("time", "step=7200 value=13:45", "Up Up"),
    ("time", "step=0", ""),
    ("time", "step=x", ""),
    ("datetime-local", "value=2026-12-25T13:45 max=2026-12-31T10:00", "Up Right Right Up"),
    ("week", "min=2020-W10 max=2022-W20", "Up Right Up Down Down"),
    ("month", "value=2026-05", "Up Up Left Down Down"),
    ("date", "", "Left Up"),
    ("time", "value=13:45", "Right Right Right Up"),
    ("time", "", "Right 7 Right p Left Left 8"),
    ("time", "value=14:45 step=7200", "Up Down Down"),
    ("time", "value=13:45:07.5 step=.5", "Right Right Right Up Up"),
    ("month", "max=2022-05", "Right Up Down"),
    ("month", "min=2022-05", "Right Down Up"),
    ("time", "value=23:30", "Up Down"),
    ("date", "value=nonsense", "1"),
    ("date", "value=2024-02-29", "Right Right Up Down"),
    ("time", "step=60 value=13:45 readonly", "p Back Right"),
]
FONT = ROOT / "crates/div-text/fonts/DejaVuSans.ttf"
PAGE = """<!DOCTYPE html><meta charset=utf-8><style>@font-face { font-family: Probe; src: url('FONT') } input { font-family: Probe }</style>
<input id=field type=%s %s><button id=after>x</button>
<script>window.log = [];
for (const name of ["input", "change"]) field.addEventListener(name, () => log.push([name, field.value]));</script>""".replace("FONT", FONT.as_uri())


def load(name: str):
    path = ROOT / f"tools/qualification/{name}.py"
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


class Field:
    def __init__(self, client):
        self.command = client.command

    def script(self, expression: str):
        return self.command("Runtime.evaluate", {"expression": expression, "returnByValue": True})["result"].get("value")

    def nodes(self):
        """The field's parts: their node, whether they can be edited, their text."""
        def walk(node):
            attributes = node.get("attributes", [])
            name = dict(zip(attributes[::2], attributes[1::2])).get("pseudo", "")
            if name.startswith("-webkit-datetime-edit-") and name.endswith(("-field", "-text")):
                # The protocol leaves a text of one space out.
                yield node["nodeId"], name.endswith("-field"), "".join(kid.get("nodeValue", "") for kid in node.get("children", [])) or " "
                return
            for child in node.get("children", []) + node.get("shadowRoots", []):
                yield from walk(child)
        return list(walk(self.command("DOM.getDocument", {"depth": -1, "pierce": True})["root"]))

    def state(self) -> dict:
        parts, edited = [], None
        for index, (node, editable, text) in enumerate(self.nodes()):
            parts.append(text)
            if editable:
                style = self.command("CSS.getComputedStyleForNode", {"nodeId": node})["computedStyle"]
                if {entry["name"]: entry["value"] for entry in style}["background-color"] != "rgba(0, 0, 0, 0)":
                    edited = index
        focus = self.script("document.activeElement.id")
        return {"parts": parts, "edited": edited, "value": self.script("field.value"),
                "events": self.script("log.splice(0)"), "focus": focus or None}

    def key(self, step: str) -> None:
        if step in KEYS:
            name, code = KEYS[step]
            event = {"key": name, "code": name, "windowsVirtualKeyCode": code, "modifiers": 8 if step == "ShiftTab" else 0}
            down = {"type": "rawKeyDown"}
        else:
            event = {"key": step, "windowsVirtualKeyCode": ord(step.upper())}
            down = {"type": "keyDown", "text": step}
        self.command("Input.dispatchKeyEvent", {**down, **event})
        self.command("Input.dispatchKeyEvent", {"type": "keyUp", **event})

    def step(self, step: str) -> dict:
        """Do a step. Returns what to record of it."""
        kind, _, rest = step.partition(":")
        if kind == "set":
            self.script(f"field.value = {json.dumps(rest)}")
        elif kind == "wait":
            time.sleep(int(rest) / 1000)
        elif kind == "press":
            quad = self.command("DOM.getBoxModel", {"nodeId": self.nodes()[int(rest)][0]})["model"]["border"]
            x, y = (quad[0] + quad[2]) / 2, (quad[1] + quad[5]) / 2
            for event in ("mousePressed", "mouseReleased"):
                self.command("Input.dispatchMouseEvent", {"type": event, "x": x, "y": y, "button": "left", "clickCount": 1})
            left, top = self.script("[field.getBoundingClientRect().x, field.getBoundingClientRect().y]")
            return {"at": [x - left, y - top]}
        elif step in ("blur", "focus"):
            self.script(f"field.{step}()")
        else:
            self.key(step)
        return {}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    arguments = parser.parse_args()
    if os.name == "nt":
        module = load("windows_chrome")
        browser = module.WindowsChrome(arguments.chrome, 800, 600, 1.0)
    else:
        module = load("capture_ua_sheet_oracle")
        module.WIDTH, module.HEIGHT = 800, 600
        browser = module.LinuxChrome(arguments.chrome)
    runs = []
    with browser, tempfile.TemporaryDirectory() as directory:
        field = Field(browser.client)
        field.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
        for number, (kind, attributes, steps) in enumerate(RUNS):
            page = Path(directory) / f"{number}.html"
            page.write_text(PAGE % (kind, attributes), encoding="utf-8")
            browser.load(page)
            field.command("DOM.enable")
            field.command("CSS.enable")
            steps = steps.split()
            if not steps or not steps[0].startswith("press:"):
                field.script("field.focus()")
            states = [{"step": "", **field.state()}]
            for step in steps:
                recorded = field.step(step)
                states.append({"step": step, **recorded, **field.state()})
            runs.append({"type": kind, "attributes": dict(pair.partition("=")[::2] for pair in attributes.split()), "states": states})
    record = {"chromium": "147.0.7727.50", "year": datetime.date.today().year, "runs": runs}
    lines = ",\n".join(json.dumps(run, separators=(",", ":")) for run in record.pop("runs"))
    head = json.dumps(record)[:-1]
    arguments.output.write_text(f'{head}, "runs": [\n{lines}\n]}}\n', encoding="utf-8", newline="\n")
    print(f"{len(runs)} runs, {sum(len(run['states']) for run in runs)} states")


if __name__ == "__main__":
    main()
