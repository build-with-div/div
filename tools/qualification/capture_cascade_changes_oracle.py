#!/usr/bin/env python3
"""Record how pinned Chromium 147 restyles a page after one attribute changes.

The page is `tests/fidelity/fixtures/cascade-changes-v1/page.html` with the
sheet `page.css`. Its rules read a class, an id and an attribute of an element
from where the element itself, its descendants, its later siblings, their
descendants, or an ancestor through `:has()` is styled. Each step sets or
removes one attribute of one element; `getComputedStyle` then gives the probes
of `capture_cascade_oracle.py` for every element, by the id it had at first.
After every step the same markup is also parsed into a new document, which must
have the same styles.

The test `crates/divui/tests/cascade_oracle.rs` applies the same changes in
Div. The capture runs twice and must match.

Windows only: it uses the pinned Windows Chrome-for-Testing.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_cascade_oracle as cascade  # noqa: E402

FIXTURE = cascade.ROOT / "tests/fidelity/fixtures/cascade-changes-v1"

# (element, attribute, value); None removes the attribute.
STEPS = [
    ("target", "class", "on"),
    ("target", "class", "other"),
    ("target", "class", None),
    ("target", "id", "now"),
    ("target", "class", "on"),
    ("target", "id", "target"),
    ("target", "class", None),
    ("target", "data-k", "1"),
    ("target", "data-k", "2"),
    ("target", "data-k", None),
    ("next", "class", "next on"),
    ("next", "class", "next"),
    ("leaf4", "class", "leaf on"),
    ("root", "class", "on"),
    ("root", "class", "root"),
    # Each of these features is read from one place only, so that a wider
    # restyle for another rule can't hide a missing one.
    ("target", "data-self", ""),
    ("target", "data-self", None),
    ("target", "data-down", ""),
    ("target", "data-down", None),
    ("target", "data-beside", ""),
    ("target", "data-beside", None),
    ("leaf2", "data-up", ""),
    ("leaf2", "data-up", None),
    ("leaf2", "class", "leaf up"),
    ("leaf2", "class", "leaf"),
]

PREPARE = """window.named = {};
for (const element of document.body.querySelectorAll('[id]')) named[element.id] = element;"""

READ = """((probes, elements) => {
  const read = (element) => {
    const style = getComputedStyle(element);
    return Object.fromEntries(probes.map((name) => [name, style.getPropertyValue(name)]));
  };
  return elements.map(read);
})(%s, %s)"""

FRESH = """(() => {
  const frame = document.createElement('iframe');
  document.documentElement.append(frame);
  const copy = frame.contentDocument;
  copy.documentElement.innerHTML = document.head.outerHTML + document.body.outerHTML;
  const probes = %s;
  const values = [...copy.body.querySelectorAll('[id]')].map((element) => {
    const style = frame.contentWindow.getComputedStyle(element);
    return Object.fromEntries(probes.map((name) => [name, style.getPropertyValue(name)]));
  });
  frame.remove();
  return values;
})()"""


def capture(windows_chrome, chrome: Path) -> list[dict]:
    css = (FIXTURE / "page.css").read_text(encoding="utf-8")
    body = (FIXTURE / "page.html").read_text(encoding="utf-8")
    probes = json.dumps(cascade.PROBES)
    steps = []
    with tempfile.TemporaryDirectory(prefix="div-cascade-changes-") as directory:
        path = Path(directory) / "page.html"
        path.write_text(cascade.page(css, body), encoding="utf-8")
        with windows_chrome.WindowsChrome(chrome, 200, 200, 1.0) as browser:
            browser.load(path)
            browser.evaluate(PREPARE)
            names = browser.evaluate("Object.keys(named)")
            for change in [None, *STEPS]:
                if change is not None:
                    name, attribute, value = change
                    call = (f"removeAttribute({json.dumps(attribute)})" if value is None else
                            f"setAttribute({json.dumps(attribute)}, {json.dumps(value)})")
                    browser.evaluate(f"named[{json.dumps(name)}].{call}")
                values = browser.evaluate(READ % (probes, "Object.values(named)"))
                if values != browser.evaluate(FRESH % probes):
                    raise RuntimeError(f"{change}: the changed page differs from a fresh one")
                steps.append({"change": change, "elements": dict(zip(names, values))})
    return steps


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--output", type=Path, default=FIXTURE / "chromium-windows.json")
    args = parser.parse_args()
    import windows_chrome

    chrome = args.chrome or windows_chrome.DEFAULT_CHROME
    first, second = (capture(windows_chrome, chrome) for _ in range(2))
    if first != second:
        raise RuntimeError("the two captures differ")
    result = {
        "chromium": windows_chrome.CHROMIUM_VERSION,
        "chrome_sha256": windows_chrome.CHROME_SHA256,
        "platform": "windows",
        "probes": cascade.PROBES,
        "steps": first,
    }
    args.output.write_text(json.dumps(result, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(first)} steps, {sum(len(step['elements']) for step in first)} elements")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
