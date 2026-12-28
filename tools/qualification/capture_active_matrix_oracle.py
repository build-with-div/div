#!/usr/bin/env python3
"""Capture which elements pinned Chromium 147 matches with `:active`.

Each scenario loads a fresh copy of one page and drives it with trusted input
through the DevTools input domain: `Input.dispatchMouseEvent` for a mouse
press held down (a `mousePressed` with no release until a later step) and
`Input.dispatchKeyEvent` for a key held down. The page is emulated as focused
(`Emulation.setFocusEmulationEnabled`). After each step the page waits two
animation frames and records the ids of every element
`document.querySelectorAll(':active')` returns, in tree order (`html` and
`body` by tag name).

Mouse scenarios press, read, release and read again, on: nested blocks
(`#outer > #middle > #inner`), a text inside a link and a `span` inside a
link, a `label for` a text input and a checkbox, a `label` that wraps a
checkbox, the text input and the checkbox themselves, an enabled button and
a `span` in it, a disabled button and a `span` in it, a `fieldset disabled`
button, and empty body space. Keyboard scenarios focus an element with
`focus()`, hold a key (Space or Enter) down, read, release it and read again,
on a button, a link, a checkbox, a `tabindex=0` div and a text input. A
press lands at a point read from `getBoundingClientRect` in the page: for a
link's text, the centre of the text node's first client rect.

Related fixture: `active-chain-v1` (Windows: nested blocks, moving while
pressed, and enabled and disabled buttons). This one adds labels, links,
inputs, `fieldset disabled` and held keys, on Linux.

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
FIXTURE = ROOT / "tests/fidelity/fixtures/active-matrix-v1/chromium-linux.json"

PAGE = """<!DOCTYPE html>
<meta charset="utf-8">
<style>
body { margin: 0; font: 14px 'DejaVu Sans' }
div, label, fieldset { box-sizing: border-box }
#outer { position: absolute; left: 0; top: 0; width: 120px; height: 60px }
#middle { padding: 10px }
#inner { display: block; height: 20px }
#links { position: absolute; left: 130px; top: 0 }
#labels { position: absolute; left: 0; top: 70px; width: 390px }
#buttons { position: absolute; left: 0; top: 150px; width: 390px }
#keys { position: absolute; left: 0; top: 220px; width: 390px }
fieldset { display: inline-block; margin: 0; padding: 2px; border: 1px solid }
</style>
<div id="outer"><div id="middle"><span id="inner">inner</span></div></div>
<div id="links"><a id="link" href="#nowhere" onclick="event.preventDefault()">link text</a>
 <a id="link2" href="#nowhere" onclick="event.preventDefault()"><span id="linkspan">span in link</span></a></div>
<div id="labels">
 <label id="labeltext" for="text">Name</label> <input id="text" type="text" style="width:80px">
 <label id="labelcheck" for="check">Check</label> <input id="check" type="checkbox">
 <label id="wrap"><input id="wrapped" type="checkbox"><span id="wrapspan">wrapped</span></label>
</div>
<div id="buttons">
 <button id="enabled"><span id="enabledspan">enabled</span></button>
 <button id="disabled" disabled><span id="disabledspan">disabled</span></button>
 <fieldset id="fieldset" disabled><button id="fsbutton">in fieldset</button></fieldset>
</div>
<div id="keys">
 <button id="kbutton">key button</button>
 <a id="klink" href="#nowhere" onclick="event.preventDefault()">key link</a>
 <input id="kcheck" type="checkbox">
 <div id="kdiv" tabindex="0" style="display:inline-block">key div</div>
 <input id="ktext" type="text" style="width:60px">
</div>
<script>
window.point = id => {
  const e = document.getElementById(id);
  let r = e.getBoundingClientRect();
  if (e.tagName === "A" && e.firstChild && e.firstChild.nodeType === 3) {
    const range = document.createRange();
    range.selectNodeContents(e.firstChild);
    r = range.getClientRects()[0];
  }
  return [r.left + r.width / 2, r.top + r.height / 2];
};
window.state = () => [...document.querySelectorAll(":active")].map(
  e => e.id || e.tagName.toLowerCase());
</script>
"""

# key, code, Windows virtual key code, text.
KEYS = {"Space": (" ", "Space", 32, " "), "Enter": ("Enter", "Enter", 13, "\r")}

MOUSE_TARGETS = ("inner", "middle", "link", "linkspan", "labeltext", "labelcheck", "wrapspan", "text",
                 "check", "enabled", "enabledspan", "disabled", "disabledspan", "fsbutton")
KEY_TARGETS = ("kbutton", "klink", "kcheck", "kdiv", "ktext")


def scenarios() -> dict:
    found = {}
    for target in MOUSE_TARGETS:
        found[f"mouse/{target}"] = [["press", target], ["release", target]]
    found["mouse/empty-body"] = [["press-at", 380, 290], ["release-at", 380, 290]]
    for target in KEY_TARGETS:
        for key in KEYS:
            found[f"key/{target}/{key}"] = [["focus", target], ["keydown", key], ["keyup", key]]
    return found


def mouse(command, kind: str, x: float, y: float) -> None:
    if kind == "press":
        command("Input.dispatchMouseEvent", {"type": "mouseMoved", "x": x, "y": y, "buttons": 0})
        command("Input.dispatchMouseEvent", {"type": "mousePressed", "x": x, "y": y, "button": "left",
                                             "buttons": 1, "clickCount": 1})
    else:
        command("Input.dispatchMouseEvent", {"type": "mouseReleased", "x": x, "y": y, "button": "left",
                                             "buttons": 0, "clickCount": 1})


def record(chrome: Path, directory: Path, steps_by_name: dict) -> dict:
    page = directory / "page.html"
    page.write_text(PAGE, encoding="utf-8")
    result = {}
    with offsets.LinuxChrome(chrome) as browser:
        command = browser.client.command
        command("Emulation.setFocusEmulationEnabled", {"enabled": True})
        for name, steps in steps_by_name.items():
            browser.load(page)
            command("Input.dispatchMouseEvent", {"type": "mouseMoved", "x": 395, "y": 295, "buttons": 0})
            records = [browser.evaluate("state()")]
            for step in steps:
                kind = step[0]
                if kind in ("press", "release"):
                    x, y = browser.evaluate(f"point({step[1]!r})")
                    mouse(command, kind, x, y)
                elif kind in ("press-at", "release-at"):
                    mouse(command, kind[:-3], step[1], step[2])
                elif kind == "focus":
                    browser.evaluate(f"document.getElementById({step[1]!r}).focus()")
                else:
                    key, code, vk, text = KEYS[step[1]]
                    event = {"type": "keyDown" if kind == "keydown" else "keyUp", "key": key, "code": code,
                             "windowsVirtualKeyCode": vk, "nativeVirtualKeyCode": vk}
                    if kind == "keydown":
                        event["text"] = text
                        event["unmodifiedText"] = text
                    command("Input.dispatchKeyEvent", event)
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
    with tempfile.TemporaryDirectory(prefix="div-active-matrix-") as name:
        runs = [record(args.chrome, Path(name), steps) for _ in range(2)]
    if runs[0] != runs[1]:
        raise RuntimeError("two captures differ")
    cases = [{"name": key, "steps": value, "active": runs[0][key]} for key, value in steps.items()]
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": ("headless CDP at 400x300 and 1x, focus emulation on, no network; trusted input through "
                   "Input.dispatchMouseEvent and Input.dispatchKeyEvent; a fresh page per case, the mouse "
                   "first moved to (395, 295); two animation frames after each step"),
        "page": PAGE,
        "keys": {k: {"key": v[0], "code": v[1], "windowsVirtualKeyCode": v[2], "text": v[3]}
                 for k, v in KEYS.items()},
        "steps": ("['press', id]: move to point(id) then mousePressed; ['release', id]: mouseReleased "
                  "there; ['press-at'|'release-at', x, y]: the same at a fixed point; ['focus', id]: "
                  "focus() from script; ['keydown'|'keyup', key]: one key event"),
        "record": ("active[0] before any step, then one per step: ids of the elements matching :active, in "
                   "tree order (html and body by tag name)"),
        "cases": cases,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {args.output} ({len(cases)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
