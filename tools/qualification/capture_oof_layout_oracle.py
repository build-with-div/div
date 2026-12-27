#!/usr/bin/env python3
"""Record where pinned Chromium 147 places out-of-flow boxes.

`tests/fidelity/fixtures/oof-layout-v1/cases.json` holds one element tree per
case: modal dialogs inside containers that would otherwise be their containing
block, percentage heights inside content-sized absolutely positioned boxes,
and content-sized scrollers. The script builds each tree in an empty `body`,
opens every `dialog` with `showModal()`, and records the border boxes of the
elements that carry a `measure` name.

`crates/divui/tests/oof_layout_oracle.rs` replays the cases. Chromium is the
oracle only: none of its source is read.

Linux only: run it with the pinned Linux Chrome, without a network.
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

FIXTURES = root_oracle.ROOT / "tests/fidelity/fixtures/oof-layout-v1"
SCRIPT = """
(() => {
  const build = (node) => {
    if (typeof node === 'string') return document.createTextNode(node);
    const element = document.createElement(node.tag);
    element.setAttribute('style', node.style);
    if (node.measure) element.dataset.measure = node.measure;
    for (const child of node.children ?? []) element.append(build(child));
    return element;
  };
  return JSON.stringify(%s.map((entry) => {
    document.body.replaceChildren(...entry.tree.map(build));
    document.querySelectorAll('dialog').forEach((dialog) => dialog.showModal());
    const boxes = {};
    for (const element of document.querySelectorAll('[data-measure]')) {
      const {x, y, width, height} = element.getBoundingClientRect();
      boxes[element.dataset.measure] = [x, y, width, height];
    }
    return [entry.name, boxes];
  }));
})()
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES / "chromium-linux.json")
    args = parser.parse_args()
    if os.name == "nt":
        raise SystemExit("Linux only")
    if args.output.exists():
        raise SystemExit(f"{args.output} exists")
    raw = (FIXTURES / "cases.json").read_bytes()
    cases = json.loads(raw)
    with tempfile.TemporaryDirectory(prefix="div-oof-layout-oracle-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(
            "<!DOCTYPE html><html><head><style>body { margin: 0 }</style></head>"
            "<body></body></html>",
            encoding="utf-8",
        )
        if cases["viewport"] != [root_oracle.WIDTH, root_oracle.HEIGHT]:
            raise SystemExit("the cases need another viewport")
        with root_oracle.LinuxChrome(args.chrome) as browser:
            browser.load(page)
            measured = json.loads(browser.evaluate(SCRIPT % json.dumps(cases["cases"])))
    header = {
        "chromium": root_oracle.CHROMIUM_VERSION,
        "platform": "linux",
        "cases_sha256": hashlib.sha256(raw).hexdigest(),
    }
    text = json.dumps(header, indent=1)[:-2] + ',\n "cases": {\n'
    text += ",\n".join(f"  {json.dumps(name)}: {json.dumps(boxes)}" for name, boxes in measured)
    text += "\n }\n}\n"
    args.output.write_text(text, encoding="utf-8", newline="\n")
    print(f"{len(measured)} cases")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
