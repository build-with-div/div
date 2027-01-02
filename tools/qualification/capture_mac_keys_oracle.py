#!/usr/bin/env python3
"""Record what the text keys of macOS do in Chrome for Testing 147.0.7727.50.

macOS gives each key press in text the names of one or more actions, such as
`moveToBeginningOfParagraph:` for Control-A. Its list is a file of the system,
`StandardKeyBinding.dict`. A headless Chrome gets no keys from macOS, so the
recorder reads that list and hands Chrome the actions with each press, over the
DevTools protocol. What they do to the text is Chrome's.

Recorded are the keys that move the caret, select or delete, in text fields,
text areas and elements with `contenteditable`, from several places: the text,
the selection and the `input` events after each press.

Control-O is the one key here whose text macOS inserts itself:
`insertNewlineIgnoringFieldEditor:` is recorded as Chrome's `InsertNewline`.

The mouse is recorded too: the events of a click with Control held.

`crates/divui/src/mac_keys_oracle.rs` compares. Every case runs twice and
must give the same.

    python tools/qualification/capture_mac_keys_oracle.py --chrome <binary> --output <new directory>
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import platform
import plistlib
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_ua_sheet_oracle as harness  # noqa: E402

BINDINGS = Path("/System/Library/Frameworks/AppKit.framework/Resources/StandardKeyBinding.dict")
NAMES = {"\uf700": "ArrowUp", "\uf701": "ArrowDown", "\uf702": "ArrowLeft", "\uf703": "ArrowRight",
         "\uf728": "Delete", "\uf729": "Home", "\uf72b": "End", "\uf72c": "PageUp", "\uf72d": "PageDown",
         "\x7f": "Backspace"}
CODES = {"ArrowUp": 38, "ArrowDown": 40, "ArrowLeft": 37, "ArrowRight": 39, "Delete": 46, "Home": 36, "End": 35,
         "PageUp": 33, "PageDown": 34, "Backspace": 8}
# The DevTools protocol's bits for Option, Control, Command and Shift.
HELD = {"~": 1, "^": 2, "@": 4, "$": 8}
ACTIONS = ("move", "delete", "transpose", "yank", "page")
PAGE = """<!DOCTYPE html><meta charset=utf-8><body style="margin:0">
<style>input,textarea,div.host{display:none;font:20px/20px Courier;width:130px;padding:0;border:0;margin:0}
.now{display:block!important}textarea{height:40px;resize:none;scrollbar-width:none}</style>
<input id=input><textarea id=textarea></textarea><div id=host class=host contenteditable></div>
<script>
const heard = [];
for (const element of [input, textarea, host])
    element.addEventListener('input', event => heard.push([event.inputType, event.data]));
function show(kind, content, direction) {
    for (const element of [input, textarea, host]) element.className = element === host ? 'host' : '';
    const element = window[kind];
    element.classList.add('now');
    element.dir = direction;
    if (kind === 'host') element.innerHTML = content; else element.value = content;
    element.focus();
    element.scrollTop = 0;
    heard.length = 0;
}
const node = path => path.reduce((at, index) => at.childNodes[index], host);
function select(kind, from, to) {
    if (kind === 'host') getSelection().setBaseAndExtent(node(from[0]), from[1], node(to[0]), to[1]);
    else window[kind].setSelectionRange(Math.min(from, to), Math.max(from, to), to < from ? 'backward' : 'forward');
}
function encode(at, offset) {
    const path = [];
    for (; at !== host; at = at.parentNode) path.unshift([...at.parentNode.childNodes].indexOf(at));
    return [path, offset];
}
function found(kind) {
    const events = heard.splice(0);
    if (kind === 'host') {
        const s = getSelection();
        return [host.innerHTML, encode(s.anchorNode, s.anchorOffset), encode(s.focusNode, s.focusOffset), events];
    }
    const e = window[kind], back = e.selectionDirection === 'backward';
    const ends = [e.selectionStart, e.selectionEnd];
    return [e.value, ends[+back], ends[+!back], events];
}
</script>"""
LINES = "one two three four\nfive\n\nsix seven"
BLOCKS = "<div>one two three four</div><div>five</div><div><br></div><div>six seven</div>"
# The element, its text, its direction, and the selections to begin with.
TEXTS = {
    "field": ("input", "one two, three", "ltr", [(0, 0), (5, 5), (7, 7), (14, 14), (4, 7), (7, 4), (5, 6), (6, 5)]),
    "area": ("textarea", LINES, "ltr", [(at, at) for at in (0, 5, 8, 10, 18, 19, 21, 23, 24, 25, 34)] 
             + [(5, 21), (21, 5), (9, 10), (10, 9), (18, 21), (23, 21), (20, 24), (26, 24)]),
    "hebrew": ("input", "אבג דהו זחט", "rtl", [(0, 0), (5, 5), (11, 11), (4, 7)]),
    "graphemes": ("input", "a👩‍💻é́b", "ltr", [(0, 0), (1, 1), (6, 6), (8, 8), (9, 9)]),
    # A skin tone, a flag, a keycap, and vowel signs of Hindi, Thai and Arabic.
    "marks": ("input", "👍🏽🇫🇷1️⃣नि" "กั" "بَ", "ltr", [(at, at) for at in (4, 8, 11, 13, 15, 17)]),
    "host": ("host", BLOCKS, "ltr", [
        ([[0, 0], 0], [[0, 0], 0]), ([[0, 0], 5], [[0, 0], 5]), ([[0, 0], 10], [[0, 0], 10]),
        ([[0, 0], 18], [[0, 0], 18]), ([[1, 0], 0], [[1, 0], 0]), ([[1, 0], 2], [[1, 0], 2]),
        ([[1, 0], 4], [[1, 0], 4]), ([[2], 0], [[2], 0]), ([[3, 0], 9], [[3, 0], 9]),
        ([[0, 0], 5], [[1, 0], 2]), ([[1, 0], 2], [[0, 0], 5]), ([[0, 0], 5], [[0, 0], 6]),
        ([[0, 0], 6], [[0, 0], 5])]),
}
# What a deletion cuts, Control-Y puts back.
SEQUENCES = [
    ("field", 5, ["^y"]), ("field", 5, ["^k", "^y"]), ("field", 5, ["^k", "^y", "^y"]),
    ("field", 14, ["~Backspace", "~Backspace", "^y"]), ("field", 14, ["~Backspace", "^b", "~Backspace", "^y"]),
    ("field", 3, ["~Delete", "~Delete", "^y"]), ("field", 7, ["@Backspace", "^e", "^y"]),
    ("field", 7, ["~Backspace", "~Delete", "^y"]), ("field", 7, ["^h", "^d", "^y"]),
    ("field", 4, ["$^~f", "^k", "^e", "^y"]), ("field", 4, ["$^~f", "^h", "^e", "^y"]),
    ("field", 4, ["$^~f", "^k", "$^a", "^y"]), ("field", 4, ["$^~f", "~Backspace", "^e", "^y"]),
    ("area", 10, ["^k", "^k", "^k", "^y"]), ("area", 19, ["^t", "^t"]), ("area", 10, ["^n", "^n", "^n", "^n"]),
    ("area", 34, ["^p", "^p", "^p", "^p"]), ("area", 10, ["~ArrowDown", "~ArrowDown", "~ArrowDown"]),
    ("area", 30, ["~ArrowUp", "~ArrowUp", "~ArrowUp", "~ArrowUp"]), ("area", 10, ["^o", "^o"]),
    ("host", [[0, 0], 10], ["^k", "^k", "^y"]), ("host", [[1, 0], 2], ["^o", "^o"]),
]
MOUSE = """<!DOCTYPE html><body style="margin:0"><button id=button style="width:100px;height:40px">a</button>
<script>const heard = [];
for (const type of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click', 'auxclick', 'contextmenu'])
    addEventListener(type, event => {
        heard.push([event.type, event.button, event.buttons, event.ctrlKey, event.detail]);
        if (type === 'contextmenu') event.preventDefault();
    });
</script>"""


def bindings() -> dict[str, list[str]]:
    """The keys of text, as `^$a`, and the names of their actions in Chrome."""
    found = {}
    for binding, actions in plistlib.loads(BINDINGS.read_bytes()).items():
        held, key = binding[:-1], binding[-1]
        actions = [actions] if isinstance(actions, str) else list(actions)
        if binding == "^o":
            actions[0] = "insertNewline:"
        elif key not in NAMES and not key.isalpha() or not all(action.startswith(ACTIONS) for action in actions):
            continue
        if key.isupper():
            held, key = held + "$", key.lower()
        found["".join(sorted(held)) + NAMES.get(key, key)] = [action.rstrip(":") for action in actions]
    return dict(sorted(found.items()))


def press(call, binding: str, actions: list[str]) -> None:
    key = binding.lstrip("~^@$")
    held = [bit for sign, bit in HELD.items() if sign in binding[:-len(key)]]
    event = {"key": key, "windowsVirtualKeyCode": CODES.get(key) or ord(key.upper()),
             "code": key if key in CODES else f"Key{key.upper()}", "modifiers": sum(held)}
    call("Input.dispatchKeyEvent", {"type": "rawKeyDown", "commands": actions, **event})
    call("Input.dispatchKeyEvent", {"type": "keyUp", **event})


def capture(chrome: Path) -> dict:
    keys = bindings()
    with harness.LinuxChrome(chrome) as browser, tempfile.TemporaryDirectory() as folder:
        call = browser.client.command
        call("Emulation.setFocusEmulationEnabled", {"enabled": True})

        def load(content: str) -> None:
            page = Path(folder) / "page.html"
            page.write_text(content, encoding="utf-8")
            browser.load(page)

        def run(name: str, start, end, pressed: list[str]) -> list:
            kind, text, direction, _ = TEXTS[name]
            arguments = json.dumps([kind, text, direction])[1:-1]
            browser.evaluate(f"(show({arguments}), select({json.dumps([kind, start, end])[1:-1]}), 0)")
            states = []
            for binding in pressed:
                press(call, binding, keys[binding])
                states.append(browser.evaluate(f"found({json.dumps(kind)})"))
            return states

        load(PAGE)
        recorded = {"bindings": keys, "texts": {name: text[:3] for name, text in TEXTS.items()}}
        recorded["keys"] = {name: [[start, end, {key: run(name, start, end, [key])[0] for key in keys if key != "^y"}]
                                   for start, end in starts] for name, (_, _, _, starts) in TEXTS.items()}
        # What was cut outlasts its page: the first Control-Y puts back the last cut from above.
        recorded["sequences"] = []
        for name, start, pressed in SEQUENCES:
            load(PAGE)
            recorded["sequences"].append([name, start, pressed, run(name, start, start, pressed)])
        load(MOUSE)
        mouse = {"x": 20, "y": 20, "button": "left", "clickCount": 1, "modifiers": 2}
        call("Input.dispatchMouseEvent", {"type": "mousePressed", "buttons": 1, **mouse})
        call("Input.dispatchMouseEvent", {"type": "mouseReleased", "buttons": 0, **mouse})
        recorded["control click"] = browser.evaluate("heard")
    return recorded


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    options = parser.parse_args()
    if sys.platform != "darwin":
        parser.error("this records the keys of macOS")
    first, second = capture(options.chrome), capture(options.chrome)
    if first != second:
        raise SystemExit("two captures differ")
    options.output.mkdir(parents=True)
    header = {"browser": f"Chrome {harness.CHROMIUM_VERSION}", "macos": platform.mac_ver()[0]}
    lines = [f'"recorded": {json.dumps(header)}']
    lines += [f"{json.dumps(name)}: {json.dumps(value, ensure_ascii=False)}" for name, value in first.items()]
    (options.output / "chromium.json").write_text("{" + ",\n".join(lines) + "}\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
