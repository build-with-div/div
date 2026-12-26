#!/usr/bin/env python3
"""Record what pinned Chromium 147 does with `@scope`, `@starting-style`, the
form and direction pseudo-classes and the newer media features.

tests/fidelity/fixtures/selectors-cascade-v1/cases.json holds the cases: a
style sheet, a tree of elements (depth, tag, attributes, text) and steps to
take. For each one the page makes a frame with the tree in its body, runs a
frame, and writes down each element's computed `opacity`, before and after
every step. It also evaluates the media queries of the file. The result is
chromium-linux.json next to it, which
crates/div-engine/tests/selectors_cascade_oracle.rs compares.

    unshare --user --map-root-user --net python3 \
        tools/qualification/capture_selectors_cascade_oracle.py \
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
  const style = page.createElement('style');
  style.textContent = test.css;
  page.head.append(style);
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
  for (const [action, index] of test.actions || []) {
    if (action === 'submit') elements[index].requestSubmit();
    if (action === 'reset') elements[index].reset();
    if (action === 'unhide') elements[index].removeAttribute('class');
    await frames(frame.contentWindow);
    steps.push(read());
  }
  frame.remove();
  return steps;
}
const cases = {};
for (const test of input.cases) cases[test.name] = await run(test);
const media = Object.fromEntries(input.media.map(query => [query, matchMedia(query).matches]));
return {cases, media};
})()
"""


def capture(chrome: Path) -> dict:
    source = CASES.read_text(encoding="utf-8")
    with tempfile.TemporaryDirectory(prefix="div-selectors-cascade-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(PAGE, encoding="utf-8")
        with offsets.LinuxChrome(chrome) as browser:
            browser.load(page)
            found = browser.evaluate(SCRIPT.replace("@INPUT@", source), await_promise=True)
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
