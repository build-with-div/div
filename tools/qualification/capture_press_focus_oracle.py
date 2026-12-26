#!/usr/bin/env python3
"""Capture `:focus-visible` through mouse use of a slider, a select, a menu and
a popover in pinned Chromium 147.

The page is our own: plain elements whose listeners focus what the components
of `crates/div-components` focus, on the same events. Each scenario starts in
a new page, after nothing, after a click on a button, after Tab, after a click
on an empty place, or after a key without focus. The record is the focused
element and whether it matches `:focus-visible`, after each press, release and
key. `crates/div-components/tests/press_focus_ring.rs` replays the scenarios on
the components.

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
FIXTURE = ROOT / "tests/fidelity/fixtures/press-focus-v1/chromium-linux.json"

PAGE = """<!DOCTYPE html>
<style>
body { margin: 0 }
button, input, div { position: absolute; margin: 0; box-sizing: border-box }
[hidden] { display: none }
</style>
<button id="before" style="left: 20px; top: 0; width: 100px; height: 30px"></button>
<input id="range" type="range" style="left: 20px; top: 40px; width: 200px; height: 20px">
<div id="slider" style="left: 20px; top: 80px; width: 200px; height: 20px">
  <div id="thumb" tabindex="0" style="left: 0; top: 0; width: 20px; height: 20px"></div></div>
<div id="script-slider" style="left: 20px; top: 120px; width: 200px; height: 20px">
  <div id="script-thumb" tabindex="0" style="left: 0; top: 0; width: 20px; height: 20px"></div></div>
<button id="trigger" style="left: 20px; top: 160px; width: 100px; height: 30px"></button>
<div id="content" hidden tabindex="-1" style="left: 20px; top: 200px; width: 100px; height: 80px">
  <div id="one" tabindex="-1" style="left: 0; top: 10px; width: 100px; height: 30px"></div>
  <div id="two" tabindex="-1" style="left: 0; top: 40px; width: 100px; height: 30px"></div></div>
<button id="popover-trigger" style="left: 320px; top: 160px; width: 100px; height: 30px"></button>
<div id="popover" hidden tabindex="-1" style="left: 320px; top: 200px; width: 100px; height: 80px">
  <button id="close" style="left: 0; top: 10px; width: 100px; height: 30px"></button></div>
<script>
const at = id => document.getElementById(id);
window.state = () => {
  const e = document.activeElement;
  return e === document.body ? [null, false] : [e.id, e.matches(":focus-visible")];
};
// The slider that leaves the press to the browser: a press on the thumb
// focuses it, a press beside it takes the focus away, and the next frame
// focuses the thumb.
at("slider").addEventListener("mousedown", e => {
  if (e.target.id !== "thumb") requestAnimationFrame(() => at("thumb").focus());
});
// The slider that focuses its thumb itself.
at("script-slider").addEventListener("pointerdown", () => at("script-thumb").focus());
at("script-slider").addEventListener("mousedown", e => e.preventDefault());
// The select and the menu: the press opens and focuses the chosen option, else
// the first one, or the menu; the pointer focuses the item it is over; a click on an item and a
// press outside close it, and focus returns to the trigger.
let first = "one";
let select = true;
window.menu = () => { first = "content"; select = false; };
const open = id => { at("content").hidden = false; at(id).focus(); };
const close = () => { at("trigger").focus(); at("content").hidden = true; };
at("trigger").addEventListener("pointerdown", e => {
  if (at("content").hidden) { e.preventDefault(); e.stopPropagation(); open(first); }
});
at("trigger").addEventListener("keydown", e => {
  if (e.key === "Enter") { e.preventDefault(); open(select ? first : "one"); }
});
for (const id of ["one", "two"]) {
  at(id).addEventListener("pointermove", () => { if (document.activeElement !== at(id)) at(id).focus(); });
  at(id).addEventListener("pointerleave", () => { if (!at("content").hidden) at("content").focus(); });
  at(id).addEventListener("click", () => { if (select) first = id; close(); });
}
at("content").addEventListener("keydown", e => {
  if (e.key === "Escape") { e.preventDefault(); close(); }
});
document.addEventListener("pointerdown", e => {
  if (!at("content").hidden && !at("content").contains(e.target)) { e.preventDefault(); close(); }
});
// The popover: a click opens it and focuses its first control; a click on
// that control closes it, and so does Escape.
const shut = () => { at("popover-trigger").focus(); at("popover").hidden = true; };
at("popover-trigger").addEventListener("click", () => {
  if (at("popover").hidden) { at("popover").hidden = false; at("close").focus(); } else shut();
});
at("close").addEventListener("click", shut);
document.addEventListener("keydown", e => {
  if (e.key === "Escape" && !at("popover").hidden) { e.preventDefault(); shut(); }
});
</script>
"""

# Where each named place is.
PLACES = {
    "before": (70, 15), "empty": (600, 400), "range": (150, 50),
    "thumb": (30, 90), "track": (150, 90), "script-thumb": (30, 130), "script-track": (150, 130),
    "trigger": (70, 175), "one": (70, 225), "two": (70, 255),
    "popover-trigger": (370, 175), "close": (370, 225),
}
KEYS = {"Tab": ("Tab", 9), "Shift": ("ShiftLeft", 16), "Enter": ("Enter", 13), "Escape": ("Escape", 27),
        "ArrowRight": ("ArrowRight", 39)}

STARTS = {
    "fresh": [],
    "after-click": [["click", "before"]],
    "after-tab": [["key", "Tab"]],
    "after-empty-click": [["click", "empty"]],
    "after-key": [["key", "Shift"]],
}
USES = {
    "range": [["click", "range"], ["key", "ArrowRight"]],
    "slider/thumb": [["click", "thumb"], ["key", "ArrowRight"]],
    "slider/track": [["click", "track"], ["key", "ArrowRight"]],
    "script-slider/thumb": [["click", "script-thumb"], ["key", "ArrowRight"]],
    "script-slider/track": [["click", "script-track"], ["key", "ArrowRight"]],
    "select/choose": [["click", "trigger"], ["click", "two"]],
    "select/outside": [["click", "trigger"], ["click", "empty"]],
    "select/escape": [["click", "trigger"], ["key", "Escape"]],
    "select/twice": [["click", "trigger"], ["click", "two"], ["click", "trigger"], ["click", "one"]],
    "select/keyboard-then-mouse": [["click", "trigger"], ["key", "Escape"], ["key", "Enter"], ["click", "two"]],
    "menu/choose": [["menu"], ["click", "trigger"], ["click", "two"]],
    "menu/outside": [["menu"], ["click", "trigger"], ["click", "empty"]],
    "menu/escape": [["menu"], ["click", "trigger"], ["key", "Escape"]],
    "popover/close": [["click", "popover-trigger"], ["click", "close"]],
    "popover/trigger": [["click", "popover-trigger"], ["click", "popover-trigger"]],
    "popover/escape": [["click", "popover-trigger"], ["key", "Escape"]],
}


def scenarios() -> dict:
    return {f"{use}/{start}": STARTS[start] + steps for use, steps in USES.items() for start in STARTS}


def record(chrome: Path, directory: Path, found: dict) -> dict:
    page = directory / "page.html"
    page.write_text(PAGE, encoding="utf-8")
    result = {}
    with offsets.LinuxChrome(chrome) as browser:
        command = browser.client.command
        command("Emulation.setFocusEmulationEnabled", {"enabled": True})

        def state():
            browser.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))",
                             await_promise=True)
            return browser.evaluate("state()")

        for name, steps in found.items():
            browser.load(page)
            # The pointer starts away from every element.
            command("Input.dispatchMouseEvent", {"type": "mouseMoved", "x": 700, "y": 500})
            records = []
            for step in steps:
                if step[0] == "menu":
                    browser.evaluate("menu()")
                    records.append([state()])
                elif step[0] == "key":
                    code, number = KEYS[step[1]]
                    states = []
                    for event in ("rawKeyDown", "keyUp"):
                        command("Input.dispatchKeyEvent", {"type": event, "key": step[1], "code": code,
                                                           "windowsVirtualKeyCode": number})
                        states.append(state())
                    records.append(states)
                else:
                    x, y = PLACES[step[1]]
                    states = []
                    for event in ("mouseMoved", "mousePressed", "mouseReleased"):
                        command("Input.dispatchMouseEvent", {
                            "type": event, "x": x, "y": y, "button": "none" if event == "mouseMoved" else "left",
                            "buttons": 1 if event == "mousePressed" else 0,
                            "clickCount": 0 if event == "mouseMoved" else 1})
                        states.append(state())
                    records.append(states)
            result[name] = records
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    steps = scenarios()
    with tempfile.TemporaryDirectory(prefix="div-press-focus-") as name:
        runs = [record(args.chrome, Path(name), steps) for _ in range(2)]
    if runs[0] != runs[1]:
        raise RuntimeError("two captures differ")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    lines = [f'  {json.dumps(key)}: {{"steps": {json.dumps(value)}, "states": {json.dumps(runs[0][key])}}}'
             for key, value in steps.items()]
    args.output.write_text(
        f'{{\n "chromium": "{offsets.CHROMIUM_VERSION}",\n "platform": "linux",\n'
        ' "state": "for each step, after the move, press and release or the key down and up: '
        'the focused element and whether it matches :focus-visible",\n'
        f' "page": {json.dumps(PAGE)},\n "scenarios": {{\n' + ",\n".join(lines) + "\n }\n}\n",
        encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
