#!/usr/bin/env python3
"""Record what pinned Chromium 147 computes for everyday CSS values.

`tests/fidelity/fixtures/everyday-css-v1/cases.json` lists values for each
property, and whole declaration blocks. Every case is one element with a
`style` attribute in a `display: none` parent whose declarations are
`context`, so `getComputedStyle` reports computed values, not used ones.

For each value the script records whether Chromium accepts it, and the
longhands whose computed value differs from an element with an empty `style`
attribute. For a block it records the same for all its declarations.

`crates/divui/tests/everyday_css_oracle.rs` reads the result. Chromium is the
oracle only: none of its source is read.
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

FIXTURES = root_oracle.ROOT / "tests/fidelity/fixtures/everyday-css-v1"

SCRIPT = """
(() => {
  const input = %s;
  const parent = document.createElement('div');
  parent.setAttribute('style', input.context + '; display: none');
  document.body.append(parent);
  const element = document.createElement('div');
  parent.append(element);
  const names = Array.from(getComputedStyle(element));
  for (const property of Object.keys(input.properties)) {
    if (!names.includes(property) && property !== 'all') names.push(property);
  }
  const read = () => {
    const style = getComputedStyle(element);
    // A relative `url()` resolves against the page's temporary directory.
    const base = new URL('.', document.baseURI).href;
    return names.map((name) => style.getPropertyValue(name).split(base).join(''));
  };
  const defaults = read();
  // The longhands a declaration sets, and those whose value it changes.
  const changed = (text) => {
    element.setAttribute('style', text);
    const longhands = Array.from(element.style);
    if (longhands.length === 0) return null;
    const result = {};
    read().forEach((value, index) => {
      const name = names[index];
      if (value !== defaults[index]) result[name] = value;
    });
    return result;
  };
  const properties = {};
  for (const [name, values] of Object.entries(input.properties)) {
    properties[name] = values.map((value) => [value, changed(`${name}: ${value}`)]);
  }
  return JSON.stringify({
    properties,
    blocks: input.blocks.map((block) => [block, changed(block)]),
    defaults: Object.fromEntries(names.map((name, index) => [name, defaults[index]])),
  });
})()
"""


def layout(value: object) -> str:
    return json.dumps(value, ensure_ascii=False)


def write(record: dict, output) -> None:
    """JSON with one case on each line."""
    output.write("{\n")
    for key in ("chromium", "platform", "cases_sha256", "defaults"):
        output.write(f" {layout(key)}: {layout(record[key])},\n")
    output.write(' "properties": {\n')
    entries = []
    for name, rows in record["properties"].items():
        lines = ",\n".join(f"   {layout(row)}" for row in rows)
        entries.append(f"  {layout(name)}: [\n{lines}\n  ]")
    output.write(",\n".join(entries))
    output.write('\n },\n "blocks": [\n')
    output.write(",\n".join(f"  {layout(row)}" for row in record["blocks"]))
    output.write("\n ]\n}\n")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES / "chromium-linux.json")
    args = parser.parse_args()
    if os.name == "nt":
        raise SystemExit("Linux and macOS only")
    if args.output.exists():
        raise SystemExit(f"{args.output} exists")
    cases = (FIXTURES / "cases.json").read_bytes()
    with tempfile.TemporaryDirectory(prefix="div-everyday-css-oracle-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(root_oracle.PAGE, encoding="utf-8")
        with root_oracle.LinuxChrome(args.chrome) as chrome:
            # `light dark` follows the system, and a Mac can be in dark mode.
            chrome.client.command("Emulation.setEmulatedMedia", {
                "features": [{"name": "prefers-color-scheme", "value": "light"}]})
            chrome.load(page)
            result = json.loads(chrome.evaluate(SCRIPT % json.dumps(json.loads(cases))))
    record = {
        "chromium": root_oracle.CHROMIUM_VERSION,
        "platform": "macos" if sys.platform == "darwin" else "linux",
        "cases_sha256": hashlib.sha256(cases).hexdigest(),
        **result,
    }
    with open(args.output, "x", encoding="utf-8", newline="\n") as output:
        write(record, output)
    rows = sum(len(rows) for rows in record["properties"].values())
    print(f"{rows} values, {len(record['blocks'])} blocks")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
