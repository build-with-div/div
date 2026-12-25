#!/usr/bin/env python3
"""Capture pinned Chromium 147's node tree after a list of mutations.

Sample-editor gap 24 asks Div to walk and edit an element's children as
nodes, text included. This oracle records what Chrome-for-Testing
147.0.7727.50 does for `insertBefore`, `replaceChild`, `removeChild`,
`moveBefore` and `Node.remove` on one page, `PAGE`: which exception each call
throws, the tree it leaves, and what happens to focus, scroll offsets, text
control selection, running animations and an open modal dialog.

A scenario starts from a fresh copy of the page. Each step is a list:

- `["insertBefore", parent, node, child or null]`, `["moveBefore", ...]`
  with the same operands, `["replaceChild", parent, node, child]`,
  `["removeChild", parent, child]` and `["remove", node]`;
- `["focus", element]` (without scrolling it into view), `["scroll", element, top]`,
  `["select", input, start, end]` and `["showModal", dialog]`;
- `["animate", element]`: a long `Element.animate` animation and a long CSS
  animation, both started, so that a later record can tell whether each is
  still the same running animation;
- `["frame"]`: two animation frames.

Nodes have the names `PAGE` gives them, and `document` names the document.
The page's scrollers turn scroll anchoring off, so only a mutation itself can
change an offset. After each step the capture records:

- `result`: `"ok"` or the exception's name;
- `events`: the `focus`, `blur`, `focusin`, `focusout` and `scroll` events
  since the last step, as `[type, target, relatedTarget]`;
- `nodes`: for each named node `[parentNode, previousSibling, nextSibling,
  firstChild, lastChild, childNodes]`, and `null` in place of the whole list
  when it equals the previous record's;
- `focusWithin`: the named elements that match `:focus-within`, in `PAGE`'s order;
- `active`, `scroll` (each scroller's `scrollTop`), `selection`, `modal`, and
  `animations`: per animated element, whether its script animation and its
  CSS animation are still the ones that `animate` started, and running.

`names` records `nodeType` and `nodeName` of one node per kind, and
`contains` a table of `Node.contains` over the fresh page.

The capture needs no input. Run it in a network namespace whose only
interface is loopback, which CDP needs: `unshare --user --map-root-user
--net`, then bring `lo` up. It runs twice, and both runs must match. The test
`crates/divui/tests/dom_nodes_oracle.rs` reads the JSON.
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
FIXTURE = ROOT / "tests/fidelity/fixtures/dom-nodes-v1/chromium-linux.json"

# The page's elements, in tree order: (name, tag, parent). A `None` parent
# leaves the element detached. Text nodes: (name, data, parent), appended in
# this list's order among the elements.
PAGE = [
    ("root", "div", "body"),
    ("t0", "zero", "root"),
    ("a", "div", "root"),
    ("ta", "in a", "a"),
    ("a1", "button", "a"),
    ("a2", "span", "a"),
    ("t1", "one", "root"),
    ("b", "div", "root"),
    ("b1", "div", "b"),
    ("t2", "two", "root"),
    ("c", "input", "root"),
    ("other", "div", "body"),
    ("o1", "button", "other"),
    ("hidden", "div", "body"),
    ("m", "dialog", "body"),
    ("m1", "button", "m"),
    ("d", "div", None),
    ("td", "in d", "d"),
    ("d1", "span", "d"),
    ("loose", "loose", None),
]
TEXT = ["t0", "ta", "t1", "t2", "td", "loose"]
SCROLLERS = ["root", "b"]
STYLE = """
body { margin: 0 }
#root { height: 40px; overflow: auto; overflow-anchor: none }
#b { height: 50px; overflow: auto; overflow-anchor: none }
#b1 { height: 500px }
#hidden { display: none }
@keyframes turn { from { rotate: 0deg } to { rotate: 90deg } }
"""

SCENARIOS = {
    # Placement, before elements and text, and at the end.
    "insert_before_element": [["insertBefore", "root", "loose", "a"]],
    "insert_before_text": [
        ["insertBefore", "root", "d1", "t1"],
        ["insertBefore", "root", "loose", "t0"],
        ["insertBefore", "a", "c", "ta"],
    ],
    "insert_at_end": [
        ["insertBefore", "root", "loose", None],
        ["insertBefore", "root", "t0", None],
        ["insertBefore", "root", "t0", None],
        ["insertBefore", "hidden", "a", None],
    ],
    "insert_before_itself": [
        ["insertBefore", "root", "t1", "t1"],
        ["insertBefore", "root", "c", "c"],
        ["insertBefore", "root", "a", "t1"],
    ],
    "insert_detached_tree": [
        ["insertBefore", "d", "loose", "d1"],
        ["insertBefore", "root", "d", "b"],
        ["insertBefore", "d", "root", None],
    ],
    # Pre-insertion validity.
    "insert_errors": [
        ["insertBefore", "a", "a", None],
        ["insertBefore", "a1", "root", None],
        ["insertBefore", "root", "loose", "a1"],
        ["insertBefore", "root", "loose", "loose"],
        ["insertBefore", "a", "root", "b"],
        ["insertBefore", "root", "loose", "root"],
        ["insertBefore", "root", "a", "ta"],
        ["insertBefore", "t0", "loose", None],
        ["insertBefore", "t0", "root", "a"],
    ],
    "replace": [
        ["replaceChild", "root", "loose", "a"],
        ["replaceChild", "root", "a", "loose"],
        ["replaceChild", "root", "t1", "a"],
        ["replaceChild", "root", "b", "t1"],
        ["replaceChild", "root", "t0", "c"],
        ["replaceChild", "root", "t0", "t0"],
        ["replaceChild", "other", "b", "o1"],
    ],
    "replace_errors": [
        ["replaceChild", "a", "root", "a1"],
        ["replaceChild", "a", "a", "a1"],
        ["replaceChild", "root", "loose", "a1"],
        ["replaceChild", "root", "loose", "loose"],
        ["replaceChild", "a", "root", "b"],
        ["replaceChild", "t0", "loose", "a"],
    ],
    "replace_with_descendant": [["replaceChild", "root", "a1", "a"]],
    # The document holds one element, so nothing can be inserted there.
    "document_errors": [
        ["insertBefore", "document", "loose", None],
        ["insertBefore", "document", "a", None],
        ["insertBefore", "document", "loose", "a"],
        ["replaceChild", "document", "loose", "a"],
        ["moveBefore", "document", "t0", None],
        ["moveBefore", "document", "a", None],
        ["moveBefore", "document", "a", "b"],
        ["moveBefore", "document", "loose", None],
    ],
    "remove": [
        ["removeChild", "root", "t1"],
        ["removeChild", "root", "a"],
        ["removeChild", "a", "a1"],
        ["removeChild", "root", "t1"],
        ["removeChild", "root", "ta"],
        ["removeChild", "t0", "a"],
        ["remove", "t0"],
        ["remove", "t0"],
        ["insertBefore", "root", "t1", "b"],
        ["insertBefore", "root", "a", "t1"],
    ],
    # moveBefore placement and pre-move validity.
    "move": [
        ["moveBefore", "root", "c", "t0"],
        ["moveBefore", "root", "t2", "a"],
        ["moveBefore", "root", "b", None],
        ["moveBefore", "root", "b", None],
        ["moveBefore", "root", "a", "a"],
        ["moveBefore", "root", "b", "b"],
        ["moveBefore", "a", "t1", "ta"],
        ["moveBefore", "other", "a", "o1"],
        ["moveBefore", "other", "o1", "a"],
    ],
    "move_detached": [
        ["moveBefore", "d", "d1", "td"],
        ["moveBefore", "d1", "td", None],
        ["moveBefore", "root", "loose", None],
        ["moveBefore", "root", "d", "a"],
        ["moveBefore", "d", "a", None],
        ["moveBefore", "d", "loose", "d1"],
    ],
    "move_errors": [
        ["moveBefore", "a", "a", None],
        ["moveBefore", "a1", "root", None],
        ["moveBefore", "root", "c", "a1"],
        ["moveBefore", "root", "c", "loose"],
        ["moveBefore", "a", "root", "b"],
        ["moveBefore", "root", "loose", "a1"],
        ["moveBefore", "root", "loose", "loose"],
    ],
    # Focus.
    "focus_insert_self": [["focus", "a1"], ["insertBefore", "a", "a1", "ta"], ["frame"]],
    "focus_insert_ancestor": [["focus", "a1"], ["insertBefore", "root", "a", None], ["frame"]],
    "focus_insert_same_place": [["focus", "a1"], ["insertBefore", "a", "a1", "a2"], ["frame"]],
    "focus_insert_before_itself": [["focus", "a1"], ["insertBefore", "a", "a1", "a1"], ["frame"]],
    "focus_insert_siblings": [
        ["focus", "a1"],
        ["insertBefore", "a", "loose", "a1"],
        ["insertBefore", "a", "a2", "a1"],
        ["insertBefore", "root", "c", "a"],
        ["insertBefore", "root", "t2", "a"],
        ["frame"],
    ],
    "focus_insert_error": [
        ["focus", "a1"],
        ["insertBefore", "a1", "a", None],
        ["insertBefore", "root", "a1", "o1"],
        ["replaceChild", "root", "a1", "o1"],
        ["moveBefore", "root", "a1", "o1"],
        ["removeChild", "root", "a1"],
        ["frame"],
    ],
    "focus_replace_with_itself": [["focus", "a1"], ["replaceChild", "a", "a1", "a1"], ["frame"]],
    "focus_replaced": [["focus", "a1"], ["replaceChild", "a", "loose", "a1"], ["frame"]],
    "focus_replaced_ancestor": [["focus", "a1"], ["replaceChild", "root", "loose", "a"], ["frame"]],
    "focus_replacing": [["focus", "a1"], ["replaceChild", "root", "a1", "t2"], ["frame"]],
    "focus_replaced_by_descendant": [
        ["focus", "a1"], ["replaceChild", "root", "a1", "a"], ["frame"],
    ],
    "focus_replace_other_with_ancestor": [
        ["focus", "a1"], ["replaceChild", "root", "a", "b"], ["frame"],
    ],
    "focus_removed": [
        ["focus", "a1"], ["removeChild", "a", "a1"], ["insertBefore", "a", "a1", None], ["frame"],
    ],
    "focus_removed_ancestor": [["focus", "a1"], ["removeChild", "root", "a"], ["frame"]],
    "focus_move_self": [
        ["focus", "a1"],
        ["moveBefore", "a", "a1", "ta"],
        ["frame"],
        ["moveBefore", "other", "a1", None],
        ["frame"],
        ["moveBefore", "root", "a1", "t1"],
        ["moveBefore", "root", "a1", "a1"],
        ["frame"],
    ],
    "focus_move_ancestor": [
        ["focus", "a1"],
        ["moveBefore", "root", "a", None],
        ["moveBefore", "other", "a", "o1"],
        ["frame"],
    ],
    # `:focus-within` changes above both parents, which are not in a scroller at the end.
    "focus_move_between_deep_parents": [
        ["insertBefore", "other", "d", None],
        ["focus", "a1"],
        ["moveBefore", "d", "a1", "d1"],
        ["frame"],
        ["moveBefore", "d1", "a1", None],
        ["frame"],
    ],
    "focus_move_into_hidden": [["focus", "a1"], ["moveBefore", "hidden", "a1", None], ["frame"]],
    # Scroll offsets of the node itself, of a descendant and of an ancestor.
    "scroll_insert_self": [
        ["scroll", "b", 60], ["frame"], ["insertBefore", "root", "b", "t0"], ["frame"],
    ],
    # The offset is reset before the frame that sends its `scroll` event.
    "scroll_insert_with_pending_event": [
        ["scroll", "b", 60], ["insertBefore", "root", "b", "t0"], ["frame"],
    ],
    "scroll_move_with_pending_event": [
        ["scroll", "b", 60], ["moveBefore", "root", "b", "t0"], ["frame"],
    ],
    "scroll_insert_ancestor": [
        ["scroll", "b", 60], ["scroll", "root", 20], ["frame"],
        ["insertBefore", "other", "root", None], ["frame"],
    ],
    "scroll_insert_sibling": [
        ["scroll", "b", 60], ["scroll", "root", 20], ["frame"],
        ["insertBefore", "root", "c", "t0"], ["insertBefore", "b", "loose", None], ["frame"],
    ],
    "scroll_replace_with_itself": [
        ["scroll", "b", 60], ["frame"], ["replaceChild", "root", "b", "b"], ["frame"],
    ],
    "scroll_removed_and_inserted": [
        ["scroll", "b", 60], ["frame"], ["removeChild", "root", "b"],
        ["insertBefore", "root", "b", None], ["frame"],
    ],
    "scroll_move_self": [
        ["scroll", "b", 60], ["frame"], ["moveBefore", "root", "b", "t0"], ["frame"],
        ["moveBefore", "other", "b", "o1"], ["frame"],
    ],
    "scroll_move_ancestor": [
        ["scroll", "b", 60], ["scroll", "root", 20], ["frame"],
        ["moveBefore", "other", "root", None], ["frame"],
    ],
    # Selection in a text control, with and without focus.
    "selection_insert": [
        ["focus", "c"], ["select", "c", 1, 3], ["insertBefore", "root", "c", "t0"], ["frame"],
    ],
    "selection_move": [
        ["focus", "c"], ["select", "c", 1, 3], ["moveBefore", "root", "c", "t0"], ["frame"],
    ],
    # Running animations.
    "animation_insert": [
        ["animate", "a"], ["insertBefore", "root", "a", None], ["frame"],
        ["insertBefore", "other", "a", None], ["frame"],
    ],
    "animation_removed_and_inserted": [
        ["animate", "a"], ["removeChild", "root", "a"], ["frame"],
        ["insertBefore", "root", "a", None], ["frame"],
    ],
    "animation_move": [
        ["animate", "a"], ["moveBefore", "root", "a", None], ["frame"],
        ["moveBefore", "other", "a", None], ["frame"],
    ],
    "animation_move_ancestor": [
        ["animate", "a1"], ["moveBefore", "other", "a", "o1"], ["frame"],
    ],
    # A modal dialog.
    "modal_insert": [["showModal", "m"], ["insertBefore", "other", "m", None], ["frame"]],
    "modal_move": [["showModal", "m"], ["moveBefore", "other", "m", None], ["frame"]],
    "modal_move_ancestor": [
        ["moveBefore", "other", "m", None], ["showModal", "m"],
        ["moveBefore", "root", "other", "a"], ["frame"],
    ],
}

SCRIPT = """
(async () => {
  const PAGE = @PAGE@, TEXT = new Set(@TEXT@), SCROLLERS = @SCROLLERS@;
  const SCENARIOS = @SCENARIOS@;
  const frames = () => new Promise(done =>
    requestAnimationFrame(() => requestAnimationFrame(done)));
  let nodes, animations, events;
  const nameOf = node => {
    if (!node) return null;
    if (node === document.body) return "body";
    for (const [name, value] of Object.entries(nodes)) if (value === node) return name;
    return node.nodeName;
  };
  const build = () => {
    document.body.replaceChildren();
    nodes = {}; animations = {}; events = [];
    for (const [name, value, parent] of PAGE) {
      let node;
      if (TEXT.has(name)) node = document.createTextNode(value);
      else { node = document.createElement(value); node.id = name; }
      if (value === "input") node.value = "abcdef";
      nodes[name] = node;
      if (parent) (parent === "body" ? document.body : nodes[parent]).appendChild(node);
    }
  };
  for (const type of ["focus", "blur", "focusin", "focusout", "scroll"]) {
    addEventListener(type, e => {
      if (e.target !== window) {
        events.push([type, nameOf(e.target), nameOf(e.relatedTarget ?? null)]);
      }
    }, {capture: true});
  }
  const tree = () => Object.fromEntries(Object.entries(nodes).map(([name, node]) => [name, [
    node.parentNode, node.previousSibling, node.nextSibling, node.firstChild, node.lastChild,
  ].map(nameOf).concat([Array.from(node.childNodes, nameOf)])]));
  const run = async step => {
    const [op, ...args] = step;
    const n = args.map(arg => typeof arg !== "string" ? arg
      : arg === "document" ? document : nodes[arg]);
    switch (op) {
      case "insertBefore": n[0].insertBefore(n[1], n[2]); break;
      case "moveBefore": n[0].moveBefore(n[1], n[2]); break;
      case "replaceChild": n[0].replaceChild(n[1], n[2]); break;
      case "removeChild": n[0].removeChild(n[1]); break;
      case "remove": n[0].remove(); break;
      case "focus": n[0].focus({preventScroll: true}); break;
      case "scroll": n[0].scrollTop = n[1]; break;
      case "select": n[0].setSelectionRange(n[1], n[2]); break;
      case "showModal": n[0].showModal(); break;
      case "frame": await frames(); break;
      case "animate": {
        const script = n[0].animate({opacity: [0.2, 0.8]}, {duration: 1e7});
        n[0].style.animation = "turn 10000s linear";
        const css = n[0].getAnimations().find(a => a instanceof CSSAnimation);
        await Promise.all([script.ready, css.ready]);
        animations[args[0]] = {script, css, start: [script.startTime, css.startTime]};
        break;
      }
      default: throw new Error("unknown step " + op);
    }
  };
  const animated = () => Object.fromEntries(Object.entries(animations).map(([name, a]) => {
    const current = nodes[name].getAnimations();
    const same = (animation, start) => current.includes(animation)
      && animation.playState === "running" && animation.startTime === start;
    return [name, {script: same(a.script, a.start[0]), css: same(a.css, a.start[1])}];
  }));
  const contains = () => {
    const all = Object.keys(nodes);
    return Object.fromEntries(all.map(outer =>
      [outer, all.filter(inner => nodes[outer].contains(nodes[inner]))]));
  };
  build();
  const out = {initial: tree(), contains: contains(), scenarios: {}};
  out.names = [
    ...["div", "SECTION", "input", "x-\\u00e9", "unknown"].map(tag =>
      [tag, document.createElement(tag)]),
    ["#text", document.createTextNode("text")],
  ].map(([made, node]) => [made, node.nodeType, node.nodeName]);
  for (const [scenario, steps] of Object.entries(SCENARIOS)) {
    if (document.activeElement) document.activeElement.blur();
    build();
    await frames();
    events.length = 0;
    let previous = JSON.stringify(tree());
    const records = [];
    for (const step of steps) {
      let result = "ok";
      try { await run(step); } catch (error) {
        if (!(error instanceof DOMException)) throw error;
        result = error.name;
      }
      const now = tree(), text = JSON.stringify(now);
      const record = {
        result, events: events.splice(0), nodes: text === previous ? null : now,
        active: nameOf(document.activeElement),
        focusWithin: Object.keys(nodes).filter(name =>
          !TEXT.has(name) && nodes[name].matches(":focus-within")),
        scroll: Object.fromEntries(SCROLLERS.map(s => [s, nodes[s].scrollTop])),
        selection: [nodes.c.selectionStart, nodes.c.selectionEnd],
        modal: [nodes.m.open, nodes.m.matches(":modal")],
        animations: animated(),
      };
      previous = text;
      records.push(record);
    }
    out.scenarios[scenario] = {steps, records};
  }
  return out;
})()
"""


def capture(chrome: Path, directory: Path) -> dict:
    page = directory / "nodes.html"
    page.write_text(f"<!DOCTYPE html><html><head><style>{STYLE}</style></head>"
                    "<body></body></html>", encoding="utf-8")
    script = (SCRIPT.replace("@PAGE@", json.dumps(PAGE)).replace("@TEXT@", json.dumps(TEXT))
              .replace("@SCROLLERS@", json.dumps(SCROLLERS))
              .replace("@SCENARIOS@", json.dumps(SCENARIOS)))
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(page)
        # Focus events need a focused page, which a headless window is not.
        browser.client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
        return browser.evaluate(script, await_promise=True)


def dump(document: dict) -> str:
    """One line per step and per record, so a changed record shows as one line."""
    def line(value) -> str:
        return json.dumps(value, ensure_ascii=False, separators=(",", ":"))

    out = ["{"]
    for key, value in document.items():
        if key == "scenarios":
            continue
        out.append(f' "{key}": {line(value)},')
    out.append(' "scenarios": {')
    scenarios = []
    for name, scenario in document["scenarios"].items():
        steps = [f'   [{line(step)},\n    {line(record)}]'
                 for step, record in zip(scenario["steps"], scenario["records"], strict=True)]
        scenarios.append(f'  "{name}": [\n' + ",\n".join(steps) + "\n  ]")
    out.append(",\n".join(scenarios))
    out.append(" }\n}\n")
    return "\n".join(out)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-dom-nodes-") as directory:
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
        "text": TEXT,
        "names": first["names"],
        "contains": first["contains"],
        "initial": first["initial"],
        "scenarios": first["scenarios"],
    }
    text = dump(document)
    if json.loads(text)["initial"] != first["initial"]:
        raise RuntimeError("the written JSON does not read back")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
