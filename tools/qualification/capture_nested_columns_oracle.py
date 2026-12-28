#!/usr/bin/env python3
"""Capture how pinned Chromium 147 breaks boxes over columns inside columns.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_nested_columns_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300
and 1x, through the browser of the offset-metrics capture. There is no input
and no text. The boxes of a case are put into a container at 0,0 that is as
wide as `width` says and 300 px high, and `rects` has the `getClientRects()`
of each box in document order, as [x, y, width, height] in px.

Cases:

- `columns-*`: columns that are 0, 0.5, 1 or a few px high, or have no room
  left after a spanner, boxes that cannot break in them, borders and padding
  higher than the column, spanners inside, and columns in columns in them;
- `rows-*`: two levels of columns that go on in the next column around them,
  with a flex box or a spanner inside, and with `row-gap`;
- `clone-*`: borders and padding repeated in each piece
  (`box-decoration-break: clone`) that leave less than 1 px of the column, on
  blocks, tables, flex boxes, grids and columns;
- `auto-*`: columns without a given height (`column-fill: auto`);
- `table-*`: a table whose only limit is `max-height`. In Div it was as high
  as the limit, up to 33,554,432 px in columns;
- `basis-*`: columns whose `height`, `min-height` or `max-height` is a
  percentage, with and without a height to take it of, or whose `max-height`
  is less than their `height`. In Div they were 1 px high without a base;
- `place-*`: boxes that were left out of all pieces in Div, or in more than
  one, and nested columns with a box that avoids breaks;
- `empty-*`: columns that are balanced around nothing. Div did not end one;
- `layout-*`: the boxes of two tests of `sp13r_multicol_tests.rs` in
  `div-layout`, which name these cases. The line there has `font-size: 0`
  here, so that the rect of its `br` does not depend on the fonts;
- `image-*`: columns on an `img` without a picture. With an alternative text it
  is not a replaced element, and takes neither the columns nor a size. Each
  word has a line, in any font. A box of a case can have attributes as fourth;
- `spanner-*`: a nested container that goes on in the next column because
  nothing fits below its spanner, with edges, sizes and limits of its own;
- `random-*`: pages of the random test in `column_work_tests.rs`, with their
  text left out. Chromium does not finish some others of them.

The capture runs twice and the two runs must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/nested-columns-v1/chromium-linux.json"

PAGE = """<!doctype html><meta charset=utf-8><style>html, body { margin: 0 }</style><body><script>
const build = (parent, [tag, style, children, attributes]) => {
  const e = document.createElement(tag);
  e.setAttribute('style', style);
  for (const [name, value] of Object.entries(attributes || {})) e.setAttribute(name, value);
  parent.append(e);
  for (const child of children) build(e, child);
};
window.measure = async (width, boxes) => {
  const root = document.createElement('div');
  root.style = `position:absolute;left:0;top:0;height:300px;display:flow-root;width:${width}px`;
  document.body.append(root);
  for (const box of boxes) build(root, box);
  // An image has failed and shows its text some time after it was made.
  if (root.querySelector('img')) {
    const settled = image => image.complete || new Promise(done => image.onerror = image.onload = done);
    await Promise.all(Array.from(root.querySelectorAll('img'), settled));
    await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
  }
  const rect = r => [r.x, r.y, r.width, r.height];
  const out = Array.from(root.querySelectorAll('*'), e => Array.from(e.getClientRects(), rect));
  root.remove();
  return out;
};
</script>"""


def box(style: str, *children: list) -> list:
    return ["div", style, list(children)]


def columns(style: str, *children: list) -> list:
    return box("width:100px;columns:1;column-gap:10px;column-fill:auto;" + style, *children)


def table(style: str, *heights: str) -> list:
    rows = [["tr", "", [["td", "padding:0", [box(f"height:{height}")]]]] for height in heights]
    return ["table", "border-spacing:0;border:0;" + style, rows]


OVER = "padding:15px 0;box-decoration-break:clone;"
UNDER = "padding:4.8px 0;box-decoration-break:clone;"
AUTO = "column-fill:auto;column-count:3;column-gap:16px"
EDGES = "padding:11.5px 0;box-decoration-break:clone;"
FULL_TABLE = "display:table;width:100%;max-height:100%"

COLUMNS = {
    "height-0": columns("height:0", box("height:50px")),
    "height-half": columns("height:0.5px", box("height:5px")),
    "height-1": columns("height:1px", box("height:50px")),
    "height-0-two-boxes": columns("height:0", box("height:5px"), box("height:5px")),
    "height-0-balance": columns("height:0;column-fill:balance", box("height:50px")),
    "max-height-0": columns("max-height:0", box("height:50px")),
    "full-spanner": columns("height:40px", box("column-span:all;height:40px"), box("height:50px")),
    "full-spanner-more": columns("height:40px", box("column-span:all;height:45px"),
                                 box("height:50px"), box("height:5px")),
    "full-spanner-nested": columns("height:40px", box("column-span:all;height:40px"),
                                   columns("", box("height:50px"))),
    "height-0-nested": columns("height:0", columns("", box("height:50px"))),
    "height-0-nested-20": columns("height:0", columns("height:20px", box("height:50px"))),
    "height-1-nested-20": columns("height:1px", columns("height:20px", box("height:50px"))),
    "height-1-nested-max-20": columns("height:1px", columns("max-height:20px", box("height:50px"))),
    "height-3-nested-20": columns("height:3px", columns("height:20px", box("height:50px"))),
    "nested-2": columns("height:10px", columns("columns:2", box("height:50px"))),
    "nested-2-balance": columns("height:10px", columns("columns:2;column-fill:balance", box("height:50px"))),
    "unbreakable": columns("height:10px", box("height:25px;overflow:hidden;contain:size"), box("height:5px")),
    "unbreakable-nested": columns("height:10px", columns("", box("height:25px;contain:size"), box("height:5px"))),
    "unbreakable-height-0": columns("height:0", box("height:25px;contain:size"), box("height:5px")),
    "padding": columns("height:10px", box("padding:15px 0", box("height:5px"))),
    "padding-nested": columns("height:10px", columns("padding:15px 0", box("height:5px"))),
    "spanner-nested": columns("height:10px", columns("", box("height:5px"), box("column-span:all;height:25px"),
                                                     box("height:15px"))),
    "three-levels": columns("height:13px", columns(
        "columns:3;column-fill:balance", columns("", box("height:45px"), box("height:200px")),
        columns("columns:2;height:40px;column-fill:balance", box("height:13px")))),
}


def in_rows(height: int, inner: str, *children: list) -> list:
    """Two levels of columns in columns that are `height` px high: a row in each."""
    return columns(f"height:{height}px", box("column-count:2;column-gap:16px;" + inner, *children))


ROWS = {
    f"{name}-{height}": in_rows(height, "", box("column-count:3;column-gap:16px", box("height:60px"), last))
    for height in (2, 10)
    for name, last in [
        ("block", box("height:4px")), ("flex", box("display:flex;height:4px")),
        ("spanner", box("column-span:all;height:4px"))]
} | {
    "gap": in_rows(10, "row-gap:7px", box("height:50px")),
    "gap-nested": in_rows(10, "row-gap:7px", box("column-count:3;column-gap:4px;row-gap:3px", box("height:150px"))),
}
CLONE = {
    "over": columns("height:10px", box(OVER, box("height:15px"))),
    "over-own-height": columns("height:10px", box(OVER + "height:15px")),
    "over-two-children": columns("height:10px", box(OVER, box("height:5px"), box("height:4px"))),
    "over-avoid-child": columns("height:10px", box(OVER, box("height:8px;break-inside:avoid"), box("height:4px"))),
    "over-unbreakable-child": columns("height:10px", box(OVER, box("height:8px;contain:size"), box("height:4px"))),
    "over-table": columns("height:10px", table(OVER, "5px", "4px")),
    "over-table-border": columns("height:10px", table("border:15px solid;box-decoration-break:clone", "5px", "4px")),
    "over-flex": columns("height:10px", box(OVER + "display:flex", box("height:5px;width:9px"))),
    "over-grid": columns("height:10px", box(OVER + "display:grid", box("height:5px;width:9px"))),
    "over-second": columns("height:10px", box("height:3px"), box(OVER, box("height:5px"))),
    "over-start-only": columns("height:10px", box("padding-top:15px;box-decoration-break:clone", box("height:5px"))),
    "over-columns": columns("height:10px", columns(OVER, box("height:5px"))),
    "over-balance": columns("height:10px;column-fill:balance;columns:2", box(OVER, box("height:5px"))),
    "over-auto-balance": columns("column-fill:balance;columns:2", box(OVER, box("height:5px"))),
    "under": columns("height:10px", box(UNDER, box("height:5px"))),
    "under-table": columns("height:10px", table(UNDER, "5px")),
    "under-flex": columns("height:10px", box(UNDER + "display:flex", box("height:5px;width:9px"))),
    "under-second": columns("height:10px", box("height:0.3px"), box(UNDER, box("height:5px"))),
    "many": columns("height:13px", box("height:7px"), box(EDGES + "height:200px")),
}
AUTO_CASES = {
    "clone": box(AUTO, box(EDGES, box("height:130px")), box("height:7px")),
    "slice": box(AUTO, box("padding:11.5px 0", box("height:130px")), box("height:7px")),
    "grid": box(AUTO, box("", box("display:grid", box("height:130px"))), box("height:7px")),
    "nested": box(AUTO, box("column-count:1", box("height:130px")), box("height:7px")),
    "nested-13": box(AUTO, box("column-count:1", box("height:13px;column-count:1;column-fill:auto",
                                                     box("height:50px")))),
}
TABLES = {
    "block-full": box("", box(FULL_TABLE, box("height:20px"))),
    "block-50px": box("", box("display:table;width:100%;max-height:50px", box("height:20px"))),
    "block-10px": box("", box("display:table;width:100%;max-height:10px", box("height:20px"))),
    "flex-full": box("display:flex", box(FULL_TABLE, box("height:20px"))),
    "grid-full": box("display:grid", box(FULL_TABLE, box("height:20px"))),
    "grid-half": box("display:grid", box("display:table;width:100%;max-height:50%", box("height:20px"))),
    "grid-start": box("display:grid;align-items:start", box(FULL_TABLE, box("height:20px"))),
    "grid-second": box("display:grid;position:absolute", box("height:18px"), box(FULL_TABLE, box("height:20px"))),
    "grid-100px": box("display:grid;grid-template-rows:100px",
                      box("display:table;width:100%;max-height:50%", box("height:20px"))),
    "columns": columns("height:10px", box("display:grid", box(FULL_TABLE, box("height:20px")))),
}
RANDOM = {
    "random-20173": [
        ["span", "display:block", []],
        ["div", "column-fill:auto;break-after:avoid-column;max-height:130px;column-count:3", [
         ["div", "column-count:2", [
          ["div", "height:200px", []],
          ["div", "height:60px;column-count:1", [
           ["div", "height:45px", []]]]]],
         ["div", "height:60px;column-count:3", [
          ["div", "column-fill:auto;column-span:all;height:60px;column-count:1", [
           ["div", "column-span:all", []],
           ["div", "height:45px;max-height:95px", []],
           ["div", "height:18px;column-gap:5%", []]]],
          ["div", "break-after:avoid-column;row-gap:11.5px;column-count:3", [
           ["div", "height:18px;padding-top:5%;padding-bottom:5%", []],
           ["div", "height:200px", [
            ["div", "clear:both", [
             ["div", "direction:rtl;column-fill:auto;column-count:3", []]]]]]]]]]]]],
    "random-30300": [
        ["span", "display:block", []],
        ["div", "column-fill:auto;column-count:3", [
         ["div", "box-decoration-break:clone;padding-top:11.5px;padding-bottom:11.5px;column-count:1", [
          ["div", "display:grid", [
           ["div", "height:130px;column-count:2", [
            ["div", "height:7px", []],
            ["div", "height:200px", []],
            ["div", "height:200px", []]]]]],
          ["div", "column-fill:auto;height:13px;column-count:1", [
           ["div", "height:7px", []],
           ["div", "box-decoration-break:clone;height:200px;padding-top:5%;padding-bottom:5%", []],
           ["div", "height:200px", []],
           ["div", "height:45px", []]]]]],
         ["div", "height:7px", []]]]],
    "random-9031": [
        ["span", "display:block", []],
        ["div", "column-fill:auto;max-height:13px;column-count:2", [
         ["div", "display:flex;height:40px", [
          ["div", "height:40px;column-count:1", [
           ["div", "height:18px;orphans:3", []],
           ["div", "height:18px", []],
           ["div", "height:45px", []],
           ["div", "column-fill:auto;column-count:3", [
            ["div", "height:18px", []],
            ["div", "height:45px", []]]]]]]],
         ["div", "column-fill:auto;padding-top:11.5px;padding-bottom:11.5px;column-count:1", [
          ["div", "height:18px", []],
          ["div", "column-span:all", []],
          ["div", "column-count:2", [
           ["div", "height:45px", []],
           ["div", "height:260px", []]]],
          ["div", "height:260px;column-count:1", [
           ["div", "height:45px", []],
           ["div", "height:7px", []],
           ["div", "box-decoration-break:clone;height:45px;padding-top:3px;padding-bottom:3px", []]]]]],
         ["div", "height:18px;orphans:3", []],
         ["div", "height:60px;column-count:2", [
          ["div", "", []],
          ["div", "column-fill:auto;height:7px", []],
          ["div", "height:18px", []],
          ["div", "display:grid;column-gap:0px", [
           ["div", "max-height:60px;column-count:3", [
            ["div", "column-span:all", []],
            ["div", "", []]]]]]]]]]],
    "random-18181": [
        ["span", "display:block", []],
        ["div", "column-count:3", [
         ["div", "column-fill:auto;break-before:avoid-column;column-count:3", [
          ["div", "display:table-cell;column-span:all", [
           ["div", "height:260px;max-height:130px;column-count:1", [
            ["div", "height:13px", []]]]]],
          ["div", "column-fill:auto;column-count:1", [
           ["div", "height:260px", []],
           ["div", "column-span:all;height:18px", []],
           ["div", "height:200px", []],
           ["div", "height:260px", []]]],
          ["div", "height:130px;column-width:40px;column-count:3", [
           ["div", "column-span:all", []]]],
          ["div", "display:grid;height:95px", [
           ["div", "column-count:1", [
            ["div", "height:45px", []],
            ["div", "height:45px", []],
            ["div", "height:18px", []]]]]]]]]]],
    "random-13016": [
        ["span", "display:block", []],
        ["div", "break-before:avoid-column;column-count:1", [
         ["div", "column-fill:auto;break-inside:avoid;height:60px;column-count:2", [
          ["div", "height:200px", []],
          ["div", "break-after:column;height:45px", []],
          ["div", "column-count:2", [
           ["div", "height:18px", []],
           ["div", "height:18px", []],
           ["div", "height:45px", []]]]]]]]],
}
BASIS = {
    "full": box("", box("column-count:2;height:100%", box("height:300px"))),
    "half": box("", box("column-count:2;height:50%", box("height:300px"), box("height:50px"))),
    "calc": box("", box("column-count:2;height:calc(50% + 10px)", box("height:300px"))),
    "full-nested": box("", box("column-count:4;height:100%", box("column-count:2", box("height:300px")))),
    "in-columns": box("column-count:2", box("column-count:2;height:50%", box("height:300px"))),
    "given": box("height:200px", box("column-count:2;height:50%", box("height:150px"))),
    "limit": box("", box("column-count:2;height:80px;max-height:100%", box("height:100px"))),
    "limit-given": box("height:60px", box("column-count:2;height:80px;max-height:50%", box("height:50px"))),
    "limit-less": box("column-count:2;height:30px;max-height:12px", box("height:20px")),
    "limit-less-nested": columns("height:10px", columns("height:20px;max-height:12px", box("height:5px"))),
    "least": box("", box("column-count:2;height:20px;min-height:50%", box("height:30px"))),
    "flex-half": box("display:flex", box("column-count:2;flex:1;height:50%", box("height:100px"))),
    "flex-limit": box("display:flex", box("column-count:2;flex:1;height:60px;max-height:50%", box("height:50px"))),
    "flex-limit-only": box("display:flex", box("column-count:2;flex:1;max-height:50%", box("height:100px"))),
    "flex-shrunk": box("display:flex;flex-direction:column;height:60px", box(
        "column-count:2;height:80px;min-height:0", box("height:100px"))),
}
PLACE = {
    "after-spanner": box("column-count:4;height:7px;position:absolute", box(
        "column-width:5px", box("height:50px;column-span:all"), box(""))),
    "below-border": box("column-count:3", box(
        "column-count:3;border-top:30px solid", box("border-bottom:15px solid", box("column-count:3", box(""))))),
    "in-float": box("column-count:1;max-height:10px", box(
        "column-count:1;float:left", box("position:absolute"), box("height:50px;column-span:all"),
        box("border-bottom:15px solid"))),
    "second-column": box("columns:4 220px;height:800px", box("height:333.3px"), box(
        "column-width:150px;column-fill:auto", box("height:800px"), box(
            "column-width:220px", box("height:333.3px"), box("position:absolute")))),
    "next-row": box("column-width:60px;max-height:500px", box(
        "column-width:60px", box("height:120px"), box("height:333.3px;column-span:all"), box(
            "", box("height:1500px;column-span:all"), box("height:3000px")))),
    "next-row-far": box("column-width:60px", box(
        "column-width:60px", box("height:333.3px"), box(
            "", box("height:1500px;column-span:all"), box("height:3000px")))),
    "no-room": box("column-width:5px;height:1px", box(
        "columns:4 20px", box("padding:15px 0"), box(
            "column-width:5px;column-fill:auto", box("break-inside:avoid"),
            box("display:flex", box("column-span:all")), box("height:200px")), box("padding:3px 0"))),
    "avoid": box("column-count:4;column-gap:5px;height:10px", box(
        "column-count:2;column-gap:5px", box(
            "column-count:2;column-gap:5px", box("height:90px;break-inside:avoid"), box("display:flex;height:4px")))),
    "avoid-spanner": box("column-count:4;column-gap:5px;height:10px", box(
        "column-count:2;column-gap:5px", box(
            "column-count:2;column-gap:5px", box("height:90px;break-inside:avoid"),
            box("height:4px;column-span:all")))),
}
EMPTY = {
    "vertical": box("writing-mode:vertical-rl", box("column-count:3", box(
        "columns:4 40px;height:3.3px", box("break-before:column"), box("border-bottom:1px solid")))),
}
LAYOUT = {
    # overconstrained_cloned_decoration_makes_content_progress_per_column
    "cloned-edges": box("width:100px;height:5px;column-count:2;column-gap:0", box(
        "height:10px;padding:4px 0;border:1px dotted;border-width:1px 0;box-decoration-break:clone")),
    # nested_spanner_continuation_keeps_leaf_overflow_in_its_owned_row
    "spanner-row": box(
        "width:100px;height:110px;column-count:2;column-fill:auto;column-gap:0", box("height:60px"), box(
            "column-count:2;column-fill:auto;column-gap:0", box("height:40px"), box(
                "height:100px", box("column-span:all;height:20px"),
                box("width:200%;line-height:50px;font-size:0", ["br", "", []]),
                box("width:200%;height:50px")))),
}


def below_spanner(inner: str, *after: list, outer: str = "height:110px;column-fill:auto",
                  last: str = "height:50px;contain:size") -> list:
    """Columns with 10px left below the spanner, where `last` has no room."""
    return box(f"width:100px;column-count:2;column-gap:0;{outer}", box("height:60px"), box(
        f"column-count:2;column-fill:auto;column-gap:0;{inner}", box("height:40px"),
        box("column-span:all;height:20px"), box(last)), *after)


SPANNER = {
    "direct": below_spanner(""),
    "edges": below_spanner("padding:3px 0;border:1px solid;border-width:1px 0"),
    "clone": below_spanner("padding:3px 0;box-decoration-break:clone"),
    "balance": below_spanner("", outer="height:110px"),
    "auto": below_spanner("", outer=""),
    "height": below_spanner("height:130px"),
    "height-less": below_spanner("height:45px"),
    "limit": below_spanner("max-height:130px"),
    "limit-less": below_spanner("max-height:45px"),
    "least": below_spanner("min-height:130px"),
    "after": below_spanner("", box("height:5px")),
    "breakable": below_spanner("", last="height:50px"),
}
ALT = {"alt": "XXXXX XXXXX XXXXX XXXXX XXXXX"}


def image(style: str, attributes: dict) -> list:
    return box("width:100px;height:100px", ["img", "line-height:20px;" + style, [], attributes])


IMAGE = {
    "alt-columns": image("columns:5;width:300px;height:200px", {"src": "", **ALT}),
    "alt-size": image("width:300px;height:200px", {"src": "", **ALT}),
    "alt-only-columns": image("columns:5", {"src": "", **ALT}),
    "alt-broken": image("columns:5;width:300px;height:200px", {"src": "data:,", **ALT}),
    "alt-block": image("display:block;columns:5;width:300px;height:200px", {"src": "", **ALT}),
    "alt-block-columns": image("display:block;columns:5", {"src": "", **ALT}),
    "alt-inline-block": image("display:inline-block;columns:5", {"src": "", **ALT}),
    "alt-column-width": image("columns:20px;column-gap:0", {"src": "", **ALT}),
    "no-alt": image("columns:5;width:300px;height:200px", {"src": ""}),
}
CASES = [
    (f"{group}-{name}", width, [case])
    for group, width, cases in [
        ("columns", 300, COLUMNS), ("rows", 300, ROWS), ("clone", 300, CLONE),
        ("auto", 420, AUTO_CASES), ("table", 420, TABLES),
        ("basis", 400, BASIS), ("place", 400, PLACE), ("empty", 100, EMPTY),
        ("layout", 300, LAYOUT), ("spanner", 300, SPANNER),
        ("image", 300, IMAGE)]
    for name, case in cases.items()
] + [(name, 420, boxes) for name, boxes in RANDOM.items()]


def capture(chrome: Path, directory: Path) -> list:
    path = directory / "page.html"
    path.write_text(PAGE, encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(path)
        return [browser.evaluate(f"measure({width},{json.dumps(boxes)})", await_promise=True)
                for _, width, boxes in CASES]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-nested-columns-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    header = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network; the boxes [tag, style, children, "
                  "attributes] of a case in an absolutely positioned flow-root at 0,0, `width` px wide and 300px high",
        "record": "rects = getClientRects [x, y, w, h] in px of each box, in document order",
    }
    lines = [json.dumps({"case": name, "width": width, "boxes": boxes, "rects": rects}, separators=(",", ":"))
             for (name, width, boxes), rects in zip(CASES, first)]
    text = json.dumps(header, indent=1)[:-2] + ',\n "results": [\n' + ",\n".join(lines) + "\n ]\n}\n"
    json.loads(text)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {args.output} ({len(CASES)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
