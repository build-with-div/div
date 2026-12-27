#!/usr/bin/env python3
"""Capture two sets of box rectangles from pinned Chromium 147.

`grid-abspos-v1` records where absolutely and fixed positioned boxes go whose
containing block is a grid container: the padding box, or a grid area where the
box is placed on lines (CSS Grid 2, "Absolute Positioning"), and where their
static position is. The same cases run in blocks and flex containers, in
right-to-left and vertical writing modes, and in scrolled containers.

`atomic-inline-sizes-v1` records the width of boxes that are sized by atomic
inlines: `inline-block`, `inline-flex`, `inline-grid`, `inline-table` and
controls with padding, borders and margins, inside flex items, grid items,
floats, absolutely positioned boxes, table cells and sizing keywords.

It runs headless Linux Chrome through CDP, with no input, at 1x; run it in a
network namespace that has only loopback, as
`capture_offset_metrics_oracle.py`, whose browser launcher it uses, describes.
Every case is one 200px square stage at the page's origin. No case has text, so
no font takes part. Each record is `getBoundingClientRect()` as
`[x, y, width, height]`, by id. Each capture runs twice and must match. The
test `crates/divui/tests/box_layout_oracle.rs` reads the JSON.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
from pathlib import Path
import tempfile

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fidelity/fixtures"
LAUNCHER = ROOT / "tools/qualification/capture_offset_metrics_oracle.py"

PAGE = """<!DOCTYPE html><html><head><style>
html, body { margin: 0; padding: 0 }
</style></head><body>{body}</body></html>"""
STAGE = ("position:absolute;left:0px;top:0px;width:200px;height:200px;"
         "font-size:0px;line-height:0")


def element(name: str, style: str, content: str = "", tag: str = "div", extra: str = "") -> str:
    end = "" if tag in ("img", "input") else f"</{tag}>"
    return f'<{tag} id="{name}" style="{style}"{extra}>{content}{end}'


# ── Absolutely positioned boxes in grid containers ──────────────────────

EDGES = ("box-sizing:border-box;width:160px;height:130px;border:0px solid black;"
         "border-width:1px 2px 3px 4px;padding:5px 11px 13px 17px;")
TRACKS = "grid-template-columns:30px 40px;grid-template-rows:20px 25px;column-gap:4px;row-gap:6px;"
GRID = "position:relative;display:grid;" + EDGES + TRACKS
SIZE = "width:10px;height:8px;"
INSETS = {
    "static": SIZE,
    "top-right": "top:3px;right:5px;" + SIZE,
    "bottom-left": "bottom:3px;left:5px;" + SIZE,
    "stretch": "top:3px;right:5px;bottom:7px;left:9px;",
    "percent": "top:10%;left:20%;width:50%;height:25%;",
    "left-only": "left:0px;" + SIZE,
    "top-only": "top:0px;" + SIZE,
}


def child(style: str, content: str = "") -> str:
    return element("a", "position:absolute;" + style, content)


def grid_cases() -> dict[str, str]:
    result = {}
    modes = {
        "ltr": "",
        "rtl": "direction:rtl;",
        "vertical-rl": "writing-mode:vertical-rl;",
        "vertical-lr": "writing-mode:vertical-lr;",
        "vertical-rl-rtl": "writing-mode:vertical-rl;direction:rtl;",
    }
    for mode, mode_style in modes.items():
        for display, tracks in (("block", ""), ("flex", ""), ("grid", TRACKS)):
            for inset, style in INSETS.items():
                result[f"{display}-{mode}-{inset}"] = element(
                    "g", f"position:relative;display:{display};" + EDGES + tracks + mode_style,
                    child(style))
    placements = {
        "column-2": "grid-column:2;",
        "column-from-2": "grid-column:2 / auto;",
        "column-to-2": "grid-column:auto / 2;",
        "column-1-to-2": "grid-column:1 / 2;",
        "column-1-to-3": "grid-column:1 / 3;",
        "column-reversed": "grid-column:3 / 1;",
        "column-negative": "grid-column:-2 / -1;",
        "column-all": "grid-column:1 / -1;",
        "column-span": "grid-column:span 2;",
        "column-from-1-span": "grid-column:1 / span 1;",
        "column-span-to-3": "grid-column:span 1 / 3;",
        "column-missing-end": "grid-column:2 / 9;",
        "column-missing-start": "grid-column:9 / auto;",
        "row-2": "grid-row:2;",
        "row-from-2": "grid-row:2 / auto;",
        "row-to-2": "grid-row:auto / 2;",
        "both": "grid-column:2;grid-row:2;",
        "both-open": "grid-column:2 / auto;grid-row:auto / 2;",
    }
    for name, placement in placements.items():
        for inset in ("static", "top-right", "stretch", "percent"):
            result[f"placed-{name}-{inset}"] = element("g", GRID, child(placement + INSETS[inset]))
        for mode in ("rtl", "vertical-rl"):
            result[f"placed-{name}-{mode}"] = element(
                "g", GRID + modes[mode], child(placement + INSETS["top-right"]))
    for value in ("start", "center", "end"):
        for where, outer, inner in (
            ("items", f"justify-items:{value};align-items:{value};", ""),
            ("self", "", f"justify-self:{value};align-self:{value};"),
        ):
            result[f"aligned-{where}-{value}"] = element("g", GRID + outer, child(inner + SIZE))
            result[f"aligned-{where}-{value}-placed"] = element(
                "g", GRID + outer, child(inner + "grid-column:2;grid-row:2;" + SIZE))
            result[f"aligned-{where}-{value}-margins"] = element(
                "g", GRID + outer, child(inner + "margin:2px 3px 4px 5px;" + SIZE))
            result[f"aligned-{where}-{value}-rtl"] = element(
                "g", GRID + "direction:rtl;" + outer, child(inner + SIZE))
        content = f"justify-content:{value};align-content:{value};"
        result[f"content-{value}"] = element("g", GRID + content, child(INSETS["stretch"]))
        result[f"content-{value}-static"] = element("g", GRID + content, child(SIZE))
        result[f"content-{value}-placed"] = element(
            "g", GRID + content, child("grid-column:2;grid-row:1;" + INSETS["stretch"]))
        result[f"content-{value}-open"] = element(
            "g", GRID + content, child("grid-column:2 / auto;grid-row:auto / 2;" + INSETS["stretch"]))
    between = "justify-content:space-between;align-content:space-between;"
    result["content-between-to-2"] = element(
        "g", GRID + between, child("grid-column:auto / 2;grid-row:auto / 2;" + INSETS["stretch"]))
    result["content-between-from-2"] = element(
        "g", GRID + between, child("grid-column:2 / auto;grid-row:2 / auto;" + INSETS["stretch"]))
    # In-flow items beside it, an automatic height, and implicit tracks.
    item = element("i", "width:20px;height:15px;")
    auto = GRID + "height:auto;"
    result["auto-height"] = element("g", auto, item + child(INSETS["stretch"]))
    result["auto-height-bottom"] = element("g", auto, item + child(INSETS["bottom-left"]))
    result["no-tracks"] = element(
        "g", "position:relative;display:grid;" + EDGES, item + child(INSETS["stretch"]))
    result["no-tracks-static"] = element(
        "g", "position:relative;display:grid;" + EDGES, item + child(SIZE))
    result["no-tracks-line-1"] = element(
        "g", "position:relative;display:grid;" + EDGES,
        item + child("grid-column:1 / auto;grid-row:auto / 1;" + INSETS["stretch"]))
    implicit = element("i", "grid-column:3;grid-row:3;width:12px;height:9px;")
    result["implicit-line"] = element(
        "g", GRID, implicit + child("grid-column:3 / 4;grid-row:3 / 4;" + INSETS["stretch"]))
    result["inline-grid"] = element("g", GRID + "display:inline-grid;", child(INSETS["top-right"]))
    result["border-box"] = element(
        "g", GRID, child("box-sizing:border-box;padding:2px;border:1px solid black;margin:1px;"
                         + INSETS["stretch"]))
    result["auto-margins"] = element(
        "g", GRID, child("margin:auto;top:0px;right:0px;bottom:0px;left:0px;" + SIZE))
    result["auto-margins-placed"] = element(
        "g", GRID, child("margin:auto;grid-column:2;top:0px;right:0px;bottom:0px;left:0px;" + SIZE))
    # The containing block is not the grid container.
    outer = "position:relative;box-sizing:border-box;width:190px;height:180px;padding:7px;"
    plain = GRID.replace("position:relative;", "")
    for inset in ("static", "top-right", "stretch"):
        for name, placement in (("", ""), ("-placed", "grid-column:2;grid-row:2;")):
            result[f"outer-block{name}-{inset}"] = element(
                "o", outer, element("g", plain, child(placement + INSETS[inset])))
            # A deeper descendant, whose parent is an item of the grid.
            result[f"descendant{name}-{inset}"] = element(
                "g", GRID, element("i", "padding:3px;width:14px;height:12px;",
                                   child(placement + INSETS[inset])))
        result[f"outer-grid-{inset}"] = element(
            "o", outer + "display:grid;", element("g", plain, child(INSETS[inset])))
        fixed = element("a", "position:fixed;" + INSETS[inset])
        result[f"fixed-relative-{inset}"] = element("g", GRID, fixed)
        for display, tracks in (("block", ""), ("flex", ""), ("grid", TRACKS)):
            style = f"display:{display};" + EDGES + tracks
            result[f"fixed-transformed-{display}-{inset}"] = element(
                "g", style + "transform:translate(3px, 2px);", fixed)
            result[f"fixed-in-absolute-{display}-{inset}"] = element(
                "g", style + "transform:translate(3px, 2px);",
                element("p", "position:absolute;left:6px;top:4px;width:40px;height:30px;", fixed))
            tall = element("i", "width:300px;height:260px;flex-shrink:0;")
            for bars, overflow in (("hidden", "overflow:hidden;"),
                                   ("no-bars", "overflow:scroll;scrollbar-width:none;"),
                                   ("bars", "overflow:scroll;")):
                result[f"scrolled-{bars}-{display}-{inset}"] = element(
                    "g", "position:relative;" + style + overflow, tall + child(INSETS[inset]),
                    extra=' data-scroll="20,30"')
    for name, placement in (("", ""), ("-placed", "grid-column:2;")):
        result[f"descendant-rtl{name}-static"] = element(
            "g", GRID + "direction:rtl;",
            element("i", "padding:3px 2px 1px 5px;border:0px solid black;border-width:0px 1px 0px 4px;",
                    child(placement + SIZE)))
    # A grid that holds absolutely positioned boxes but not this fixed one,
    # and one that holds neither.
    for name, position in (("fixed-relative", "position:fixed;"), ("outer", "position:absolute;")):
        for case, style in (("placed", "grid-column:2;grid-row:2;"),
                            ("aligned", "justify-self:end;align-self:center;"),
                            ("placed-aligned", "grid-column:2;grid-row:2;"
                                               "justify-self:end;align-self:center;")):
            grid = GRID if name == "fixed-relative" else plain
            result[f"{name}-static-{case}"] = element(
                "o", outer, element("g", grid, element("a", position + style + SIZE)))
    for name, style in (("last-line", "grid-column:3 / auto;grid-row:3 / auto;"),
                        ("to-first-line", "grid-column:auto / 1;grid-row:auto / 1;"),
                        ("equal-lines", "grid-column:2 / 2;grid-row:1 / 1;")):
        result[f"placed-{name}-static"] = element("g", GRID, child(style + SIZE))
        result[f"placed-{name}-stretch"] = element("g", GRID, child(style + INSETS["stretch"]))
    result["implicit-negative"] = element(
        "g", GRID, implicit + child("grid-column:-1 / auto;grid-row:auto / -1;" + INSETS["stretch"]))
    # The dialog that showed the fault.
    result["dialog"] = element(
        "g", "position:fixed;display:grid;row-gap:16px;box-sizing:border-box;width:180px;"
             "padding:24px;border:1px solid black;",
        element("i", "height:20px;") + element("j", "height:30px;")
        + child("top:16px;right:16px;" + SIZE))
    return result


# ── Boxes sized by atomic inlines ───────────────────────────────────────

PADDED = "border:0px solid black;border-width:1px 1px 2px 3px;padding:4px 16px 5px 12px;"
BOX = '<div style="width:20px;height:10px"></div>'
DOT = "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7"
RESET = "margin:0px;font-size:0px;line-height:0;" + PADDED


def atom(kind: str, style: str = "", name: str = "a") -> str:
    if kind.startswith("button"):
        display = kind[len("button-"):] or "inline-block"
        return element(name, f"display:{display};box-sizing:border-box;{RESET}{style}", BOX,
                       "button")
    if kind == "canvas":
        return element(name, RESET + style, "", "canvas", ' width="20" height="10"')
    if kind == "img":
        return element(name, RESET + style, "", "img", f' src="{DOT}" width="20" height="10"')
    if kind in ("input", "select"):
        # At the top of the line, so that no font's baseline takes part.
        return element(name, "vertical-align:top;box-sizing:content-box;width:20px;height:10px;"
                       + RESET + style, "", kind)
    return element(name, f"display:{kind};{PADDED}{style}", BOX)


ATOMS = ("inline-block", "inline-flex", "inline-grid", "inline-table", "button",
         "button-inline-flex", "button-inline-grid", "canvas", "img", "input", "select")


def contexts(content: str) -> dict[str, str]:
    def wrap(style: str, tag: str = "div") -> str:
        return element("w", style, content, tag)

    def parent(style: str, inside: str) -> str:
        return element("p", style, inside)

    return {
        "max-content": wrap("width:max-content"),
        "min-content": wrap("width:min-content"),
        "fit-content": wrap("width:fit-content"),
        "flex-item": parent("display:flex;gap:5px",
                            wrap("", "span") + element("n", "width:5px;")),
        "flex-item-shrunk": parent("display:flex;width:30px", wrap("", "span")),
        "column-item": parent("display:flex;flex-direction:column;align-items:flex-start",
                              wrap("", "span")),
        "grid-item": parent("display:grid;justify-items:start", wrap("", "span")),
        "grid-track-auto": parent("display:grid;grid-template-columns:auto 1fr", wrap("")),
        "grid-track-min": parent("display:grid;grid-template-columns:min-content 1fr", wrap("")),
        "float": wrap("float:left"),
        "absolute": wrap("position:absolute"),
        "inline-block": wrap("display:inline-block"),
        "cell": parent("display:table", wrap("display:table-cell")),
    }


def vertical_line(kind: str) -> dict[str, str]:
    """The line itself is vertical, and the wrapper's height comes from it."""
    return {name: markup.replace('id="w" style="', 'id="w" style="writing-mode:vertical-rl;')
            .replace("width:max-content", "height:max-content")
            .replace("width:min-content", "height:min-content")
            for name, markup in contexts(atom(kind)).items()}


def size_cases() -> dict[str, str]:
    result = {}

    def add(prefix: str, every: dict[str, str], chosen: tuple[str, ...]) -> None:
        for context in chosen:
            result[f"{prefix}/{context}"] = every[context]

    for kind in ATOMS:
        every = contexts(atom(kind))
        add(kind, every, tuple(every))
    variants = {
        "border-box": "box-sizing:border-box;width:70px;",
        "content-box": "box-sizing:content-box;width:70px;",
        "border-box-min": "box-sizing:border-box;min-width:70px;",
        "border-box-max": "box-sizing:border-box;max-width:40px;",
        "content-box-min": "box-sizing:content-box;min-width:45px;",
        "margins": "margin:2px 7px 3px 5px;",
        "margin-negative": "margin:0px -4px 0px -6px;",
        "percent-padding": "padding:4px 10% 5px 5%;",
        "percent-width": "width:50%;",
        "percent-max-width": "max-width:50%;",
        "scroll": "overflow:hidden;",
        "vertical": "writing-mode:vertical-rl;",
    }
    some = ("max-content", "min-content", "flex-item", "float", "cell")
    for kind in ("inline-block", "inline-flex", "inline-grid", "inline-table", "button-inline-flex"):
        for variant, style in variants.items():
            if (kind, variant) == ("inline-grid", "vertical"):
                continue  # Vertical grids' own sizes: a named gap of the record.
            add(f"{kind}/{variant}", contexts(atom(kind, style)), some)
        several = atom(kind) + atom(kind, name="b") + atom("inline-block", name="c")
        add(f"{kind}/several", contexts(several), some + ("flex-item-shrunk",))
        add(f"{kind}/several-nowrap",
            {name: markup.replace('id="w" style="', 'id="w" style="white-space:nowrap;')
             for name, markup in contexts(several).items()}, some + ("flex-item-shrunk",))
        nested = element("o", f"display:{kind.replace('button-', '')};{PADDED}", atom(kind))
        add(f"{kind}/nested", contexts(nested), some)
        if kind != "inline-grid":
            # Vertical table cells are a named gap of the record too.
            add(f"{kind}/vertical-line", vertical_line(kind), some[:-1])
    for name, style in (("row", ""), ("column", "flex-direction:column;"),
                        ("wrap", "flex-wrap:wrap;"), ("gap", "column-gap:3px;"),
                        ("wrap-gap", "flex-wrap:wrap;column-gap:3px;")):
        two = element("a", f"display:inline-flex;{PADDED}{style}", BOX + BOX)
        add(f"inline-flex-two/{name}", contexts(two), some)
    # Where an inline grid sits in the line: its first item's baseline.
    items = {
        "short": element("a", "height:20px;"),
        "tall": element("a", "height:70px;"),
        "end": element("a", "height:20px;align-self:end;"),
        "aligned": element("a", "height:20px;align-self:baseline;"),
        "aligned-tall": element("a", "height:70px;align-self:baseline;"),
        "grid": element("a", "display:grid;height:20px;"),
        "grid-aligned": element("a", "display:grid;height:20px;align-self:baseline;"),
        "grid-aligned-tall": element("a", "display:grid;height:70px;align-self:baseline;"),
        "margins": element("a", "height:20px;margin:3px 0px 5px 0px;"),
        "beside": element("a", "height:20px;") + element("b", "height:30px;grid-column:2;"),
        "beside-reversed": element("a", "height:20px;grid-column:2;grid-row:1;")
        + element("b", "height:30px;grid-column:1;grid-row:1;"),
        "beside-aligned": element("a", "height:20px;")
        + element("b", "height:30px;grid-column:2;align-self:baseline;"),
        "rows": element("a", "height:20px;") + element("b", "height:30px;"),
        "rows-reversed": element("a", "height:20px;grid-row:2;")
        + element("b", "height:30px;grid-row:1;"),
        "second-row": element("a", "height:20px;grid-row:2;"),
        "flex-inside": element("a", "height:40px;", '<div style="display:flex">' + BOX + "</div>"),
        "positioned": element("a", "position:absolute;height:20px;width:9px;"),
        "positioned-after": element("a", "height:20px;")
        + element("b", "position:absolute;height:30px;width:9px;"),
        "empty": "",
    }
    for name, content in items.items():
        grid = ("display:inline-grid;grid-template-columns:30px 30px;grid-template-rows:50px 50px;"
                "border:0px solid black;border-width:1px 0px 2px 0px;padding:3px 0px 4px 0px;")
        result[f"baseline/{name}"] = element(
            "w", "", element("g", grid, content)
            + element("s", "display:inline-block;width:10px;height:10px;"))
    return result


SCRIPT = """
(async () => {
  await Promise.all([...document.images].map((image) => image.decode()));
  const out = {};
  for (const stage of document.querySelectorAll("[data-case]")) {
    for (const e of stage.querySelectorAll("[data-scroll]")) {
      e.scrollTo(...e.dataset.scroll.split(",").map(Number));
    }
    const records = {};
    for (const e of stage.querySelectorAll("[id]")) {
      const r = e.getBoundingClientRect();
      records[e.id] = [r.x, r.y, r.width, r.height];
    }
    out[stage.dataset.case] = records;
  }
  return out;
})()
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES)
    args = parser.parse_args()
    spec = importlib.util.spec_from_file_location("offset_metrics_oracle", LAUNCHER)
    launcher = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(launcher)

    for fixture, markup in (("grid-abspos-v1", grid_cases()),
                            ("atomic-inline-sizes-v1", size_cases())):
        body = "".join(f'<div data-case="{name}" style="{STAGE}">{content}</div>'
                       for name, content in markup.items())
        with tempfile.TemporaryDirectory(prefix="div-box-layout-") as directory:
            page = Path(directory) / "page.html"
            page.write_text(PAGE.replace("{body}", body), encoding="utf-8")
            runs = []
            for _ in range(2):
                with launcher.LinuxChrome(args.chrome) as browser:
                    browser.load(page)
                    runs.append(browser.evaluate(SCRIPT, True))
        if runs[0] != runs[1]:
            raise RuntimeError("the two captures differ")
        lines = [json.dumps({"name": name, "markup": content, "boxes": runs[0][name]})
                 for name, content in markup.items()]
        header = {
            "chromium": launcher.CHROMIUM_VERSION,
            "platform": "linux",
            "method": "headless CDP, no input, 1x, no network",
            "page": PAGE,
            "stage": STAGE,
            "record": "getBoundingClientRect() as [x, y, width, height], by id",
        }
        text = (json.dumps(header, indent=1)[:-2] + ',\n "cases": [\n' + ",\n".join(lines)
                + "\n ]\n}\n")
        json.loads(text)
        output = args.output / fixture / "chromium-linux.json"
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(text, encoding="utf-8", newline="\n")
        print(f"{fixture}: {len(lines)} cases")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
