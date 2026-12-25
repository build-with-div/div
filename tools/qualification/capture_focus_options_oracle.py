#!/usr/bin/env python3
"""Capture `focus()` with `focusVisible` and `preventScroll` in pinned Chromium 147.

Each scenario clicks or presses a key first, or not, then calls `focus()` with
options, from the script or from a `pointerdown` listener. The record says
whether the target matches `:focus` and `:focus-visible`, and where its
scroller stands. `crates/divui/tests/focus_options.rs` replays it.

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
FIXTURE = ROOT / "tests/fidelity/fixtures/focus-options-v1/chromium-linux.json"

PAGE = """<!DOCTYPE html>
<style>
body { margin: 0 }
#scroller { position: absolute; left: 0; top: 0; width: 200px; height: 100px; overflow: auto }
#tall { position: relative; height: 1000px }
#low, #near { position: absolute; left: 10px; width: 50px; height: 20px }
#low { top: 500px } #near { top: 90px }
#button, #plain, #other { position: absolute; left: 220px; width: 80px; height: 30px }
#button { top: 0 } #plain { top: 40px } #other { top: 80px }
</style>
<div id="scroller"><div id="tall"><div id="near" tabindex="0"></div><div id="low" tabindex="0"></div></div></div>
<div id="button" tabindex="0"></div><div id="plain"></div><div id="other" tabindex="0"></div>
<script>
window.state = id => {
  const e = document.getElementById(id);
  return [document.activeElement === e, e.matches(":focus-visible"),
          document.getElementById("scroller").scrollTop];
};
</script>
"""

OPTIONS = {
    "none": None, "empty": {}, "hidden": {"focusVisible": False}, "shown": {"focusVisible": True},
    "still": {"preventScroll": True}, "hidden-still": {"focusVisible": False, "preventScroll": True},
}


# The key, its code and its Windows virtual key code.
KEYS = {"key": ("Shift", "ShiftLeft", 16), "control": ("Control", "ControlLeft", 17),
        "letter": ("a", "KeyA", 65), "down": ("ArrowDown", "ArrowDown", 40)}


def scenarios() -> dict:
    found = {}
    for name in OPTIONS:
        for target in ("button", "low", "near"):
            found[f"script/{name}/{target}"] = [["focus", target, name]]
        found[f"after-click/{name}"] = [["click", 260, 95], ["focus", "button", name]]
        found[f"after-key/{name}"] = [["click", 260, 95], ["key"], ["focus", "button", name]]
        found[f"pointerdown/{name}"] = [["on-pointerdown", "button", name], ["down", 260, 15],
                                        ["up", 260, 15]]
        found[f"pointerdown-prevented/{name}"] = [
            ["on-pointerdown-prevented", "button", name], ["down", 260, 15], ["up", 260, 15]]
        found[f"then-key/{name}"] = [["focus", "button", name], ["key"]]
        found[f"again/{name}"] = [["focus", "button", "hidden"], ["focus", "button", name]]
    # A key after a pointer focus, without `focus()`.
    for key in KEYS:
        found[f"pointer-focus/{key}"] = [["watch", "button", "none"], ["click", 260, 15], [key],
                                         ["click", 260, 15]]
    return found


def record(chrome: Path, directory: Path, scenario: dict) -> dict:
    page = directory / "page.html"
    page.write_text(PAGE, encoding="utf-8")
    result = {}
    with offsets.LinuxChrome(chrome) as browser:
        command = browser.client.command
        command("Emulation.setFocusEmulationEnabled", {"enabled": True})
        for name, steps in scenario.items():
            browser.load(page)
            records = []
            target = next(step[1] for step in steps if len(step) == 3 and isinstance(step[2], str))
            for step in steps:
                kind = step[0]
                options = json.dumps(OPTIONS[step[2]]) if len(step) == 3 and isinstance(step[2], str) else ""
                options = "" if options == "null" else options
                if kind == "focus":
                    browser.evaluate(f"document.getElementById({step[1]!r}).focus({options})")
                elif kind.startswith("on-pointerdown"):
                    prevent = "e.preventDefault();" if kind.endswith("prevented") else ""
                    browser.evaluate(f"document.getElementById({step[1]!r}).addEventListener('pointerdown', "
                                     f"e => {{ {prevent} e.currentTarget.focus({options}) }})")
                elif kind in KEYS and len(step) == 1:
                    key, code, number = KEYS[kind]
                    for event in ("keyDown", "keyUp"):
                        command("Input.dispatchKeyEvent", {"type": event, "key": key, "code": code,
                                                           "windowsVirtualKeyCode": number})
                elif kind == "watch":
                    pass
                else:
                    for event in {"click": ["mousePressed", "mouseReleased"], "down": ["mousePressed"],
                                  "up": ["mouseReleased"]}[kind]:
                        command("Input.dispatchMouseEvent", {
                            "type": event, "x": step[1], "y": step[2], "button": "left",
                            "buttons": 1 if event == "mousePressed" else 0, "clickCount": 1})
                browser.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))",
                                 await_promise=True)
                records.append(browser.evaluate(f"state({target!r})"))
            result[name] = records
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    steps = scenarios()
    with tempfile.TemporaryDirectory(prefix="div-focus-options-") as name:
        runs = [record(args.chrome, Path(name), steps) for _ in range(2)]
    if runs[0] != runs[1]:
        raise RuntimeError("two captures differ")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    lines = [f'  {json.dumps(key)}: {{"steps": {json.dumps(value)}, "states": {json.dumps(runs[0][key])}}}'
             for key, value in steps.items()]
    args.output.write_text(
        f'{{\n "chromium": "{offsets.CHROMIUM_VERSION}",\n "platform": "linux",\n'
        ' "state": "after each step: focused, :focus-visible, the scroller\'s scrollTop",\n'
        f' "options": {json.dumps(OPTIONS)},\n "scenarios": {{\n' + ",\n".join(lines) + "\n }\n}\n",
        encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
