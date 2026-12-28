#!/usr/bin/env python3
"""Capture when pinned Chromium 147 matches `:focus-visible`, by how focus arrived.

Each scenario loads a fresh page holding one target control and two helpers:
a `div#pad` that cannot take focus and a `button#helper` after the target in
tree order. The steps are trusted input through the DevTools input domain
(`Input.dispatchKeyEvent`, `Input.dispatchMouseEvent`) and `focus()` calls
from script, with the page emulated as focused
(`Emulation.setFocusEmulationEnabled`). After each step the page waits two
animation frames and records the id of `document.activeElement` (or `null`
for the body) and whether the target and the active element match
`:focus-visible`.

Targets: `input` of types text, email, number, password, search and date,
`textarea`, a contenteditable `div`, `button`, `a href`, a `tabindex=0`
`div`, a checkbox and a single `select`. Scenarios per target:

- `tab`: Tab from a fresh page (the target is first in the tab order);
- `click`: a mouse press and release on the target;
- `script`: `target.focus()` with no input before it;
- `script-after-key`: a key press ("a") with nothing focused, then `focus()`;
- `script-after-click`: a click on the non-focusable pad, then `focus()`;
- `moved-from-keyboard`: Tab, Tab (to the helper), then `target.focus()`;
- `moved-from-mouse`: a click on the helper button, then `target.focus()`;
- `click-then-<key>`: a click on the target, then a lone key press and
  release of Shift, Control, Alt, Meta or "a".

A click lands 10px from the target's left edge (or its centre, if narrower)
and at its vertical centre, read from `getBoundingClientRect` in the page.
A click on the `select` opens its popup; the keys of later steps then go to
the popup, and the fixture records what follows as it is.

Related fixtures: `click-focus-v1` (Windows, a single click per element kind)
and `focus-options-v1` (`focus()` options after a click or key). This one is
the full matrix of focus sources by control kind on Linux.

Run it where the pinned Linux Chrome has no network:
`unshare --user --map-root-user --net`, then bring `lo` up. The capture runs
twice in one invocation and both runs must match.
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
FIXTURE = ROOT / "tests/fidelity/fixtures/focus-visible-matrix-v1/chromium-linux.json"

STYLE = """body { margin: 0; font: 14px 'DejaVu Sans' }
#pad { position: absolute; left: 200px; top: 200px; width: 100px; height: 50px }
#target { position: absolute; left: 20px; top: 20px; box-sizing: border-box }
#helper { position: absolute; left: 20px; top: 120px; width: 80px; height: 30px }"""

TARGETS = {
    "input-text": '<input id="target" type="text" style="width:150px;height:30px">',
    "input-email": '<input id="target" type="email" style="width:150px;height:30px">',
    "input-number": '<input id="target" type="number" style="width:150px;height:30px">',
    "input-password": '<input id="target" type="password" style="width:150px;height:30px">',
    "input-search": '<input id="target" type="search" style="width:150px;height:30px">',
    "input-date": '<input id="target" type="date" style="width:150px;height:30px">',
    "textarea": '<textarea id="target" style="width:150px;height:40px"></textarea>',
    "contenteditable": '<div id="target" contenteditable style="width:150px;height:30px">edit</div>',
    "button": '<button id="target" style="width:100px;height:30px">Button</button>',
    "link": '<a id="target" href="#nowhere" onclick="event.preventDefault()">a link</a>',
    "tabindex-div": '<div id="target" tabindex="0" style="width:100px;height:30px">div</div>',
    "checkbox": '<input id="target" type="checkbox" style="width:20px;height:20px;margin:0">',
    "select": ('<select id="target" style="width:120px;height:30px">'
               '<option>one</option><option>two</option></select>'),
}

PAGE = """<!DOCTYPE html>
<meta charset="utf-8">
<style>
{style}
</style>
<div id="pad"></div>
{target}
<button id="helper">Helper</button>
<script>
window.point = id => {{
  const r = document.getElementById(id).getBoundingClientRect();
  return [r.left + Math.min(10, r.width / 2), r.top + r.height / 2];
}};
window.state = () => {{
  const t = document.getElementById("target");
  const a = document.activeElement;
  return [a && a !== document.body ? (a.id || a.tagName) : null,
          t.matches(":focus-visible"), a ? a.matches(":focus-visible") : false];
}};
</script>
"""

# key, code, Windows virtual key code, modifier bit, text.
KEYS = {
    "Tab": ("Tab", "Tab", 9, 0, None),
    "Shift": ("Shift", "ShiftLeft", 16, 8, None),
    "Control": ("Control", "ControlLeft", 17, 2, None),
    "Alt": ("Alt", "AltLeft", 18, 1, None),
    "Meta": ("Meta", "MetaLeft", 91, 4, None),
    "a": ("a", "KeyA", 65, 0, "a"),
}


def scenarios() -> dict:
    found = {}
    for target in TARGETS:
        found[f"{target}/tab"] = [["key", "Tab"]]
        found[f"{target}/click"] = [["click", "target"]]
        found[f"{target}/script"] = [["focus"]]
        found[f"{target}/script-after-key"] = [["key", "a"], ["focus"]]
        found[f"{target}/script-after-click"] = [["click", "pad"], ["focus"]]
        found[f"{target}/moved-from-keyboard"] = [["key", "Tab"], ["key", "Tab"], ["focus"]]
        found[f"{target}/moved-from-mouse"] = [["click", "helper"], ["focus"]]
        for key in ("Shift", "Control", "Alt", "Meta", "a"):
            found[f"{target}/click-then-{key}"] = [["click", "target"], ["key", key]]
    return found


def press_key(command, name: str) -> None:
    key, code, vk, bit, text = KEYS[name]
    down = {"type": "keyDown" if text else "rawKeyDown", "key": key, "code": code,
            "windowsVirtualKeyCode": vk, "nativeVirtualKeyCode": vk, "modifiers": bit}
    if text:
        down["text"] = text
        down["unmodifiedText"] = text
    command("Input.dispatchKeyEvent", down)
    command("Input.dispatchKeyEvent", {"type": "keyUp", "key": key, "code": code,
                                       "windowsVirtualKeyCode": vk, "nativeVirtualKeyCode": vk,
                                       "modifiers": 0})


def click(command, x: float, y: float) -> None:
    command("Input.dispatchMouseEvent", {"type": "mouseMoved", "x": x, "y": y, "buttons": 0})
    command("Input.dispatchMouseEvent", {"type": "mousePressed", "x": x, "y": y, "button": "left",
                                         "buttons": 1, "clickCount": 1})
    command("Input.dispatchMouseEvent", {"type": "mouseReleased", "x": x, "y": y, "button": "left",
                                         "buttons": 0, "clickCount": 1})


def record(chrome: Path, directory: Path, steps_by_name: dict) -> dict:
    result = {}
    with offsets.LinuxChrome(chrome) as browser:
        command = browser.client.command
        command("Emulation.setFocusEmulationEnabled", {"enabled": True})
        for name, steps in steps_by_name.items():
            target = name.split("/")[0]
            page = directory / f"{target}.html"
            page.write_text(PAGE.format(style=STYLE, target=TARGETS[target]), encoding="utf-8")
            browser.load(page)
            records = [browser.evaluate("state()")]
            for step in steps:
                if step[0] == "key":
                    press_key(command, step[1])
                elif step[0] == "click":
                    x, y = browser.evaluate(f"point({step[1]!r})")
                    click(command, x, y)
                elif step[0] == "focus":
                    browser.evaluate("document.getElementById('target').focus()")
                browser.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))",
                                 await_promise=True)
                records.append(browser.evaluate("state()"))
            result[name] = records
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    steps = scenarios()
    with tempfile.TemporaryDirectory(prefix="div-focus-visible-matrix-") as name:
        runs = [record(args.chrome, Path(name), steps) for _ in range(2)]
    if runs[0] != runs[1]:
        raise RuntimeError("two captures differ")
    cases = [{"name": key, "target": key.split("/")[0], "steps": value, "states": runs[0][key]}
             for key, value in steps.items()]
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": ("headless CDP at 400x300 and 1x, focus emulation on, no network; trusted input through "
                   "Input.dispatchKeyEvent and Input.dispatchMouseEvent, focus() from script; "
                   "a fresh page per case; two animation frames after each step"),
        "page": PAGE.replace("{{", "{").replace("}}", "}").replace("{style}", STYLE),
        "targets": TARGETS,
        "keys": {k: {"key": v[0], "code": v[1], "windowsVirtualKeyCode": v[2], "modifiers": v[3],
                     "text": v[4]} for k, v in KEYS.items()},
        "steps": ("['key', name]: keyDown (rawKeyDown without text) then keyUp; ['click', id]: move, press "
                  "and release at point(id); ['focus']: target.focus()"),
        "record": ("states[0] before any step, then one per step: [active element id or null for body, "
                   "target matches :focus-visible, active element matches :focus-visible]"),
        "cases": cases,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {args.output} ({len(cases)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
