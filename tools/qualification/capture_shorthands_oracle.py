#!/usr/bin/env python3
"""Record how pinned Chromium 147 expands the everyday CSS shorthands.

`tests/fidelity/fixtures/shorthands-v1/cases.json` lists, for each shorthand,
the values to try and the `base` declarations that come before it, which give
its longhands other values first. It also lists whole declaration blocks,
where the order of the declarations decides.

Every case is one element with a `style` attribute, inside a `display: none`
parent whose declarations are `context`. Without a box, `getComputedStyle`
reports computed values, not used ones. For each shorthand the script records
the longhands Chromium expands it to, and for each value whether Chromium
accepts the declaration and what the longhands compute to. For a block it
records the longhands whose computed value differs from `defaults`, those of
an element with an empty `style` attribute.

The native test `crates/divui/tests/shorthands_oracle.rs` reads the result.
Chromium is the oracle only: none of its source is read. The script runs the
pinned Linux Chromium (pass it with --chrome) the way
`capture_document_root_oracle.py` does.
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

FIXTURES = root_oracle.ROOT / "tests/fidelity/fixtures/shorthands-v1"

SCRIPT = """
(() => {
  const input = %s;
  const parent = document.createElement('div');
  parent.setAttribute('style', input.context + '; display: none');
  document.body.append(parent);
  const element = document.createElement('div');
  parent.append(element);
  const compute = (text, names) => {
    element.setAttribute('style', text);
    const style = getComputedStyle(element);
    return names.map((name) => style.getPropertyValue(name));
  };
  const longhands = (text) => {
    element.setAttribute('style', text);
    return Array.from(element.style);
  };
  const shorthands = {};
  const all = [];
  for (const [name, {base, values}] of Object.entries(input.shorthands)) {
    const names = longhands(`${name}: initial`);
    for (const longhand of names) if (!all.includes(longhand)) all.push(longhand);
    shorthands[name] = {
      longhands: names,
      base: compute(base, names),
      rows: values.map((value) => [
        value,
        longhands(`${name}: ${value}`).length > 0,
        compute(`${base}; ${name}: ${value}`, names),
      ]),
    };
  }
  all.sort();
  const defaults = compute('', all);
  const blocks = input.blocks.map((block) => {
    const computed = compute(block, all);
    const changed = {};
    all.forEach((name, index) => {
      if (computed[index] !== defaults[index]) changed[name] = computed[index];
    });
    return [block, changed];
  });
  return JSON.stringify({
    shorthands,
    defaults: Object.fromEntries(all.map((name, index) => [name, defaults[index]])),
    blocks,
  });
})()
"""


def layout(value: object) -> str:
    return json.dumps(value, ensure_ascii=False)


def write(record: dict, output) -> None:
    """JSON with one case on each line."""
    output.write("{\n")
    for key in ("chromium", "platform", "cases_sha256"):
        output.write(f" {layout(key)}: {layout(record[key])},\n")
    output.write(' "shorthands": {\n')
    names = list(record["shorthands"])
    for name in names:
        entry = record["shorthands"][name]
        output.write(f"  {layout(name)}: {{\n")
        output.write(f'   "longhands": {layout(entry["longhands"])},\n')
        output.write(f'   "base": {layout(entry["base"])},\n   "rows": [\n')
        output.write(",\n".join(f"    {layout(row)}" for row in entry["rows"]))
        output.write("\n   ]\n  }" + (",\n" if name != names[-1] else "\n"))
    output.write(" },\n")
    output.write(f' "defaults": {json.dumps(record["defaults"], ensure_ascii=False, indent=2)},\n')
    output.write(' "blocks": [\n')
    output.write(",\n".join(f"  {layout(row)}" for row in record["blocks"]))
    output.write("\n ]\n}\n")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES / "chromium-linux.json")
    args = parser.parse_args()
    if os.name == "nt":
        raise SystemExit("Linux only")
    if args.output.exists():
        raise SystemExit(f"{args.output} exists")
    cases = (FIXTURES / "cases.json").read_bytes()
    with tempfile.TemporaryDirectory(prefix="div-shorthands-oracle-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(root_oracle.PAGE, encoding="utf-8")
        with root_oracle.LinuxChrome(args.chrome) as chrome:
            chrome.load(page)
            result = json.loads(chrome.evaluate(SCRIPT % json.dumps(json.loads(cases))))
    record = {
        "chromium": root_oracle.CHROMIUM_VERSION,
        "platform": "linux",
        "cases_sha256": hashlib.sha256(cases).hexdigest(),
        **result,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with open(args.output, "x", encoding="utf-8", newline="\n") as output:
        write(record, output)
    rows = sum(len(entry["rows"]) for entry in record["shorthands"].values())
    print(f"{rows} values, {len(record['blocks'])} blocks")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
