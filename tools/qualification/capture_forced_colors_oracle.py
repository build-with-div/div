#!/usr/bin/env python3
"""Capture what pinned Chromium 147 computes while the user's own colours are in use.

`tests/fidelity/fixtures/forced-colors-v1/cases.json` has a page body and a list
of media queries. A node is a string (text) or `[tag, {attribute: value}, child, ...]`.
The tool emulates `forced-colors` and `prefers-color-scheme` through CDP
(`Emulation.setEmulatedMedia`), and records for each environment the system
colours, the queries that match, and the colours of every element with an ID.
The palette is the one Chromium emulates, not that of a Windows theme. The
whole capture runs twice and must match. `crates/divui/tests/forced_colors_oracle.rs`
compares Div with it.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "tests/fidelity/components/harness"))
from reference_harness import chromium_page, chromium_version  # noqa: E402

FIXTURES = ROOT / "tests/fidelity/fixtures/forced-colors-v1"
EXPECTED_VERSION = "147.0.7727.50"
PAGE = '<!doctype html><html lang="en"><meta charset="utf-8"><title>colors</title><body></body></html>\n'
ENVIRONMENTS = [
    {"name": name, "forced-colors": forced, "prefers-color-scheme": scheme}
    for name, forced, scheme in [
        ("own colours", "none", "light"),
        ("forced, light", "active", "light"),
        ("forced, dark", "active", "dark"),
    ]
]
COLORS = """ActiveText ButtonBorder ButtonFace ButtonText Canvas CanvasText Field FieldText GrayText
Highlight HighlightText LinkText Mark MarkText SelectedItem SelectedItemText VisitedText""".split()
PROPERTIES = """color background-color background-image border-top-color border-left-color outline-color
box-shadow text-shadow text-decoration-color -webkit-text-fill-color -webkit-text-stroke-color
column-rule-color caret-color accent-color fill stroke forced-color-adjust""".split()

READ = """(input) => {
  const SVG = 'http://www.w3.org/2000/svg';
  const make = (node, inSvg) => {
    if (typeof node === 'string') return document.createTextNode(node);
    const [tag, attributes, ...children] = node;
    const svg = inSvg || tag === 'svg';
    const element = svg ? document.createElementNS(SVG, tag) : document.createElement(tag);
    for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
    for (const child of children) element.appendChild(make(child, svg));
    return element;
  };
  document.body.replaceChildren(...input.body.map((node) => make(node, false)));
  const probe = document.createElement('i');
  probe.style.forcedColorAdjust = 'none';
  document.body.append(probe);
  const system = {};
  for (const name of input.colors) {
    probe.style.color = name;
    system[name] = getComputedStyle(probe).color;
  }
  probe.remove();
  const elements = {};
  for (const element of document.querySelectorAll('[id]')) {
    const style = getComputedStyle(element);
    elements[element.id] = Object.fromEntries(
      input.properties.map((name) => [name, style.getPropertyValue(name)]));
  }
  const matches = input.queries.filter((query) => matchMedia(query).matches);
  return {system, matches, elements};
}"""


def load(client, url: str) -> None:
    client.command("Page.navigate", {"url": url})
    for _ in range(400):
        ready = client.command(
            "Runtime.evaluate",
            {"expression": "document.readyState + ':' + document.title", "returnByValue": True},
        )
        if ready["result"].get("value") == "complete:colors":
            return
    raise SystemExit("the page did not load")


def capture(client, url: str, cases: dict) -> list[dict]:
    argument = json.dumps({**cases, "colors": COLORS, "properties": PROPERTIES})
    results = []
    for environment in ENVIRONMENTS:
        features = [
            {"name": name, "value": value} for name, value in environment.items() if name != "name"
        ]
        client.command("Emulation.setEmulatedMedia", {"features": features})
        load(client, url)
        result = client.command(
            "Runtime.evaluate", {"expression": f"({READ})({argument})", "returnByValue": True}
        )
        if "exceptionDetails" in result:
            raise SystemExit(f"page error: {result['exceptionDetails']}")
        results.append({**environment, **result["result"]["value"]})
    return results


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True, help="pinned Chrome for Testing")
    args = parser.parse_args()
    chrome = args.chrome.resolve()
    version = chromium_version(chrome)
    if version != EXPECTED_VERSION:
        raise SystemExit(f"expected Chromium {EXPECTED_VERSION}, found {version}")
    source = FIXTURES / "cases.json"
    cases = json.loads(source.read_text(encoding="utf-8"))
    with tempfile.TemporaryDirectory() as directory:
        page = Path(directory) / "page.html"
        page.write_text(PAGE, encoding="utf-8", newline="\n")
        with chromium_page(chrome) as client:
            first = capture(client, page.as_uri(), cases)
            second = capture(client, page.as_uri(), cases)
    if first != second:
        raise SystemExit("the two captures differ")
    document = {
        "chromium": version,
        "chromeSha256": hashlib.sha256(chrome.read_bytes()).hexdigest(),
        "casesSha256": hashlib.sha256(source.read_bytes()).hexdigest(),
        "environments": first,
    }
    output = FIXTURES / "chromium-linux.json"
    output.write_text(
        json.dumps(document, indent=1, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n"
    )
    print(f"{len(first)} environments, both captures identical, wrote {output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
