#!/usr/bin/env python3
"""Record how pinned Chromium 147 styles, sizes and hits inline SVG.

`tests/fidelity/fixtures/inline-svg-v1/cases.json` lists what is asked:

- `values`: an element, a property and a value, set as an attribute, in the
  `style` attribute and in a rule. The element's parent sets the properties that
  inherit (`inherited`), so a value that is dropped shows as the inherited
  one. The computed values are recorded.
- `properties`: read on an element with nothing set, on a child of an element
  that sets them all, and on an HTML element.
- `boxes`: every outer `svg` of `svgs` in every container, as its rectangle in
  the container. A container that is a list of styles is that many boxes in
  each other, the outermost first.
- `rects`: `getBoundingClientRect` of the elements with an id, in the `svg`'s
  own rectangle.
- `hits`: `elementFromPoint` at points in the `svg`'s own rectangle.
- `transitions`: a linear transition of 1 s, read a quarter and three quarters
  of the way, or `null` when none starts.

The native test `crates/divui/tests/inline_svg_oracle.rs` reads the result.
`--fixtures inline-svg-sizes-v1` records `boxes` alone, for more containers.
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

FIXTURES = root_oracle.ROOT / "tests/fidelity/fixtures"

# What a folder doesn't ask for.
NOTHING = {
    "page": "", "context": "", "inherited": "", "properties": [], "values": [], "containers": {},
    "svgs": {}, "rects": [], "hits": [], "transitions": [],
}

SCRIPT = """
(() => {
  const input = %s;
  const SVG = 'http://www.w3.org/2000/svg';
  document.documentElement.setAttribute('style', input.page);
  document.body.style.margin = '0';
  const host = document.createElement('div');
  document.body.append(host);
  const svg = (name, parent, style) => {
    const element = document.createElementNS(SVG, name);
    if (style) element.setAttribute('style', style);
    parent.append(element);
    return element;
  };
  const reset = (style) => {
    host.textContent = '';
    host.setAttribute('style', style || '');
  };
  const read = (element, names) => {
    const style = getComputedStyle(element);
    return names.map((name) => style.getPropertyValue(name));
  };
  const rectangle = (element, origin) => {
    const [a, b] = [element.getBoundingClientRect(), origin.getBoundingClientRect()];
    return [a.x - b.x, a.y - b.y, a.width, a.height];
  };

  reset(input.context);
  let root = svg('svg', host, 'width: 200px; height: 100px');
  let group = svg('g', root, input.inherited);
  const html = document.createElement('div');
  host.append(html);
  const properties = {
    initial: read(svg('path', root), input.properties),
    inherited: read(svg('path', group), input.properties),
    html: read(html, input.properties),
  };

  const sheet = document.createElement('style');
  document.head.append(sheet);
  const values = input.values.map(([name, property, value]) => {
    const parent = svg('g', root, input.inherited);
    const ways = ['attribute', 'style', 'rule'].map((way) => {
      const element = svg(name, parent);
      if (way === 'attribute') element.setAttribute(property, value);
      if (way === 'style') element.setAttribute('style', `${property}: ${value}`);
      if (way === 'rule') sheet.textContent = `.rule { ${property}: ${value} }`;
      if (way === 'rule') element.setAttribute('class', 'rule');
      return read(element, [property])[0];
    });
    parent.remove();
    return [name, property, value, ...ways];
  });

  const boxes = {};
  for (const [container, style] of Object.entries(input.containers)) {
    boxes[container] = {};
    for (const [name, markup] of Object.entries(input.svgs)) {
      const [outer, ...nested] = [].concat(style);
      reset(outer);
      let inside = host;
      for (const each of nested) {
        const box = document.createElement('div');
        box.setAttribute('style', each);
        inside.append(box);
        inside = box;
      }
      inside.innerHTML = markup;
      boxes[container][name] = [
        ...rectangle(inside.firstChild, host), host.getBoundingClientRect().height];
    }
  }

  reset('width: 300px');
  const rects = input.rects.map((markup) => {
    host.innerHTML = markup;
    return Object.fromEntries(Array.from(host.querySelectorAll('[id]'),
      (element) => [element.id, rectangle(element, host.firstChild)]));
  });
  const hits = input.hits.map(([markup, points]) => {
    host.innerHTML = markup;
    host.firstChild.style.display = 'block';
    const origin = host.firstChild.getBoundingClientRect();
    return points.map(([x, y]) => {
      const hit = document.elementFromPoint(origin.x + x, origin.y + y);
      return hit && hit.closest('svg') ? hit.id || hit.localName : null;
    });
  });

  reset(input.context);
  root = svg('svg', host, 'width: 200px; height: 100px');
  const transitions = input.transitions.map(([name, property, from, to]) => {
    const element = svg(name, root, `${property}: ${from}`);
    getComputedStyle(element).getPropertyValue(property);
    element.style.transition = `${property} 1s linear`;
    getComputedStyle(element).getPropertyValue(property);
    element.style.setProperty(property, to);
    const [animation] = element.getAnimations();
    if (!animation) return null;
    animation.pause();
    return [250, 750].map((time) => {
      animation.currentTime = time;
      return read(element, [property])[0];
    });
  });
  return JSON.stringify({mode: document.compatMode, properties, values, boxes, rects, hits, transitions});
})()
"""


def layout(value: object) -> str:
    return json.dumps(value, ensure_ascii=False)


def write(record: dict, output) -> None:
    """JSON with one case on each line."""
    output.write("{\n")
    for key in ("chromium", "platform", "cases_sha256", "mode"):
        output.write(f" {layout(key)}: {layout(record[key])},\n")
    for key in ("properties",):
        rows = ",\n".join(f"  {layout(k)}: {layout(v)}" for k, v in record[key].items())
        output.write(f" {layout(key)}: {{\n{rows}\n }},\n")
    boxes = []
    for container, svgs in record["boxes"].items():
        rows = ",\n".join(f"   {layout(k)}: {layout(v)}" for k, v in svgs.items())
        boxes.append(f"  {layout(container)}: {{\n{rows}\n  }}")
    output.write(' "boxes": {\n' + ",\n".join(boxes) + "\n },\n")
    lists = ("values", "rects", "hits", "transitions")
    for key in lists:
        rows = ",\n".join(f"  {layout(row)}" for row in record[key])
        output.write(f" {layout(key)}: [\n{rows}\n ]" + (",\n" if key != lists[-1] else "\n"))
    output.write("}\n")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--fixtures", default="inline-svg-v1", help="the folder with the cases")
    parser.add_argument("--output", type=Path, help="default: that folder's record")
    args = parser.parse_args()
    if os.name == "nt":
        raise SystemExit("Linux only")
    output = args.output or FIXTURES / args.fixtures / "chromium-linux.json"
    if output.exists():
        raise SystemExit(f"{output} exists")
    cases = (FIXTURES / args.fixtures / "cases.json").read_bytes()
    asked = {**NOTHING, **json.loads(cases)}
    with tempfile.TemporaryDirectory(prefix="div-inline-svg-oracle-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(root_oracle.PAGE, encoding="utf-8")
        with root_oracle.LinuxChrome(args.chrome) as chrome:
            chrome.load(page)
            result = json.loads(chrome.evaluate(SCRIPT % json.dumps(asked)))
    record = {
        "chromium": root_oracle.CHROMIUM_VERSION,
        "platform": "linux",
        "cases_sha256": hashlib.sha256(cases).hexdigest(),
        **result,
    }
    with open(output, "x", encoding="utf-8", newline="\n") as file:
        write(record, file)
    boxes = sum(len(svgs) for svgs in record["boxes"].values())
    print(f"{len(record['values'])} values, {boxes} boxes, {len(record['hits'])} hit cases")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
