#!/usr/bin/env python3
"""Capture what pinned Chromium 147 does with rows that sit in their list.

A `For`, `Show` or `ErrorBoundary` puts its content straight into the parent
and marks its place with an empty text node behind it. This oracle records
what that costs and keeps on a page:

- `selectors`: which rows and lists match structural selectors, for lists of
  zero to four rows with empty text nodes at the start, at the end or between
  the rows;
- `layout`: the boxes of a list and its rows for several kinds of container,
  without empty text nodes and with one after each row, as
  `[x, y, width, height]`;
- `selection`: the document's selection, the focus, a text control's
  selection and a scroller's offset while rows move (`moveBefore`), are
  inserted, removed or change their text.

A selection scenario starts from a fresh copy of `PAGE`. Its steps:

- `["select", anchor, offset, focus, offset]`: `Selection.setBaseAndExtent`;
- `["move", parent, node, child or null]`: `moveBefore`;
- `["insert", parent, node, child or null]`: `insertBefore`;
- `["remove", node]`, `["data", text, value]`, `["focus", element]`,
  `["control", input, start, end]`, `["scroll", element, top]`;
- `["frame"]`: two animation frames.

After each step the capture records the children of the list, the ends of the
selection as `[node, offset]`, its type and its text, the focused element,
the input's selection and the scroller's offset. `frame` steps also record
how many `selectionchange` events the document saw since the last frame.

The capture needs no input. Run it in a network namespace whose only
interface is loopback, which CDP needs: `unshare --user --map-root-user
--net`, then bring `lo` up. It runs twice, and both runs must match. The test
`crates/divui/tests/list_rows_oracle.rs` reads the JSON.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import sys
import tempfile

# `python -I` leaves the script's directory off the path; the CDP browser
# comes from the offset-metrics capture.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/list-rows-v1/chromium-linux.json"

SELECTORS = [
    "ul > li", "li:first-child", "li:last-child", "li:only-child", "li:nth-child(odd)",
    "li:nth-last-child(2)", "li + li", "li ~ li", "li:first-of-type", "ul:empty",
]
# A list's children: "li" is a row and "" an empty text node.
SHAPES = [
    [], [""], ["", ""], ["li"], ["li", ""], ["", "li"], ["li", "li", "li", "li"],
    ["li", "li", "li", "li", ""], ["", "li", "", "li", "", "li", "", "li", ""],
]

ROW = "width: 40px; height: 20px"
# name: (container tag, its style, row tag, the row's style)
LAYOUTS = {
    "block": ("ul", "margin: 0; padding: 0; width: 200px", "li", ROW),
    "flex_gap": ("div", "display: flex; gap: 10px; width: 300px", "div", ROW),
    "flex_column_gap": ("div", "display: flex; flex-direction: column; gap: 6px; width: 300px",
                        "div", ROW),
    "flex_space_between": ("div", "display: flex; justify-content: space-between; width: 300px",
                           "div", ROW),
    "flex_pre": ("div", "display: flex; gap: 10px; white-space: pre; width: 300px", "div", ROW),
    "inline_flex": ("div", "display: inline-flex; gap: 10px; vertical-align: top", "div", ROW),
    "grid_gap": ("div", "display: grid; grid-template-columns: 50px 50px; gap: 5px; width: 300px",
                 "div", ROW),
    "block_pre": ("div", "white-space: pre; width: 200px", "div", ROW),
    "block_pre_wrap": ("div", "white-space: pre-wrap; width: 200px", "div", ROW),
    "inline_block": ("div", "width: 300px; line-height: 20px; font-size: 0", "div",
                     f"display: inline-block; vertical-align: top; {ROW}"),
    "table_rows": ("table", "border-spacing: 2px; border-collapse: separate", "tr", "height: 20px"),
    "contents": ("div", "display: contents", "div", ROW),
    "empty_block": ("div", "width: 200px", None, None),
    "empty_pre": ("div", "width: 200px; white-space: pre", None, None),
    "empty_inline_block": ("div", "display: inline-block; vertical-align: top", None, None),
}

# (name, tag or None for text, parent, text)
PAGE = [
    ("before", "p", "body", None), ("tb", None, "before", "before"),
    ("list", "ul", "body", None),
    ("r0", "li", "list", None), ("t0", None, "r0", "zero "), ("s0", "span", "r0", None),
    ("ts", None, "s0", "inner"),
    ("r1", "li", "list", None), ("t1", None, "r1", "one"), ("i1", "input", "r1", None),
    ("r2", "li", "list", None), ("t2", None, "r2", "two"), ("scroller", "div", "r2", None),
    ("tall", "div", "scroller", None),
    ("r3", "li", "list", None), ("t3", None, "r3", "three"),
    ("end", None, "list", ""),
    ("after", "p", "body", None), ("ta", None, "after", "after"),
    ("new", "li", None, None), ("tn", None, "new", "new"),
]
STYLE = """
#scroller { height: 20px; width: 80px; overflow: auto; overflow-anchor: none }
#tall { height: 300px }
"""
F = ["frame"]
SCENARIOS = {
    "in_a_moved_row": [["select", "t1", 1, "t1", 3], F, ["move", "list", "r1", "r0"], F,
                       ["move", "list", "r1", "end"], F],
    "caret_in_a_moved_row": [["select", "t1", 2, "t1", 2], F, ["move", "list", "r1", "end"], F],
    "row_moves_out_of_a_range": [["select", "t0", 1, "t2", 2], F, ["move", "list", "r1", "end"], F],
    "row_moves_into_a_range": [["select", "t0", 1, "t1", 2], F, ["move", "list", "r3", "r1"], F],
    "anchor_row_moves": [["select", "t1", 1, "t3", 2], F, ["move", "list", "r1", "end"], F],
    "focus_row_moves": [["select", "t1", 1, "t2", 2], F, ["move", "list", "r2", "r0"], F],
    "backward_focus_row_moves": [["select", "t2", 2, "t0", 1], F, ["move", "list", "r0", "end"], F],
    "row_moves_to_its_own_place": [["select", "t1", 1, "t1", 3], F, ["move", "list", "r1", "r2"], F],
    "child_moves_in_its_row": [["select", "ts", 1, "ts", 4], F, ["move", "r0", "s0", "t0"], F],
    "offsets_of_the_list": [["select", "list", 1, "list", 3], F, ["move", "list", "r3", "r0"], F,
                            ["move", "list", "r0", "end"], F, ["insert", "list", "new", "r3"], F,
                            ["insert", "list", "new", "end"], F, ["remove", "r1"], F],
    "offsets_of_a_row": [["select", "r1", 0, "r1", 2], F, ["move", "list", "r1", "r0"], F],
    "inserted_again": [["select", "t1", 1, "t1", 3], F, ["insert", "list", "r1", "r0"], F],
    "row_with_the_range_goes": [["select", "t1", 1, "t1", 3], F, ["remove", "r1"], F],
    "row_with_the_anchor_goes": [["select", "t1", 1, "t3", 2], F, ["remove", "r1"], F],
    "row_with_the_focus_goes": [["select", "t0", 1, "t2", 2], F, ["remove", "r2"], F],
    "row_between_goes": [["select", "t0", 1, "t2", 2], F, ["remove", "r1"], F],
    "row_before_goes": [["select", "t1", 1, "t2", 2], F, ["remove", "r0"], F],
    "row_comes_into_a_range": [["select", "t0", 1, "t2", 2], F, ["insert", "list", "new", "r1"], F],
    "text_goes": [["select", "t1", 1, "t1", 3], F, ["remove", "t1"], F],
    "text_changes": [["select", "t1", 1, "t1", 3], F, ["data", "t1", "one more"], F],
    "text_changes_around_the_anchor": [["select", "t1", 2, "t3", 2], F, ["data", "t1", "x"], F],
    "text_beside_changes": [["select", "t1", 1, "t1", 3], F, ["data", "t2", "x"], F],
    "all_rows_go": [["select", "t1", 1, "t2", 2], F, ["remove", "r0"], ["remove", "r1"],
                    ["remove", "r2"], ["remove", "r3"], F],
    "control_in_a_moved_row": [["focus", "i1"], ["control", "i1", 1, 3], F,
                               ["move", "list", "r1", "r0"], F, ["move", "list", "r0", "r1"], F],
    "scroller_in_a_moved_row": [["scroll", "scroller", 60], F, ["move", "list", "r2", "r0"], F,
                                ["move", "list", "r0", "r2"], F],
}

SCRIPT = """
(async () => {
  const frames = () => new Promise(done =>
    requestAnimationFrame(() => requestAnimationFrame(done)));
  const out = {selectors: [], layout: {}, selection: {}};
  document.body.style.margin = "0";
  for (const shape of @SHAPES@) {
    const list = document.createElement("ul");
    list.append(...shape.map(kind => kind ? document.createElement(kind) : ""));
    // `append` may drop nothing: check that the empty nodes are there.
    if (list.childNodes.length !== shape.length) throw new Error("lost a child");
    document.body.replaceChildren(list);
    const matches = {};
    for (const selector of @SELECTORS@) {
      matches[selector] = selector.startsWith("ul:") ? list.matches(selector)
        : Array.from(list.children, row => row.matches(selector));
    }
    out.selectors.push({children: shape, matches});
  }
  for (const [name, [tag, style, rowTag, rowStyle]] of Object.entries(@LAYOUTS@)) {
    const measure = markers => {
      const outer = document.createElement("div");
      outer.style.cssText = "position: relative; width: 400px; line-height: 20px";
      const list = document.createElement(tag);
      list.style.cssText = style;
      let parent = list;
      if (tag === "table") {
        parent = document.createElement("tbody");
        list.append(parent);
      }
      outer.append(list);
      if (markers) parent.append("");
      const rows = [];
      for (let index = 0; rowTag && index < 3; index++) {
        const row = document.createElement(rowTag);
        row.style.cssText = rowStyle;
        if (rowTag === "tr") {
          for (let cell = 0; cell < 2; cell++) {
            const td = document.createElement("td");
            td.style.cssText = "width: 30px; padding: 0";
            row.append(td);
            if (markers) row.append("");
          }
        }
        parent.append(row);
        rows.push(row);
        if (markers) parent.append("");
      }
      document.body.replaceChildren(outer);
      return [outer, list, ...rows].map(node => {
        const {x, y, width, height} = node.getBoundingClientRect();
        return [x, y, width, height];
      });
    };
    out.layout[name] = {plain: measure(false), marked: measure(true)};
  }

  let nodes, changes = 0;
  document.addEventListener("selectionchange", event => {
    if (event.target === document) changes += 1;
  });
  const nameOf = node => {
    if (!node) return null;
    if (node === document.body) return "body";
    return Object.keys(nodes).find(name => nodes[name] === node) ?? node.nodeName;
  };
  const build = () => {
    document.body.replaceChildren();
    nodes = {};
    for (const [name, tag, parent, text] of @PAGE@) {
      const node = tag ? document.createElement(tag) : document.createTextNode(text);
      if (tag) node.id = name;
      if (tag === "input") node.value = "abcdef";
      nodes[name] = node;
      if (parent) (parent === "body" ? document.body : nodes[parent]).appendChild(node);
    }
  };
  const run = async step => {
    const [op, ...args] = step;
    const n = args.map(arg => typeof arg === "string" ? nodes[arg] : arg);
    switch (op) {
      case "select": getSelection().setBaseAndExtent(...n); break;
      case "move": n[0].moveBefore(n[1], n[2]); break;
      case "insert": n[0].insertBefore(n[1], n[2]); break;
      case "remove": n[0].remove(); break;
      case "data": n[0].data = args[1]; break;
      case "focus": n[0].focus({preventScroll: true}); break;
      case "control": n[0].setSelectionRange(n[1], n[2]); break;
      case "scroll": n[0].scrollTop = n[1]; break;
      case "frame": await frames(); break;
      default: throw new Error("unknown step " + op);
    }
  };
  for (const [scenario, steps] of Object.entries(@SCENARIOS@)) {
    document.activeElement?.blur();
    getSelection().removeAllRanges();
    build();
    await frames();
    changes = 0;
    const records = [];
    for (const step of steps) {
      await run(step);
      const selection = getSelection();
      const record = {
        list: Array.from(nodes.list.childNodes, nameOf),
        anchor: [nameOf(selection.anchorNode), selection.anchorOffset],
        focus: [nameOf(selection.focusNode), selection.focusOffset],
        type: selection.type, text: selection.toString(),
        active: nameOf(document.activeElement),
        control: [nodes.i1.selectionStart, nodes.i1.selectionEnd],
        scroll: nodes.scroller.scrollTop,
      };
      if (step[0] === "frame") { record.changes = changes; changes = 0; }
      records.push(record);
    }
    out.selection[scenario] = {steps, records};
  }
  return out;
})()
"""


def capture(chrome: Path, directory: Path) -> dict:
    page = directory / "rows.html"
    page.write_text(f"<!DOCTYPE html><html><head><style>{STYLE}</style></head>"
                    "<body></body></html>", encoding="utf-8")
    script = SCRIPT
    for name, value in [("SHAPES", SHAPES), ("SELECTORS", SELECTORS), ("LAYOUTS", LAYOUTS),
                        ("PAGE", PAGE), ("SCENARIOS", SCENARIOS)]:
        script = script.replace(f"@{name}@", json.dumps(value))
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(page)
        # Focus needs a focused page, which a headless window is not.
        browser.client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
        return browser.evaluate(script, await_promise=True)


def dump(document: dict) -> str:
    """One line per case and per record, so a changed record shows as one line."""
    def line(value) -> str:
        return json.dumps(value, ensure_ascii=False, separators=(",", ":"))

    out = ["{"]
    for key in ("chromium", "chrome_sha256", "platform", "method", "page", "style"):
        out.append(f' "{key}": {line(document[key])},')
    out.append(' "selectors": [\n' + ",\n".join(
        f"  {line(case)}" for case in document["selectors"]) + "\n ],")
    out.append(' "layout": {\n' + ",\n".join(
        f'  "{name}": {line(case)}' for name, case in document["layout"].items()) + "\n },")
    scenarios = []
    for name, scenario in document["selection"].items():
        steps = [f"   [{line(step)},\n    {line(record)}]"
                 for step, record in zip(scenario["steps"], scenario["records"], strict=True)]
        scenarios.append(f'  "{name}": [\n' + ",\n".join(steps) + "\n  ]")
    out.append(' "selection": {\n' + ",\n".join(scenarios) + "\n }\n}\n")
    return "\n".join(out)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-list-rows-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "chrome_sha256": hashlib.sha256(args.chrome.read_bytes()).hexdigest(),
        "platform": "linux",
        "method": "headless CDP with focus emulation, no input, no network",
        "page": PAGE,
        "style": STYLE,
        "selectors": first["selectors"],
        "layout": {name: {"container": list(LAYOUTS[name]), **boxes}
                   for name, boxes in first["layout"].items()},
        "selection": first["selection"],
    }
    text = dump(document)
    if json.loads(text)["selectors"] != first["selectors"]:
        raise RuntimeError("the written JSON does not read back")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
