#!/usr/bin/env python3
"""Capture the accessibility tree that pinned Chromium 147 computes for small pages.

A case file is JSON: `{"cases": {name: {"body": [node, ...], "focus": id}}}`. A
node is a string (text) or `[tag, {attribute: value}, child, ...]`; `focus`
is optional, and so are the attributes `data-focused`, for an element without
an ID, and `data-show-modal`, for a dialog to open. The tool builds each body with `document.createElement`, reads
CDP's `Accessibility.getFullAXTree` and writes one tree per case. It is
Chromium's computed tree, not what a screen reader receives from the
operating system. The whole capture runs twice and must match.

The recorded tree leaves out the nodes Chromium ignores, `InlineTextBox`
nodes, and `generic` nodes with no name, description or property; their
children take their place. The tests `crates/divui/tests/accessibility_tree_oracle.rs`
and `crates/div-components/tests/accessibility_tree.rs` compare Div with it.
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

FIXTURES = ROOT / "tests/fidelity/fixtures/accessibility-tree-v1"
EXPECTED_VERSION = "147.0.7727.50"
PAGE = '<!doctype html><html lang="en"><meta charset="utf-8"><title>tree</title><body></body></html>\n'

BUILD = """(body, focus) => {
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
  document.body.replaceChildren(...body.map((node) => make(node, false)));
  for (const dialog of document.querySelectorAll('[data-show-modal]')) dialog.showModal();
  const target = focus ? document.getElementById(focus) : document.querySelector('[data-focused]');
  if (target) target.focus();
}"""


def evaluate(client, expression: str, **options) -> dict:
    result = client.command(
        "Runtime.evaluate", {"expression": expression, "awaitPromise": True, **options}
    )
    if "exceptionDetails" in result:
        raise SystemExit(f"page error: {result['exceptionDetails']}")
    return result["result"]


def element_ids(client) -> dict[int, str]:
    """The `id` attribute of each element, by its backend node number."""
    found: dict[int, str] = {}
    stack = [client.command("DOM.getDocument", {"depth": -1})["root"]]
    while stack:
        node = stack.pop()
        attributes = node.get("attributes", [])
        for name, value in zip(attributes[::2], attributes[1::2]):
            if name == "id":
                found[node["backendNodeId"]] = value
        stack.extend(node.get("children", []))
    return found


def value_of(field: dict | None):
    return (field or {}).get("value")


def reduce_tree(nodes: list[dict], ids: dict[int, str], url: str) -> list[dict]:
    by_id = {node["nodeId"]: node for node in nodes}
    root = next(node for node in nodes if "parentId" not in node)

    def children(node: dict) -> list[dict]:
        found: list[dict] = []
        for child in node.get("childIds", []):
            if child in by_id:
                found.extend(reduce(by_id[child]))
        return found

    def reduce(node: dict) -> list[dict]:
        role = value_of(node.get("role"))
        if role == "InlineTextBox":
            return []
        name = value_of(node.get("name")) or ""
        description = value_of(node.get("description")) or ""
        plain = role == "generic" and not (name or description or node.get("properties"))
        if node.get("ignored") or plain:
            return children(node)
        record: dict = {"role": role}
        element = ids.get(node.get("backendDOMNodeId"))
        if element is not None:
            record["id"] = element
        record["name"] = name
        if description:
            record["description"] = description
        if value_of(node.get("value")) not in (None, ""):
            record["value"] = node["value"]["value"]
        properties = {}
        for item in node.get("properties", []):
            related = item["value"].get("relatedNodes")
            if related is not None:
                properties[item["name"]] = [
                    ids.get(other.get("backendDOMNodeId"), "?") for other in related
                ]
            else:
                value = value_of(item["value"])
                if isinstance(value, str):
                    value = value.replace(url, "PAGE")
                properties[item["name"]] = value
        if properties:
            record["properties"] = dict(sorted(properties.items()))
        inner = children(node)
        if inner:
            record["children"] = inner
        return [record]

    return reduce(root)[0].get("children", [])


def capture(client, url: str, cases: dict) -> dict:
    results = {}
    for name, case in cases.items():
        client.command("Page.navigate", {"url": url})
        for _ in range(400):
            ready = evaluate(client, "document.readyState + ':' + document.title", returnByValue=True)
            if ready.get("value") == "complete:tree":
                break
        else:
            raise SystemExit(f"{name}: the page did not load")
        body, focus = json.dumps(case["body"]), json.dumps(case.get("focus"))
        evaluate(client, f"({BUILD})({body}, {focus})")
        evaluate(client, "new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
        ids = element_ids(client)
        nodes = client.command("Accessibility.getFullAXTree", {})["nodes"]
        results[name] = reduce_tree(nodes, ids, url)
    return results


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True, help="pinned Chrome for Testing")
    parser.add_argument("--set", choices=["pages", "components"], required=True)
    args = parser.parse_args()
    chrome = args.chrome.resolve()
    version = chromium_version(chrome)
    if version != EXPECTED_VERSION:
        raise SystemExit(f"expected Chromium {EXPECTED_VERSION}, found {version}")
    source = FIXTURES / f"{args.set}-cases.json"
    cases = json.loads(source.read_text(encoding="utf-8"))["cases"]
    with tempfile.TemporaryDirectory() as directory:
        page = Path(directory) / "page.html"
        page.write_text(PAGE, encoding="utf-8", newline="\n")
        with chromium_page(chrome) as client:
            client.command(
                "Emulation.setDeviceMetricsOverride",
                {"width": 800, "height": 600, "deviceScaleFactor": 1, "mobile": False},
            )
            client.command("DOM.enable", {})
            client.command("Accessibility.enable", {})
            first = capture(client, page.as_uri(), cases)
            second = capture(client, page.as_uri(), cases)
    if first != second:
        differing = [name for name in first if first[name] != second[name]]
        raise SystemExit(f"the two captures differ in {differing}")
    document = {
        "chromium": version,
        "chromeSha256": hashlib.sha256(chrome.read_bytes()).hexdigest(),
        "casesSha256": hashlib.sha256(source.read_bytes()).hexdigest(),
        "trees": first,
    }
    output = FIXTURES / f"{args.set}-chromium-linux-x11.json"
    text = json.dumps(document, indent=1, ensure_ascii=False)
    output.write_text(text + "\n", encoding="utf-8", newline="\n")
    print(f"{len(first)} cases, both captures identical, wrote {output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
