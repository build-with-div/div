#!/usr/bin/env python3
"""Capture which elements with `contenteditable` take focus in pinned Chromium 147.

For each element of the page: what `focus()` focuses, what a click focuses, and
whether that matches `:focus-visible`; then the order Tab visits, and what
stays focused when the attribute changes.
`crates/divui/tests/editing_host_focus.rs` replays it.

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
FIXTURE = ROOT / "tests/fidelity/fixtures/editing-host-focus-v1/chromium-linux.json"

# id, parent, the attributes. Every element is 10px high, in the page's order;
# a child covers the right half of its parent.
ELEMENTS = [
    ("before", None, {"tabindex": "0"}),
    ("empty", None, {"contenteditable": ""}),
    ("true", None, {"contenteditable": "true"}),
    ("upper", None, {"contenteditable": "TRUE"}),
    ("plaintext", None, {"contenteditable": "plaintext-only"}),
    ("false", None, {"contenteditable": "false"}),
    ("inherit", None, {"contenteditable": "inherit"}),
    ("unknown", None, {"contenteditable": "yes"}),
    ("spaces", None, {"contenteditable": " true "}),
    ("negative", None, {"contenteditable": "true", "tabindex": "-1"}),
    ("host", None, {"contenteditable": "true"}),
    ("host-child", "host", {}),
    ("outer", None, {"contenteditable": "true"}),
    ("outer-true", "outer", {"contenteditable": "true"}),
    ("mixed", None, {"contenteditable": "true"}),
    ("mixed-false", "mixed", {"contenteditable": "false"}),
    ("island", "mixed-false", {"contenteditable": "true"}),
    ("odd", None, {"contenteditable": "true"}),
    ("odd-unknown", "odd", {"contenteditable": "yes"}),
    ("odd-inner", "odd-unknown", {"contenteditable": "plaintext-only"}),
    ("tabbed", None, {"contenteditable": "true"}),
    ("tabbed-child", "tabbed", {"tabindex": "0"}),
    ("around-button", None, {"contenteditable": "true"}),
    ("button", "around-button", {}),
    ("around-input", None, {"contenteditable": "true"}),
    ("input", "around-input", {}),
    ("around-link", None, {"contenteditable": "true"}),
    ("a", "around-link", {"href": "#before"}),
    ("after", None, {"tabindex": "0"}),
]
# An element is a `div`, but for these ids, which are its name too.
TAGS = ("button", "input", "a")
CHANGES = [["contenteditable", "false"], ["contenteditable", None], ["contenteditable", "plaintext-only"]]


def markup(parent: str | None = None) -> str:
    out = ""
    for name, owner, attributes in ELEMENTS:
        if owner == parent:
            given = "".join(f' {key}="{value}"' for key, value in attributes.items())
            tag = name if name in TAGS else "div"
            out += f'<{tag} id="{name}"{given}>' + ("" if tag == "input" else f"{markup(name)}</{tag}>")
    return out


PAGE = f"""<!DOCTYPE html>
<style>
body {{ margin: 0 }}
div {{ width: 200px; height: 10px }}
div > * {{ display: block; box-sizing: border-box; height: 10px; margin: 0 0 0 50%; width: 50%; padding: 0; border: 0 }}
</style>
{markup()}
<script>
window.focused = () => {{
  const e = document.activeElement;
  return e === document.body ? null : [e.id, e.matches(":focus-visible")];
}};
</script>
"""


def record(chrome: Path, directory: Path) -> dict:
    page = directory / "page.html"
    page.write_text(PAGE, encoding="utf-8")
    result: dict = {"script": {}, "click": {}, "tab": [], "change": []}
    with offsets.LinuxChrome(chrome) as browser:
        command = browser.client.command
        command("Emulation.setFocusEmulationEnabled", {"enabled": True})

        def focused():
            browser.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))",
                             await_promise=True)
            return browser.evaluate("focused()")

        for name, _, _ in ELEMENTS:
            browser.load(page)
            browser.evaluate(f"document.getElementById({name!r}).focus()")
            result["script"][name] = focused()
            browser.load(page)
            x, y = browser.evaluate(f"(r => [r.left + 5, r.top + 5])(document.getElementById({name!r})"
                                    ".getBoundingClientRect())")
            for event in ("mousePressed", "mouseReleased"):
                command("Input.dispatchMouseEvent", {
                    "type": event, "x": x, "y": y, "button": "left",
                    "buttons": 1 if event == "mousePressed" else 0, "clickCount": 1})
            result["click"][name] = [x, y, focused()]
        browser.load(page)
        browser.evaluate("document.getElementById('before').focus()")
        while not result["tab"] or result["tab"][-1] != "after":
            for event in ("keyDown", "keyUp"):
                command("Input.dispatchKeyEvent", {"type": event, "key": "Tab", "code": "Tab",
                                                   "windowsVirtualKeyCode": 9})
            result["tab"].append(focused()[0])
        for name, value in CHANGES:
            browser.load(page)
            browser.evaluate("document.getElementById('true').focus()")
            change = f"removeAttribute({name!r})" if value is None else f"setAttribute({name!r}, {value!r})"
            browser.evaluate(f"document.getElementById('true').{change}")
            result["change"].append([name, value, focused()])
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-editing-host-") as name:
        runs = [record(args.chrome, Path(name)) for _ in range(2)]
    if runs[0] != runs[1]:
        raise RuntimeError("two captures differ")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    result = runs[0]
    parts = [
        f' "chromium": "{offsets.CHROMIUM_VERSION}"', ' "platform": "linux"',
        ' "focused": "the focused element\'s id and whether it matches :focus-visible, or null"',
        ' "elements": [\n' + ",\n".join(f"  {json.dumps(element)}" for element in ELEMENTS) + "\n ]",
    ]
    for key in ("script", "click"):
        rows = ",\n".join(f"  {json.dumps(name)}: {json.dumps(value)}" for name, value in result[key].items())
        parts.append(f' "{key}": {{\n{rows}\n }}')
    parts += [f' "{key}": {json.dumps(result[key])}' for key in ("tab", "change")]
    args.output.write_text("{\n" + ",\n".join(parts) + "\n}\n", encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
