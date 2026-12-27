#!/usr/bin/env python3
"""Capture two things a text editor needs from pinned Chromium 147.

- `text-range-linux.json`: `Range.getClientRects()` for ranges inside text
  nodes, and `document.caretPositionFromPoint()` for points, on a page set in
  Ahem, whose glyphs are squares, so the numbers don't depend on the platform.
- `undo-linux.json`: the value and selection of a text control after each step
  of typing, deleting, moving, pasting, composing, undoing and redoing.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, then bring `lo` up. Each part
runs twice and must match. `crates/divui/tests/editor_oracle.rs` reads both.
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
FIXTURES = ROOT / "tests/fidelity/fixtures/editor-v1"
AHEM = ROOT / "crates/div-text/fonts/Ahem.ttf"

# Each box: its style and its children, text or [style, text] for a span.
# The test builds the same tree. Every box is 200px wide unless it says so.
BOXES = {
    "pre": ["white-space:pre", ["let x = 1;"]],
    "pre-tabs": ["white-space:pre;tab-size:4", ["\ta\tbc\t\td e"]],
    "pre-spans": ["white-space:pre", ["ab ", ["color:red", "cde"], " f"]],
    "wrap": ["white-space:normal;width:60px", ["ab cd efghi jk"]],
    "pre-wrap": ["white-space:pre-wrap;width:60px", ["ab  cd ef"]],
    "collapse": ["white-space:normal", ["  ab \n  cd  "]],
    "lines": ["white-space:pre", ["ab\ncde"]],
    "padded": ["white-space:pre;padding:5px 7px;margin-left:11px", ["abc"]],
    "size-13": ["white-space:pre;font-size:13px", ["abcd"]],
    "size-12.5": ["white-space:pre;font-size:12.5px", ["abcd"]],
    "size-10.3": ["white-space:pre;font-size:10.3px", ["abcd"]],
    "indent": ["white-space:pre;position:absolute;left:260px;top:20px;width:80px", ["wxyz"]],
    "scaled": ["white-space:pre;position:absolute;left:260px;top:60px;width:60px;"
               "transform:scale(2);transform-origin:0 0", ["abc"]],
}
BASE = "font-family:Ahem;font-size:10px;line-height:16px;width:200px;margin:0 0 4px 0"
VIEW = (400, 400)

RANGES = r"""(() => {
  const box = r => [r.x, r.y, r.width, r.height];
  const nodes = [], ranges = [], points = [];
  for (const element of document.querySelectorAll('[data-box]')) {
    const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT);
    let node, index = 0;
    while ((node = walker.nextNode())) nodes.push([element.dataset.box, index++, node]);
  }
  const rects = (name, index, node, start, end) => {
    const range = document.createRange();
    range.setStart(node, start);
    range.setEnd(node, end);
    ranges.push({ box: name, text: index, start, end,
                  rects: [...range.getClientRects()].map(box) });
  };
  for (const [name, index, node] of nodes) {
    const length = node.data.length;
    for (let at = 0; at <= length; at++) rects(name, index, node, at, at);
    for (let start = 0; start < length; start++)
      for (const end of new Set([start + 1, start + 3, length]))
        if (end <= length) rects(name, index, node, start, end);
  }
  for (const element of document.querySelectorAll('[data-box]')) {
    const r = element.getBoundingClientRect();
    for (let y = r.top + 3; y < r.bottom; y += 7)
      for (let x = r.left + 1; x < r.right; x += 7) {
        const at = document.caretPositionFromPoint(x, y);
        const found = at && nodes.find(([, , node]) => node === at.offsetNode);
        points.push({ x, y, found: found ? [found[0], found[1], at.offset] : null });
      }
  }
  return { ranges, points };
})()"""

UNDO = {
    "typing-is-one-step": ["", ["type", "abc def"], "undo", "redo"],
    "typing-after-a-value": ["one", ["select", 3, 3], ["type", " two"], "undo", "undo", "redo", "redo"],
    "move-splits": ["", ["type", "abc"], ["key", "ArrowLeft"], ["type", "de"], "undo", "undo", "redo", "redo"],
    "set-selection-splits": ["", ["type", "abc"], ["select", 1, 1], ["type", "d"], "undo", "undo"],
    "backspace-after-typing": ["", ["type", "abcd"], ["key", "Backspace"], ["key", "Backspace"], "undo", "undo", "redo", "redo"],
    "typing-after-backspace": ["", ["type", "abc"], ["key", "Backspace"], ["type", "de"], "undo", "undo", "redo", "redo"],
    "backspaces": ["hello", ["select", 5, 5], ["key", "Backspace"], ["key", "Backspace"], "undo", "undo", "redo"],
    "deletes": ["hello", ["select", 1, 1], ["key", "Delete"], ["key", "Delete"], "undo", "redo"],
    "backspace-then-delete": ["hello", ["select", 3, 3], ["key", "Backspace"], ["key", "Delete"], "undo", "undo", "redo"],
    "word-deletes": ["one two three", ["select", 13, 13], ["key", "Ctrl+Backspace"], ["key", "Ctrl+Backspace"], "undo", "undo", "redo"],
    "char-then-word-delete": ["one two", ["select", 7, 7], ["key", "Backspace"], ["key", "Ctrl+Backspace"], "undo", "undo"],
    "replace-selection": ["hello world", ["select", 6, 11], ["type", "xy"], "undo", "undo", "redo"],
    "replace-backward-selection": ["hello world", ["select", 6, 11, "backward"], ["type", "xy"], "undo", "redo"],
    "delete-selection": ["hello world", ["select", 0, 6], ["key", "Backspace"], "undo", "redo"],
    "delete-selection-then-type": ["hello world", ["select", 0, 6], ["key", "Backspace"], ["type", "ab"], "undo", "undo"],
    "type-after-undo": ["", ["type", "abc"], "undo", ["type", "x"], "undo", "redo", "redo"],
    "typing-continues-after-undo": ["", ["type", "ab"], ["key", "ArrowLeft"], ["type", "c"], "undo", ["type", "d"], "undo", "undo"],
    "insert-text": ["ab", ["select", 1, 1], ["insert", "XYZ"], ["type", "q"], "undo", "undo", "redo"],
    "paste": ["ab", ["select", 1, 1], ["type", "q"], ["paste", "XYZ"], ["type", "r"], "undo", "undo", "undo", "redo", "redo"],
    "cut": ["abcdef", ["select", 1, 3], ["cut"], ["type", "z"], "undo", "undo", "redo"],
    "blur": ["", ["type", "ab"], ["blur"], ["focus"], ["type", "cd"], "undo", "undo"],
    "value-set": ["", ["type", "abc"], ["value", "xyz"], "undo", ["type", "1"], "undo", "undo"],
    "same-value-set": ["", ["type", "abc"], ["value", "abc"], "undo", "redo"],
    "range-text": ["", ["type", "abc"], ["rangeText", "-", 1, 2], "undo", ["type", "d"], "undo", "undo"],
    "composition": ["", ["type", "a"], ["compose", "k"], ["compose", "ka"], ["commit", "\u304b"], ["type", "b"], "undo", "undo", "undo", "redo"],
}
AREA = {
    "enter": ["", ["type", "ab"], ["key", "Enter"], ["type", "cd"], "undo", "undo", "undo", "redo"],
    "area-typing": ["one\ntwo", ["select", 3, 3], ["type", "x"], ["key", "ArrowDown"], ["type", "y"], "undo", "undo"],
}
CODES = {"Backspace": 8, "Delete": 46, "ArrowLeft": 37, "ArrowDown": 40, "Enter": 13}
STATE = "[field.value, field.selectionStart, field.selectionEnd, field.selectionDirection]"


def text_range(chrome: Path, directory: Path) -> dict:
    parts = []
    for name, (style, children) in BOXES.items():
        body = "".join(child if isinstance(child, str) else f'<span style="{child[0]}">{child[1]}</span>'
                       for child in children)
        parts.append(f'<div data-box="{name}" style="{BASE};{style}">{body}</div>')
    page = directory / "range.html"
    page.write_text(
        "<!DOCTYPE html><meta charset=utf-8><style>@font-face{font-family:Ahem;src:url("
        f"{AHEM.as_uri()})}}body{{margin:0}}</style><body>" + "".join(parts), encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(page)
        browser.client.command("Emulation.setDeviceMetricsOverride", {
            "width": VIEW[0], "height": VIEW[1], "deviceScaleFactor": 1, "mobile": False})
        if not browser.evaluate("document.fonts.load('10px Ahem').then(f => f.length === 1)",
                                await_promise=True):
            raise RuntimeError("Ahem did not load")
        return browser.evaluate(RANGES)


def key(browser, name: str) -> None:
    control = name.startswith("Ctrl+")
    name = name.removeprefix("Ctrl+")
    text = {"text": "\r", "unmodifiedText": "\r"} if name == "Enter" else {}
    event = {"key": name, "code": name, "windowsVirtualKeyCode": CODES[name],
             "nativeVirtualKeyCode": CODES[name], "modifiers": 2 if control else 0}
    browser.client.command("Input.dispatchKeyEvent",
                           {"type": "keyDown" if text else "rawKeyDown", **event, **text})
    browser.client.command("Input.dispatchKeyEvent", {"type": "keyUp", **event})


def apply(browser, step) -> None:
    command = browser.client.command
    kind, *rest = [step] if isinstance(step, str) else step
    if kind in ("undo", "redo"):
        event = {"key": "z", "code": "KeyZ", "windowsVirtualKeyCode": 90, "modifiers": 2}
        command("Input.dispatchKeyEvent",
                {"type": "rawKeyDown", **event, "commands": [kind.capitalize()]})
        command("Input.dispatchKeyEvent", {"type": "keyUp", **event})
    elif kind == "type":
        for character in rest[0]:
            command("Input.dispatchKeyEvent", {
                "type": "keyDown", "key": character, "text": character, "unmodifiedText": character})
            command("Input.dispatchKeyEvent", {"type": "keyUp", "key": character})
    elif kind == "key":
        key(browser, rest[0])
    elif kind == "insert":
        command("Input.insertText", {"text": rest[0]})
    elif kind == "paste":
        browser.evaluate(f"navigator.clipboard.writeText({json.dumps(rest[0])})", await_promise=True)
        command("Input.dispatchKeyEvent", {"type": "rawKeyDown", "key": "v", "modifiers": 2,
                                           "windowsVirtualKeyCode": 86, "commands": ["Paste"]})
        command("Input.dispatchKeyEvent", {"type": "keyUp", "key": "v", "modifiers": 2})
    elif kind == "cut":
        command("Input.dispatchKeyEvent", {"type": "rawKeyDown", "key": "x", "modifiers": 2,
                                           "windowsVirtualKeyCode": 88, "commands": ["Cut"]})
        command("Input.dispatchKeyEvent", {"type": "keyUp", "key": "x", "modifiers": 2})
    elif kind == "compose":
        command("Input.imeSetComposition", {"text": rest[0], "selectionStart": len(rest[0]),
                                            "selectionEnd": len(rest[0])})
    elif kind == "commit":
        command("Input.insertText", {"text": rest[0]})
    elif kind == "select":
        browser.evaluate(f"field.setSelectionRange({', '.join(json.dumps(v) for v in rest)})")
    elif kind == "value":
        browser.evaluate(f"field.value = {json.dumps(rest[0])}")
    elif kind == "rangeText":
        browser.evaluate(f"field.setRangeText({', '.join(json.dumps(v) for v in rest)})")
    elif kind in ("blur", "focus"):
        browser.evaluate(f"field.{kind}()")
    else:
        raise ValueError(kind)


def undo(chrome: Path, directory: Path) -> dict:
    scenarios = {}
    with offsets.LinuxChrome(chrome) as browser:
        for tag, group in (("input", UNDO), ("textarea", AREA)):
            for name, (value, *steps) in group.items():
                page = directory / f"{name}.html"
                page.write_text(f"<!DOCTYPE html><meta charset=utf-8><{tag} id=field></{tag}>",
                                encoding="utf-8")
                browser.load(page)
                browser.client.command("Page.bringToFront")
                browser.evaluate(f"field.value = {json.dumps(value)}; field.focus()")
                records = [browser.evaluate(STATE)]
                for step in steps:
                    apply(browser, step)
                    records.append(browser.evaluate(STATE))
                scenarios[name] = {"tag": tag, "value": value, "steps": steps, "records": records}
    return {"scenarios": scenarios}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="div-editor-") as name:
        directory = Path(name)
        for part, capture in (("text-range", text_range), ("undo", undo)):
            first, second = (capture(args.chrome, directory) for _ in range(2))
            if first != second:
                raise RuntimeError(f"two captures of {part} differ")
            extra = {"base": BASE, "boxes": BOXES} if part == "text-range" else {}
            document = {"chromium": offsets.CHROMIUM_VERSION, "platform": "linux", **extra, **first}
            path = args.output / f"{part}-linux.json"
            path.write_text(json.dumps(document, ensure_ascii=True) + "\n", encoding="utf-8", newline="\n")
            print(f"wrote {path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
