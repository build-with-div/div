#!/usr/bin/env python3
"""Record how pinned Chromium 147 changes a select with the keyboard and the
mouse: after every step the chosen option, whether the list is open, the
events with the value they saw, and the focus.

HTML section 4.10.7 leaves the keys and the list to the browser. Keys and
presses go through the DevTools protocol's `Input` domain, so Chromium handles
them as real input. The page is offline. On Linux, run in a network namespace
with only a loopback.

    python tools/qualification/capture_select_oracle.py \\
        --chrome <chrome> --output out/select.json

`crates/divui/tests/select_oracle.rs` plays the same steps to Div. A step is a
character, one of `KEYS`, one of these with `Alt+` before it, `press`, the
primary button in the middle of the select, `outside`, the same beside it,
`set:<value>` from a program, `focus`, `blur`, or `wait:<milliseconds>`.
"""

from __future__ import annotations

import argparse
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
    "Tab": ("Tab", 9), "Home": ("Home", 36), "End": ("End", 35), "PgUp": ("PageUp", 33), "PgDn": ("PageDown", 34),
    "Enter": ("Enter", 13), "Esc": ("Escape", 27), "Space": (" ", 32), "F4": ("F4", 115), "Back": ("Backspace", 8),
}
# How long a step gets before its state is read.
SETTLE = 0.12
FRUIT = [["apple", ""], ["apricot", ""], ["banana", "disabled"], ["cherry", ""], ["blueberry", ""], ["date", ""]]
MANY = [[f"item {number}", ""] for number in range(1, 31)]
# A group is a name, its attributes and its options.
CASES = [["Apple", ""], ["\u00c9clair", ""], ["  banana  split ", ""], ["Endive", "label=Zucchini"], ["Echo", ""]]
SAME = [["one", "value=x"], ["two", "value=x"], ["three", "value=y"], ["four", "value=y selected"]]
GROUPS = [["Citrus", "", [["lemon", ""], ["lime", ""]]], ["Stone", "disabled", [["plum", ""]]], ["Berries", "", [["raspberry", ""]]]]
# The options, the select's attributes, the steps after it has got the focus.
RUNS = [
    (FRUIT, "", "Down Down Down Up Up Up Up"),
    (FRUIT, "", "Right Right Left"),
    (FRUIT, "", "End Down Home Up"),
    (FRUIT, "", "PgDn PgDn PgUp"),
    (MANY, "", "PgDn PgDn PgUp End PgUp Home"),
    (FRUIT, "", "c b b a a"),
    (FRUIT, "", "a p r wait:1300 d"),
    (FRUIT, "", "b l wait:1300 b z"),
    (MANY, "", "i t e m Space 2 wait:1300 i"),
    (FRUIT, "", "Space Down Down Enter"),
    (FRUIT, "", "Space Down Down Esc"),
    (FRUIT, "", "Space Down Down Space"),
    (FRUIT, "", "Space Down Tab"),
    (FRUIT, "", "Space End Enter Down"),
    (FRUIT, "", "Space c Enter"),
    (FRUIT, "", "Space Enter"),
    (FRUIT, "", "Enter Down Enter"),
    (FRUIT, "", "Alt+Down Down Alt+Up"),
    (FRUIT, "", "Alt+Up Up Enter"),
    (FRUIT, "", "F4 Down F4"),
    (MANY, "", "Space PgDn PgDn Up Enter"),
    (MANY, "", "Space End Down Home Up Enter"),
    (FRUIT, "", "press Down Enter"),
    (FRUIT, "", "press press"),
    (FRUIT, "", "press Down outside"),
    (FRUIT, "", "press Down blur"),
    (FRUIT, "", "Space Down set:date Enter"),
    (GROUPS, "", "Down Down Down"),
    (GROUPS, "", "Space Down Down Enter"),
    (GROUPS, "", "l l r"),
    (FRUIT, "disabled", "press Down"),
    (FRUIT, "required", "Down Back"),
    (FRUIT, "", "set:nothing Down"),
    (FRUIT, "", "set:nothing Up"),
    (FRUIT, "", "set:nothing Space Down Enter"),
    (FRUIT, "", "Down blur focus Down"),
    ([["one", "disabled"], ["two", "disabled"]], "", "Down Up Space"),
    ([], "", "Down Space Down Enter"),
    (FRUIT, "", "a a a a"),
    (MANY, "", "Space PgDn Enter"),
    (MANY, "", "Space End PgUp Enter"),
    (FRUIT, "", "End Space Up Enter"),
    (FRUIT, "", "Space b l Enter"),
    (FRUIT, "", "Space Down Enter Space Down Enter"),
    (FRUIT, "", "Space Up Enter"),
    (GROUPS, "", "Space End Enter"),
    (FRUIT, "", "Tab"),
    (FRUIT, "", "a wait:600 p"),
    (FRUIT, "", "a wait:600 d"),
    (FRUIT, "", "a wait:1050 d"),
    (FRUIT, "", "Space Down Alt+Down"),
    (FRUIT, "", "Space Down Right"),
    (FRUIT, "", "Space a a a Enter"),
    (FRUIT, "", "Space Down press"),
    (CASES, "", "e wait:1300 E wait:1300 \u00e9"),
    (CASES, "", "B a n a n a Space s"),
    (CASES, "", "Z wait:1300 a"),
    (SAME, "", "Home Down Down Up Up"),
    (SAME, "", "set:x Down Down set:y"),
    (SAME, "", "o wait:1300 t t f"),
]
# Which of these take the focus: tag, id, attributes, parent.
FOCUS = [
    ["button", "start", "", ""], ["select", "drop", "", ""], ["option", "o1", "", "drop"], ["option", "o2", "", "drop"],
    ["select", "box", "size=3", ""], ["option", "o3", "selected", "box"], ["optgroup", "g", "label=g", "box"],
    ["option", "o4", "", "g"], ["select", "multi", "multiple", ""], ["option", "o5", "", "multi"], ["progress", "progress", "", ""],
    ["meter", "meter", "", ""], ["fieldset", "fieldset", "", ""], ["legend", "legend", "", "fieldset"],
    ["output", "output", "", ""], ["label", "label", "", ""], ["button", "end", "", ""],
]
PAGE = """<!DOCTYPE html><meta charset=utf-8><style>body { margin: 40px }</style><select id=field %s>%s</select><button id=after>x</button>
<script>window.log = [];
for (const name of ["input", "change"]) field.addEventListener(name, () => log.push([name, field.value]));</script>"""


def load(name: str):
    path = ROOT / f"tools/qualification/{name}.py"
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


def markup(options) -> str:
    return "".join(
        f"<optgroup label='{entry[0]}' {entry[1]}>{markup(entry[2])}</optgroup>" if len(entry) == 3
        else f"<option {entry[1]}>{entry[0]}</option>" for entry in options)


class Field:
    def __init__(self, client):
        self.command = client.command

    def script(self, expression: str):
        return self.command("Runtime.evaluate", {"expression": expression, "returnByValue": True})["result"].get("value")

    def state(self) -> dict:
        return {"index": self.script("field.selectedIndex"), "open": self.script("field.matches(':open')"),
                "events": self.script("log.splice(0)"), "focus": self.script("document.activeElement.id") or None}

    def key(self, step: str) -> None:
        alt = step.startswith("Alt+")
        step = step.removeprefix("Alt+")
        name, code = KEYS.get(step, (step, ord(step[0].upper())))
        text = {"Space": " ", "Enter": "\r"}.get(step, step if step not in KEYS else "")
        event = {"key": name, "code": "Space" if step == "Space" else name, "windowsVirtualKeyCode": code, "modifiers": 1 if alt else 0}
        self.command("Input.dispatchKeyEvent", {"type": "keyDown" if text else "rawKeyDown", **event, **({"text": text} if text else {})})
        self.command("Input.dispatchKeyEvent", {"type": "keyUp", **event})

    def press(self, x: float, y: float) -> None:
        for event in ("mousePressed", "mouseReleased"):
            self.command("Input.dispatchMouseEvent", {"type": event, "x": x, "y": y, "button": "left", "clickCount": 1})

    def step(self, step: str) -> None:
        kind, _, rest = step.partition(":")
        if kind == "set":
            self.script(f"field.value = {json.dumps(rest)}")
        elif kind == "wait":
            time.sleep(int(rest) / 1000)
        elif kind == "press":
            self.press(*self.script("(r => [r.x + r.width / 2, r.y + r.height / 2])(field.getBoundingClientRect())"))
        elif kind == "outside":
            self.press(500, 20)
        elif kind in ("focus", "blur"):
            self.script(f"field.{kind}()")
        else:
            self.key(step)
        # The list is a page of its own, which answers a little later.
        time.sleep(SETTLE)


def record_focus(field: Field) -> dict:
    """The elements of `FOCUS` that `focus()` reaches, and those Tab does."""
    field.script(f"""for (const [tag, id, attributes, parent] of {json.dumps(FOCUS)}) {{
        const element = document.createElement(tag);
        element.id = id;
        for (const attribute of attributes.split(" ").filter(Boolean)) element.setAttribute(...(attribute + "=").split("=", 2));
        (window[parent] || document.body).append(element);
    }}""")
    script = field.script("""[...document.body.querySelectorAll("[id]")].filter(element => {
        document.activeElement.blur(); element.focus(); return document.activeElement == element;
    }).map(element => element.id)""")
    field.script("start.focus()")
    tab = ["start"]
    while tab[-1] != "end":
        field.key("Tab")
        tab.append(field.script("document.activeElement.id"))
    return {"page": FOCUS, "script": script, "tab": tab}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    arguments = parser.parse_args()
    if os.name == "nt":
        browser = load("windows_chrome").WindowsChrome(arguments.chrome, 800, 600, 1.0)
    else:
        module = load("capture_ua_sheet_oracle")
        module.WIDTH, module.HEIGHT = 800, 600
        browser = module.LinuxChrome(arguments.chrome)
    runs = []
    with browser, tempfile.TemporaryDirectory() as directory:
        field = Field(browser.client)
        field.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
        for number, (options, attributes, steps) in enumerate(RUNS):
            page = Path(directory) / f"{number}.html"
            page.write_text(PAGE % (attributes, markup(options)), encoding="utf-8")
            browser.load(page)
            field.script("field.focus()")
            states = [{"step": "", **field.state()}]
            for step in steps.split():
                field.step(step)
                states.append({"step": step, **field.state()})
            runs.append({"options": options, "attributes": attributes.split(), "states": states})
        page = Path(directory) / "focus.html"
        page.write_text("<!DOCTYPE html><meta charset=utf-8>", encoding="utf-8")
        browser.load(page)
        focus = json.dumps(record_focus(field), separators=(",", ":"))
    lines = ",\n".join(json.dumps(run, separators=(",", ":")) for run in runs)
    arguments.output.write_text(f'{{"chromium": "147.0.7727.50", "focus": {focus}, "runs": [\n{lines}\n]}}\n', encoding="utf-8", newline="\n")
    print(f"{len(runs)} runs, {sum(len(run['states']) for run in runs)} states")


if __name__ == "__main__":
    main()
