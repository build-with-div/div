#!/usr/bin/env python3
"""Record pinned Chromium 147's default style for the form-controls part.

The browser style preset's sheet (`crates/divui/src/user_agent/html.css`) is
written from the HTML Standard's rendering section. Its form-controls part
covers the `button` element's box: display, padding, border widths and
styles, box sizing and text alignment. This script records what pinned
Chromium 147 computes for `button` elements with no author CSS, so the native
test `crates/divui/tests/ua_form_controls_oracle.rs` can compare Div's preset
with it. Chromium is the oracle only: none of its source is read.

It measures as `capture_ua_sheet_oracle.py` does, with the same browser
launch: each case is one element on its own standards-mode page, created with
`document.createElement`, placed once in the body and once inside a
`<div hidden>`, each beside an `x-ref` element (an unknown element, which no
user-agent rule names). For each copy it records every longhand
`getComputedStyle` enumerates whose value differs from the `x-ref` beside it.

- `computed` is the copy inside the hidden `div`: its resolved values are
  computed values, and the native test compares them.
- `rendered` is the copy in the body. Its longhands are recorded with its box:
  `getBoundingClientRect()`'s width and height and `offsetWidth` and
  `offsetHeight`. They are evidence of the used box an empty button gets.

The cases differ in text (none, or `x`) and in the `type` attribute, which
no rule of the part names; their computed values should therefore agree.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
from pathlib import Path
import tempfile

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fidelity/fixtures/ua-form-controls-v1"
SHEET_ORACLE = ROOT / "tools/qualification/capture_ua_sheet_oracle.py"

# (case id, attributes, text).
CASES: list[tuple[str, dict[str, str], str]] = [
    ("button-empty", {}, ""),
    ("button", {}, "x"),
    ("button-type-button", {"type": "button"}, "x"),
    ("button-type-submit", {"type": "submit"}, "x"),
    ("button-type-reset", {"type": "reset"}, "x"),
    ("button-type-button-empty", {"type": "button"}, ""),
]

PAGE = "<!DOCTYPE html><html><head><title>ua</title></head><body></body></html>"

SCRIPT = """
(() => {
  const [attributes, text] = %s;
  const make = (name, attrs, content) => {
    const element = document.createElement(name);
    for (const [key, value] of Object.entries(attrs)) element.setAttribute(key, value);
    if (content) element.append(content);
    return element;
  };
  const all = (element) => {
    const style = getComputedStyle(element);
    const values = {};
    for (let i = 0; i < style.length; i++) {
      const name = style[i];
      values[name] = style.getPropertyValue(name);
    }
    return values;
  };
  const diff = (element, reference) => {
    const a = all(element), b = all(reference), out = {};
    for (const name of Object.keys(a).sort()) if (a[name] !== b[name]) out[name] = a[name];
    return out;
  };
  const hidden = document.createElement('div');
  hidden.hidden = true;
  document.body.append(hidden);
  const hiddenRef = make('x-ref', {}, 'x');
  const unshown = make('button', attributes, text);
  hidden.append(unshown, hiddenRef);
  const shown = make('button', attributes, text);
  const shownRef = make('x-ref', {}, 'x');
  const shownParent = document.createElement('div');
  document.body.prepend(shownParent);
  shownParent.append(shown, shownRef);
  const rect = shown.getBoundingClientRect();
  return JSON.stringify({
    reference: all(hiddenRef),
    computed: diff(unshown, hiddenRef),
    rendered: diff(shown, shownRef),
    box: {
      width: rect.width, height: rect.height,
      offsetWidth: shown.offsetWidth, offsetHeight: shown.offsetHeight,
    },
  });
})()
"""


def linux_chrome():
    """`capture_ua_sheet_oracle.LinuxChrome`: the same launch, viewport and checks."""
    spec = importlib.util.spec_from_file_location("capture_ua_sheet_oracle", SHEET_ORACLE)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.LinuxChrome, module.CHROMIUM_VERSION, (module.WIDTH, module.HEIGHT)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES / "chromium-linux.json")
    args = parser.parse_args()
    if os.name == "nt":
        raise SystemExit("Linux only")
    ids = [case[0] for case in CASES]
    if len(set(ids)) != len(ids):
        raise SystemExit("case ids repeat")
    if args.output.exists():
        raise SystemExit(f"{args.output} exists")
    LinuxChrome, version, viewport = linux_chrome()
    cases = {}
    reference = None
    with tempfile.TemporaryDirectory(prefix="div-ua-form-controls-pages-") as directory:
        with LinuxChrome(args.chrome) as chrome:
            for case_id, attributes, text in CASES:
                page = Path(directory) / f"{case_id}.html"
                page.write_text(PAGE, encoding="utf-8")
                chrome.load(page)
                result = json.loads(chrome.evaluate(SCRIPT % json.dumps([attributes, text])))
                if reference is None:
                    reference = result["reference"]
                if result["reference"] != reference:
                    raise SystemExit(f"{case_id}: x-ref differs between pages")
                cases[case_id] = {
                    "tag": "button",
                    "attributes": attributes,
                    "text": text,
                    "computed": result["computed"],
                    "rendered": result["rendered"],
                    "box": result["box"],
                }
    record = {
        "chromium": version,
        "platform": "linux",
        "viewport": list(viewport),
        "reference": reference,
        "cases": cases,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with open(args.output, "x", encoding="utf-8", newline="\n") as output:
        output.write(json.dumps(record, indent=1) + "\n")
    values = sum(len(case["computed"]) for case in cases.values())
    print(f"{len(cases)} cases, {len(reference)} longhands, "
          f"{values} computed values that differ from x-ref")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
