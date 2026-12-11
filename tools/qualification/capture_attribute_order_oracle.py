#!/usr/bin/env python3
"""Capture pinned Chromium 147's attribute order: `getAttributeNames()` and
`attributes` after a sequence of attribute writes and removals.

Sample-editor gap 23 asks Div for an element's attributes in their order. The
DOM Standard keeps an element's attribute list in insertion order: changing
an attribute's value keeps its place, and removing and adding it again puts
it at the end. HTML elements in HTML documents lowercase the ASCII letters of
a name given to `setAttribute`, `getAttribute` and `removeAttribute`. This
oracle records what Chrome-for-Testing 147.0.7727.50 does on `div` elements,
so Div's order comes from that definition and observed behavior, not from
any engine's source. It needs no layout and no input.

Run it in a network namespace whose only interface is loopback, which CDP
needs, as the outer user: `unshare --user --map-root-user --net`, bring `lo`
up, then a nested `unshare --user --map-user=<uid> --map-group=<gid>`; an
outside connect must fail.

Each scenario is a list of steps on a fresh `div` in the document. A step is
`["set", name, value]`, `["remove", name]` or `["parse", markup]` (the
`div`'s attributes come from the HTML parser, in source order). After each
step the capture records `[names, pairs]`: `getAttributeNames()`, and the
`attributes` list as `[name, value]` pairs. Each capture runs twice and must
match. The test `crates/divui/tests/attribute_order_oracle.rs` reads the
JSON.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

# `python -I` leaves the script's directory off the path; the CDP browser
# comes from the offset-metrics capture.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/attribute-order-v1/chromium-linux.json"

SCENARIOS = {
    "append": [["set", "a", "1"], ["set", "b", "2"], ["set", "c", "3"]],
    "replace_keeps_place": [
        ["set", "a", "1"], ["set", "b", "2"], ["set", "c", "3"],
        ["set", "b", "changed"], ["set", "a", "1"],
    ],
    "remove_and_add_goes_last": [
        ["set", "a", "1"], ["set", "b", "2"], ["set", "c", "3"],
        ["remove", "a"], ["set", "a", "again"], ["remove", "missing"],
    ],
    "ascii_case": [
        ["set", "DATA-X", "1"], ["set", "id", "box"], ["set", "data-x", "2"],
        ["set", "Data-Y", "3"], ["remove", "DATA-X"], ["set", "ÄB", "4"],
        ["set", "äb", "5"],
    ],
    "id_class_style": [
        ["set", "style", "color: red"], ["set", "id", "first"],
        ["set", "class", "x y"], ["set", "style", "color: blue"],
        ["remove", "ID"], ["set", "id", "second"],
    ],
    "empty_values": [["set", "hidden", ""], ["set", "title", ""], ["set", "hidden", ""]],
    "parsed": [
        ["parse", '<div zeta="1" alpha="2" Mid="3"></div>'], ["set", "alpha", "two"],
        ["set", "beta", "4"], ["remove", "zeta"],
    ],
}

SCRIPT = """
((scenarios) => {
  const snapshot = e => [e.getAttributeNames(),
                         Array.from(e.attributes, a => [a.name, a.value])];
  const out = {};
  for (const [name, steps] of Object.entries(scenarios)) {
    let e = document.createElement("div");
    document.body.appendChild(e);
    const records = [];
    for (const step of steps) {
      if (step[0] === "set") e.setAttribute(step[1], step[2]);
      else if (step[0] === "remove") e.removeAttribute(step[1]);
      else if (step[0] === "parse") {
        const holder = document.createElement("div");
        holder.innerHTML = step[1];
        const parsed = holder.firstElementChild;
        e.replaceWith(parsed);
        e = parsed;
      } else throw new Error("unknown step " + step[0]);
      records.push(snapshot(e));
    }
    e.remove();
    out[name] = records;
  }
  return out;
})(SCENARIOS)
"""


def capture(chrome: Path, directory: Path) -> dict:
    page = directory / "attributes.html"
    page.write_text("<!DOCTYPE html><html><head></head><body></body></html>", encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(page)
        return browser.evaluate(SCRIPT.replace("SCENARIOS", json.dumps(SCENARIOS)))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-attribute-order-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP, no input, no layout, no network",
        "record": "per step: [getAttributeNames(), attributes as [name, value] pairs]",
        "scenarios": {name: {"steps": SCENARIOS[name], "records": first[name]}
                      for name in SCENARIOS},
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
