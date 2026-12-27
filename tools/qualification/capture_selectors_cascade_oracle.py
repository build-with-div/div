#!/usr/bin/env python3
"""Record what pinned Chromium 147 does with `@scope`, `@starting-style`, the
form and direction pseudo-classes and the newer media features.

tests/fidelity/fixtures/selectors-cascade-v1/cases.json holds the cases: a
style sheet, which the document adopts, a tree of elements (depth, tag,
attributes, text) and steps to take. For each one the page makes a frame with
the tree in its body, runs a frame, and writes down each element's computed
`opacity`, before and after every step. An element that a step puts before
another comes last in what follows. The page also evaluates the media queries
of the file, and reads its `@scope` preludes. Last, the browser gets the mouse
and key input of the file's `user` part on a page of controls, and the ids that match `:user-valid` and
`:user-invalid` are written down after every step. The result is
chromium-linux.json next to it, which
crates/divui/tests/selectors_cascade_oracle.rs compares.

    unshare --user --map-root-user --net sh -c 'ip link set lo up; exec "$0" "$@"' \
        python3 tools/qualification/capture_selectors_cascade_oracle.py \
        --chrome ~/openui-oracle/chrome/linux-147.0.7727.50/chrome-linux64/chrome
    ... --check
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))

import capture_offset_metrics_oracle as offsets  # noqa: E402

FIXTURES = Path(__file__).resolve().parents[2] / "tests/fidelity/fixtures/selectors-cascade-v1"
CASES = FIXTURES / "cases.json"
OUTPUT = FIXTURES / "chromium-linux.json"

PAGE = "<!DOCTYPE html><html><head></head><body></body></html>"

SCRIPT = """
(async () => {
const input = @INPUT@;
const frames = view => new Promise(done => view.requestAnimationFrame(
  () => view.requestAnimationFrame(done)));
async function run(test) {
  const frame = document.createElement('iframe');
  document.body.append(frame);
  const page = frame.contentDocument;
  page.open();
  page.write('<!DOCTYPE html><html><head></head><body></body></html>');
  page.close();
  const sheet = new frame.contentWindow.CSSStyleSheet();
  sheet.replaceSync(test.css);
  page.adoptedStyleSheets = [sheet];
  const elements = [];
  const path = [page.body];
  for (const [depth, tag, attributes, text] of test.tree) {
    const element = page.createElement(tag);
    for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
    if (text) element.append(text);
    path.length = depth + 1;
    path[depth].append(element);
    path.push(element);
    elements.push(element);
  }
  for (const form of page.forms) form.addEventListener('submit', event => event.preventDefault());
  const read = () => elements.map(element => frame.contentWindow.getComputedStyle(element).opacity);
  await frames(frame.contentWindow);
  const steps = [read()];
  for (const [action, index, value, attribute] of test.actions || []) {
    const element = elements[index];
    if (action === 'submit') element.requestSubmit();
    else if (action === 'reset') element.reset();
    else if (action === 'click') element.click();
    else if (action === 'unhide') element.removeAttribute('class');
    else if (['remove', 'showPopover', 'hidePopover', 'showModal', 'close'].includes(action)) element[action]();
    else if (action === 'move') elements[value].append(element);
    else if (action === 'text') element.firstChild ? element.firstChild.data = value : element.append(value);
    else if (action === 'value') element.value = value;
    else if (action === 'prepend') {
      const added = page.createElement(value);
      if (attribute) added.setAttribute(attribute, '');
      element.before(added);
      elements.push(added);
    } else if (value === null) element.removeAttribute(action);
    else element.setAttribute(action, value);
    await frames(frame.contentWindow);
    steps.push(read());
  }
  frame.remove();
  return steps;
}
const cases = {};
for (const test of input.cases) cases[test.name] = await run(test);
const media = Object.fromEntries(input.media.map(query => [query, matchMedia(query).matches]));
const preludes = Object.fromEntries(input.preludes.map(prelude => {
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(`@scope ${prelude} { b { opacity: 1 } }`);
  return [prelude, sheet.cssRules.length === 1];
}));
return {cases, media, preludes};
})()
"""


KEYS = {
    "Tab": ("Tab", 9, None),
    "Backspace": ("Backspace", 8, None),
    "End": ("End", 35, None),
    "ArrowDown": ("ArrowDown", 40, None),
    "ArrowUp": ("ArrowUp", 38, None),
    "ArrowRight": ("ArrowRight", 39, None),
    " ": ("Space", 32, " "),
}


def user_input(browser, user: dict) -> list:
    """Take the steps of `user`, and what matches after each one."""
    command = browser.client.command
    settle = ("new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))"
              ".then(() => ['valid', 'invalid'].map(state =>"
              " [...document.querySelectorAll(':user-' + state)].map(one => one.id)))")
    found = [browser.evaluate(settle, await_promise=True)]
    for action, value in user["steps"]:
        if action == "click":
            x, y = browser.evaluate(
                f"(() => {{ const box = document.getElementById({json.dumps(value)})"
                ".getBoundingClientRect();"
                " return [box.x + box.width / 2, box.y + box.height / 2]; })()")
            for kind in ("mousePressed", "mouseReleased"):
                command("Input.dispatchMouseEvent", {
                    "type": kind, "x": x, "y": y, "button": "left", "clickCount": 1})
        elif action == "spin":
            x, y = browser.evaluate(
                f"(() => {{ const box = document.getElementById({json.dumps(value)})"
                ".getBoundingClientRect(); return [box.right - 9, box.y + 6]; })()")
            command("Input.dispatchMouseEvent", {"type": "mouseMoved", "x": x, "y": y})
            for kind in ("mousePressed", "mouseReleased"):
                command("Input.dispatchMouseEvent", {
                    "type": kind, "x": x, "y": y, "button": "left", "clickCount": 1})
        elif action == "focus":
            browser.evaluate(f"document.getElementById({json.dumps(value)}).focus()")
        elif action == "type":
            for character in value:
                command("Input.dispatchKeyEvent", {
                    "type": "keyDown", "key": character, "text": character})
                command("Input.dispatchKeyEvent", {"type": "keyUp", "key": character})
        elif action == "press":
            code, number, text = KEYS[value]
            event = {"key": value, "code": code, "windowsVirtualKeyCode": number}
            down = {"type": "keyDown", "text": text} if text else {"type": "rawKeyDown"}
            command("Input.dispatchKeyEvent", {**event, **down})
            command("Input.dispatchKeyEvent", {**event, "type": "keyUp"})
        else:
            raise SystemExit(f"unknown step {action}")
        found.append(browser.evaluate(settle, await_promise=True))
    return found


def capture(chrome: Path) -> dict:
    source = CASES.read_text(encoding="utf-8")
    with tempfile.TemporaryDirectory(prefix="div-selectors-cascade-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(PAGE, encoding="utf-8")
        with offsets.LinuxChrome(chrome) as browser:
            browser.load(page)
            found = browser.evaluate(SCRIPT.replace("@INPUT@", source), await_promise=True)
            user = json.loads(source)["user"]
            page.write_text(PAGE.replace("</body>", user["html"] + "</body>"), encoding="utf-8")
            browser.load(page)
            found["user"] = user_input(browser, user)
    return {
        "chromium": offsets.CHROMIUM_VERSION,
        "chrome_sha256": hashlib.sha256(chrome.read_bytes()).hexdigest(),
        "platform": "linux",
        "cases_sha256": hashlib.sha256(source.encode()).hexdigest(),
        **found,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--check", action="store_true", help="fail unless a recapture matches")
    args = parser.parse_args()
    text = json.dumps(capture(args.chrome), indent=1) + "\n"
    if args.check:
        if OUTPUT.read_text(encoding="utf-8") != text:
            raise SystemExit("the recapture differs from the committed fixture")
        print("the recapture matches the committed fixture")
        return 0
    OUTPUT.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {OUTPUT}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
