#!/usr/bin/env python3
"""Record what `display: contents` computes to on each element in pinned
Chromium 147.

`tests/fidelity/fixtures/display-contents-v1/cases.json` lists paths of
element names from the body down, `svg:` and `math:` before a name for its
namespace. The style is on the last element alone. For each path the record
holds the last element's computed `display` and how many boxes it has.

`crates/divui/tests/display_contents.rs` compares them. Chromium is the oracle
only: none of its source is read.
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

FIXTURE = root_oracle.ROOT / "tests/fidelity/fixtures/display-contents-v1"

SCRIPT = """
(() => {
  const spaces = {svg: 'http://www.w3.org/2000/svg', math: 'http://www.w3.org/1998/Math/MathML'};
  return %s.map((path) => {
    document.body.replaceChildren();
    let element = document.body;
    for (const name of path.split(' ')) {
      const [space, local] = name.includes(':') ? name.split(':') : [null, name];
      const child = document.createElementNS(spaces[space] ?? 'http://www.w3.org/1999/xhtml', local);
      element.append(child);
      element = child;
    }
    element.style.display = 'contents';
    return [path, getComputedStyle(element).display, element.getClientRects().length];
  });
})()
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE / "chromium-linux.json")
    args = parser.parse_args()
    if os.name == "nt":
        raise SystemExit("Linux only")
    cases = (FIXTURE / "cases.json").read_bytes()
    with tempfile.TemporaryDirectory(prefix="div-display-contents-oracle-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(root_oracle.PAGE, encoding="utf-8")
        with root_oracle.LinuxChrome(args.chrome) as chrome:
            chrome.load(page)
            rows = chrome.evaluate(SCRIPT % cases.decode("utf-8"))
    lines = ",\n".join(f"  {json.dumps(row)}" for row in rows)
    with open(args.output, "x", encoding="utf-8", newline="\n") as output:
        output.write(
            "{\n"
            f' "chromium": {json.dumps(root_oracle.CHROMIUM_VERSION)},\n'
            ' "platform": "linux",\n'
            f' "cases_sha256": "{hashlib.sha256(cases).hexdigest()}",\n'
            f' "computed": [\n{lines}\n ]\n}}\n'
        )
    print(f"{len(rows)} elements")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
