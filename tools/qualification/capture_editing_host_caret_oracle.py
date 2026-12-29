#!/usr/bin/env python3
"""Capture where focus puts the selection of an editing host in pinned Chromium 147.

For each host of `HOSTS` and each list of steps in `STEPS`: the selection,
the focused element, the selection that the host's `focus` event sees and the
host's text after every step. `crates/divui/tests/editing_host_caret.rs` replays it.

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
FIXTURE = ROOT / "tests/fidelity/fixtures/editing-host-focus-v1/caret-linux.json"

# The children of the host: a text, or [name, children, attributes].
HOSTS = {
    "empty": [],
    "text": ["word"],
    "break": [["br", []]],
    "blocks": [["div", ["one"]], ["div", ["two"]]],
    "spaced": ["\n  ", ["p", ["one"]], "\n"],
    "space": [" "],
    "emptyblock": [["p", []], ["p", ["two"]]],
    "bold": [["b", ["one"]], "two"],
    "indent": ["\n  word"],
    "line": [["br", []], "word"],
    "blank": [["p", []]],
    "emptybold": [["b", []]],
    "field": [["input", []], "word"],
    "hidden": [["b", ["no"], {"style": "display: none"}], "yes"],
    "fixed": [["span", ["no"], {"contenteditable": "false"}], "yes"],
    "button": [["button", ["press"], {"id": "inner"}], "yes"],
    "link": ["see ", ["a", ["this"], {"id": "inner", "href": "#text"}]],
    "nested": [["div", ["deep"], {"id": "inner", "contenteditable": "true"}], "yes"],
}
# Paths lead from the body: 0 the paragraph, 1 the button before, 2 the host,
# 3 the host after it, 4 the button after.
STEPS = {
    "script": [["focus", "host"]],
    "tab": [["focus", "before"], ["key", "Tab"]],
    "back": [["focus", "other"], ["key", "Shift+Tab"]],
    "outside": [["select", [0, 0], 1, [0, 0], 3], ["focus", "host"]],
    "outside-tab": [["focus", "before"], ["select", [0, 0], 1, [0, 0], 3], ["key", "Tab"]],
    "again": [["focus", "host"], ["blur", "host"], ["focus", "host"]],
    "other": [["focus", "other"], ["focus", "host"], ["focus", "other"]],
    "leave": [["focus", "host"], ["focus", "after"], ["focus", "host"]],
    "inner": [["focus", "inner"], ["focus", "host"]],
    "type": [["focus", "host"], ["key", "x"], ["key", "y"]],
}
# Steps with a selection in the host, for the hosts with a text at `[2, 0]`.
WORD = {
    "within": [["select", [2, 0], 2, [2, 0], 2], ["focus", "host"], ["blur", "host"], ["focus", "host"]],
    "within-range": [["select", [2, 0], 1, [2, 0], 3], ["focus", "host"], ["focus", "after"],
                     ["key", "Shift+Tab"], ["key", "Shift+Tab"]],
    "return": [["focus", "host"], ["select", [2, 0], 3, [2, 0], 3], ["key", "Tab"], ["key", "Shift+Tab"]],
    "return-script": [["focus", "host"], ["select", [2, 0], 3, [2, 0], 3], ["focus", "after"], ["focus", "host"]],
    "into": [["select", [0, 0], 1, [2, 0], 3], ["focus", "host"]],
    "away": [["focus", "host"], ["select", [0, 0], 1, [0, 0], 3], ["key", "x"]],
    "to-other": [["focus", "host"], ["select", [3, 0], 2, [3, 0], 4], ["key", "x"]],
    "across": [["focus", "before"], ["select", [2, 0], 1, [3, 0], 2]],
    "across-again": [["focus", "before"], ["select", [2, 0], 1, [3, 0], 2], ["blur", "host"], ["focus", "host"]],
    "across-back": [["focus", "before"], ["select", [2, 0], 2, [0, 0], 2]],
    "from-button": [["focus", "before"], ["select", [2], 0, [2], 1], ["key", "x"]],
    "clear": [["focus", "host"], ["clear"], ["focus", "host"], ["blur", "host"], ["focus", "host"]],
}


def cases() -> dict[str, tuple[str, list]]:
    named = {f"{host}-{steps}": (host, STEPS[steps]) for host in HOSTS for steps in STEPS
             if steps != "inner" or host in ("button", "link", "nested")}
    return named | {f"text-{name}": ("text", steps) for name, steps in WORD.items()}


SCRIPT = """
const build = (parent, spec) => {
  if (typeof spec === 'string') return parent.append(spec);
  const element = document.createElement(spec[0]);
  for (const [name, value] of Object.entries(spec[2] || {})) element.setAttribute(name, value);
  parent.append(element);
  spec[1].forEach(child => build(element, child));
  return element;
};
const point = (node, offset) => {
  if (!node) return null;
  const path = [];
  for (; node !== document.body; node = node.parentNode) {
    if (!node.parentNode) return [null, offset];
    path.unshift([...node.parentNode.childNodes].indexOf(node));
  }
  return [path, offset];
};
const at = path => path.reduce((node, index) => node.childNodes[index], document.body);
window.seen = null;
window.selected = () => {
  const s = getSelection();
  return s.rangeCount ? [point(s.anchorNode, s.anchorOffset), point(s.focusNode, s.focusOffset)] : null;
};
window.state = () => {
  const event = seen;
  seen = null;
  return [selected(), document.activeElement.id || null, event, document.getElementById('host').textContent];
};
window.start = children => {
  document.body.textContent = '';
  build(document.body, ['p', ['static'], {id: 'text'}]);
  build(document.body, ['button', ['before'], {id: 'before'}]);
  build(document.body, ['div', children, {id: 'host', contenteditable: 'true'}])
    .addEventListener('focus', () => { seen = selected(); });
  build(document.body, ['div', ['else'], {id: 'other', contenteditable: 'true'}]);
  build(document.body, ['button', ['after'], {id: 'after'}]);
};
window.step = ([name, ...rest]) => {
  if (name === 'select') getSelection().setBaseAndExtent(at(rest[0]), rest[1], at(rest[2]), rest[3]);
  else if (name === 'clear') getSelection().removeAllRanges();
  else document.getElementById(rest[0])[name]();
};
"""


def record(chrome: Path, directory: Path) -> dict:
    page = directory / "page.html"
    page.write_text(f"<!DOCTYPE html>\n<body><script>{SCRIPT}</script></body>\n", encoding="utf-8")
    result = {}
    with offsets.LinuxChrome(chrome) as browser:
        command = browser.client.command
        command("Emulation.setFocusEmulationEnabled", {"enabled": True})
        for name, (host, steps) in cases().items():
            browser.load(page)
            browser.evaluate(f"start({json.dumps(HOSTS[host])})")
            states = []
            for step in steps:
                if step[0] == "key" and len(step[1]) == 1:
                    command("Input.dispatchKeyEvent", {"type": "keyDown", "key": step[1], "text": step[1],
                                                       "windowsVirtualKeyCode": ord(step[1].upper())})
                elif step[0] == "key":
                    for event in ("keyDown", "keyUp"):
                        command("Input.dispatchKeyEvent", {
                            "type": event, "key": "Tab", "code": "Tab", "windowsVirtualKeyCode": 9,
                            "modifiers": 8 if step[1].startswith("Shift") else 0})
                else:
                    browser.evaluate(f"step({json.dumps(step)})")
                browser.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))",
                                 await_promise=True)
                states.append(browser.evaluate("state()"))
            result[name] = [host, steps, states]
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-editing-caret-") as name:
        runs = [record(args.chrome, Path(name)) for _ in range(2)]
    if runs[0] != runs[1]:
        raise RuntimeError("two captures differ")

    def rows(values: dict) -> str:
        return ",\n".join(f"  {json.dumps(name)}: {json.dumps(value)}" for name, value in values.items())

    text = "{\n" + ",\n".join([
        f' "chromium": "{offsets.CHROMIUM_VERSION}"', ' "platform": "linux"',
        ' "states": "after each step: the selection\'s ends as [path from the body, offset], the focused'
        ' element\'s id, the selection that the host\'s focus event saw, and the host\'s text"',
        f' "hosts": {{\n{rows(HOSTS)}\n }}', f' "cases": {{\n{rows(runs[0])}\n }}']) + "\n}\n"
    args.output.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
