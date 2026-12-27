#!/usr/bin/env python3
"""Record where pinned Chromium 147 puts the boxes of everyday CSS.

`tests/fidelity/fixtures/everyday-css-boxes-v1/cases.json` names small trees of
`[tag, attributes, children or text]` elements, an author sheet for each and
points: `zoom`, 3D scenes, `transform-box`, clips, `field-sizing` and generated
boxes. For each element, in document order, the record holds its bounding
client rectangle, its offset and client sizes, and for each point the number of
the element that is hit (-1 for the page).

`crates/divui/tests/everyday_css_boxes.rs` measures the same trees. With
`--fixtures table-columns-v1` the cases are tables, for
`crates/divui/tests/table_columns_oracle.rs`. Chromium is the oracle only: none
of its source is read.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_document_root_oracle as root_oracle  # noqa: E402

FIXTURES = root_oracle.ROOT / "tests/fidelity/fixtures"

SCRIPT = """
(async () => {
  const {sheet, tree, points} = %s;
  const style = document.createElement('style');
  style.textContent = sheet;
  document.head.replaceChildren(style);
  document.body.style.margin = '0';
  document.body.replaceChildren();
  const all = [];
  const build = (parent, [tag, attributes, content]) => {
    const element = document.createElement(tag);
    all.push(element);
    for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
    if (typeof content === 'string') element.textContent = content;
    else for (const child of content) build(element, child);
    parent.append(element);
  };
  for (const child of tree) build(document.body, child);
  await new Promise((done) => requestAnimationFrame(done));
  return {
    boxes: all.map((element) => {
      const {x, y, width, height} = element.getBoundingClientRect();
      return {
        rect: [x, y, width, height],
        offset: [element.offsetWidth, element.offsetHeight],
        client: [element.clientWidth, element.clientHeight],
      };
    }),
    hits: points.map(([x, y]) => all.indexOf(document.elementFromPoint(x, y))),
  };
})()
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--fixtures", default="everyday-css-boxes-v1", help="the folder with the cases")
    parser.add_argument("--output", type=Path, help="default: that folder")
    args = parser.parse_args()
    if os.name == "nt":
        raise SystemExit("Linux only")
    fixtures = FIXTURES / args.fixtures
    args.output = args.output or fixtures
    args.output.mkdir(parents=True, exist_ok=True)
    cases = (fixtures / "cases.json").read_bytes()
    results = {}
    with tempfile.TemporaryDirectory(prefix="div-everyday-boxes-oracle-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(root_oracle.PAGE, encoding="utf-8")
        with root_oracle.LinuxChrome(args.chrome) as chrome:
            chrome.load(page)
            size = chrome.evaluate("[innerWidth, innerHeight]")
            for name, case in json.loads(cases).items():
                results[name] = chrome.evaluate(SCRIPT % json.dumps(case), await_promise=True)
    rows = ",\n".join(f"  {json.dumps(name)}: {json.dumps(row)}" for name, row in results.items())
    with open(args.output / "chromium-linux.json", "x", encoding="utf-8", newline="\n") as output:
        output.write(
            "{\n"
            f' "chromium": {json.dumps(root_oracle.CHROMIUM_VERSION)},\n'
            ' "platform": "linux",\n'
            f' "viewport": {json.dumps(size)},\n'
            f' "cases_sha256": "{hashlib.sha256(cases).hexdigest()}",\n'
            f' "results": {{\n{rows}\n }}\n}}\n'
        )
    print(f"{len(results)} cases")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
