#!/usr/bin/env python3
"""Capture what pinned Chromium 147 computes while the user's own colours are in use.

`tests/fidelity/fixtures/forced-colors-v1/cases.json` has a page body, a style
sheet and a list of media queries. A node is a string (text) or `[tag, {attribute: value}, child, ...]`.
The tool emulates `forced-colors` and `prefers-color-scheme` through CDP
(`Emulation.setEmulatedMedia`), and records for each environment the system
colours, the queries that match, and the colours of every element with an ID.
The palette is the one Chromium emulates, not that of a Windows theme. It also
paints each of `pictures` alone in a cell and records how many pixels have which
colour. `texts` are painted the same way in a large bold font, and only the
colours of many pixels are recorded. An element whose ID starts with `focus` has
the keyboard's focus in its picture, and one whose ID starts with `select` has its
text selected. The whole capture runs twice and must match.
`crates/divui/tests/forced_colors_oracle.rs` compares Div with it.
"""

from __future__ import annotations

import argparse
import base64
from collections import Counter
import hashlib
import io
import json
from pathlib import Path
import sys
import tempfile

from PIL import Image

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
  const sheet = document.createElement('style');
  sheet.textContent = input.style;
  document.head.append(sheet);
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

CELL = (200, 120)
# Fewer pixels than this in a cell with text may be the edges of its glyphs.
SOLID = 150
FONT = "font: bold 60px Arial; line-height: 80px"
PAINT = """(input) => {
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
  const style = document.createElement('style');
  style.textContent = input.style;
  document.head.append(style);
  document.body.replaceChildren(...input.pictures.map((node, index) => {
    const cell = document.createElement('div');
    cell.style = `position: absolute; left: 0; top: ${index * input.cell[1]}px;`
      + `width: ${input.cell[0]}px; height: ${input.cell[1]}px; overflow: hidden; ${input.font}`;
    cell.append(make(node, false));
    return cell;
  }));
}"""
FOCUS = "document.getElementById(%s).focus({focusVisible: true})"
SELECT = "getSelection().selectAllChildren(document.getElementById(%s))"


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
    read = {"queries": cases["queries"], "body": cases["body"], "style": cases["style"]}
    argument = json.dumps({**read, "colors": COLORS, "properties": PROPERTIES})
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
        results.append(
            {
                **environment,
                **result["result"]["value"],
                "pictures": {
                    name: printed(colors, 1)
                    for name, colors in paint(client, url, cases["pictures"], cases["style"], "").items()
                },
                "texts": {
                    name: list(printed(colors, SOLID))
                    for name, colors in paint(client, url, cases["texts"], cases["style"], FONT).items()
                },
            }
        )
    return results


def evaluate(client, expression: str) -> dict:
    result = client.command("Runtime.evaluate", {"expression": expression, "returnByValue": True})
    if "exceptionDetails" in result:
        raise SystemExit(f"page error: {result['exceptionDetails']}")
    return result["result"].get("value")


def marked(node) -> str | None:
    """The ID in a picture that says what is done to it before it is painted."""
    if isinstance(node, str):
        return None
    if node[1].get("id", "").startswith(("focus", "select")):
        return node[1]["id"]
    return next(filter(None, map(marked, node[2:])), None)


def paint(client, url: str, pictures: dict, style: str, font: str) -> dict[str, Counter]:
    """How many pixels of each picture's cell have which colour."""
    load(client, url)
    width, height = CELL
    argument = {"pictures": list(pictures.values()), "cell": CELL, "style": style, "font": font}
    screen = {"width": 400, "height": height * len(pictures), "deviceScaleFactor": 1, "mobile": False}
    client.command("Emulation.setDeviceMetricsOverride", screen)
    client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
    evaluate(client, f"({PAINT})({json.dumps(argument)})")
    counts = {}
    for index, (name, node) in enumerate(pictures.items()):
        name_of_mark = marked(node)
        if name_of_mark:
            script = FOCUS if name_of_mark.startswith("focus") else SELECT
            evaluate(client, script % json.dumps(name_of_mark))
        if name_of_mark or index == 0:
            png = client.command("Page.captureScreenshot", {"format": "png"})["data"]
            image = Image.open(io.BytesIO(base64.b64decode(png))).convert("RGB")
        cell = image.crop((0, index * height, width, (index + 1) * height))
        data = cell.tobytes()
        counts[name] = Counter(zip(data[::3], data[1::3], data[2::3]))
    client.command("Emulation.clearDeviceMetricsOverride")
    return counts


def printed(colors: Counter, least: int) -> dict[str, int]:
    """The colours of at least so many pixels, the most frequent ones first."""
    return {
        "rgb({}, {}, {})".format(*color): count
        for color, count in sorted(colors.items(), key=lambda item: (-item[1], item[0]))
        if count >= least
    }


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
