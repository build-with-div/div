#!/usr/bin/env python3
"""Capture the boxes of the C examples in pinned Chromium 147 at real scale factors.

The C programs that `tools/ffi/verify_abi.py` runs check sizes, scroll sizes
and scroll offsets at fractional scales, where scrollbars, borders and scroll
offsets end on whole device pixels. The cases here have the same boxes and
the same steps: `native_scroll_gutters.c`, `primitive_styles.c`,
`property_removal.c`, `scroll_buttons.c`, `scroll_into_view.c` and
`svg_viewport.c`. The file holds the cases themselves, and
`crates/divui/tests/c_example_geometry.rs` plays them in Div.

Run it on Linux, where the pinned Chrome has no network (`unshare --user
--map-root-user --net`, then bring `lo` up), and on Windows, where the browser
gets a desktop object of its own, so that nothing appears on the screen. Each
capture runs twice and must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_font_relative_units_oracle as units  # noqa: E402

FIXTURE = units.ROOT / f"tests/fidelity/fixtures/c-example-geometry-v1/chromium-{units.PLATFORM}.json"
SCALES = [1, 1.25, 1.5, 1.75, 2, 3]
IMAGE = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='1' height='1'/%3E"
SIZE = {"width": "100px", "height": "80px", "box-sizing": "content-box"}


# A step sets properties of a box (an empty value removes one), scrolls it to
# a place, scrolls it into view, or presses its scroll button. After each step
# every box is read.
def put(box: int, **properties: str) -> list:
    return ["set", box, {name.replace("_", "-"): value for name, value in properties.items()}]


def gutters(display: str) -> dict:
    ends = {"overflow": "auto"}
    return {
        "boxes": [
            [None, "div", {"display": display, "position": "absolute", "left": "20px", "top": "20px", **SIZE,
                           "overflow": "scroll", "flex-direction": "column", "align-items": "start",
                           "grid-template-columns": "100%", "grid-template-rows": "100%"}],
            [0, "div", {"width": "100%", "height": "100%", "min-width": "0px", "min-height": "0px",
                        "flex-shrink": "0"}],
        ],
        "steps": [
            put(0, scrollbar_width="none"),
            put(0, scrollbar_width="thin"),
            put(0, scrollbar_width="auto", padding="5px", border="2px solid black"),
            put(0, padding="0px", border="0px solid black", width="100.25px", height="80.5px"),
            put(0, width="100px", height="80px"),
            put(0, **ends),
            put(1, width="150px", height="120px"),
            ["scroll", 0, 1000, 1000],
            put(1, width="20px", height="20px"),
            put(1, width="100%", height="100%"),
            put(0, overflow="hidden", direction="rtl", scrollbar_gutter="stable"),
            put(0, scrollbar_gutter="stable both-edges"),
            put(0, direction="ltr", writing_mode="vertical-rl", scrollbar_gutter="stable"),
            put(0, scrollbar_gutter="stable both-edges"),
        ],
    }


def reveal(overflow: str) -> dict:
    return {
        "boxes": [
            [None, "div", {"width": "100px", "height": "80px", "position": "absolute", "left": "40px", "top": "30px",
                           "overflow": "hidden"}],
            [0, "div", {"width": "200px", "height": "200px"}],
            [0, "div", {"width": "200px", "height": "100px", "overflow": overflow}],
            [2, "div", {"width": "20px", "height": "20px", "margin-left": "150px", "margin-top": "120px"}],
        ],
        "steps": [["reveal", 3], ["scroll", 0, 0, 0], ["scroll", 2, 0, 0], ["reveal", 3]],
    }


CASES = {
    "svg_viewport": {
        "boxes": [[None, "div", {"position": "absolute", "left": "120px", "top": "20px", "width": "24px",
                                 "height": "18px", "border-left": "3px solid black", "padding": "2px",
                                 "box-sizing": "content-box"}]],
        "steps": [],
    },
    "primitive_styles": {
        "boxes": [[None, "div", {"position": "absolute", "width": "80px", "height": "40px", "font-size": "20px",
                                 "border-style": "solid", "border-width": "4px 3px 1px 2px", "left": "2em",
                                 "top": "10vh"}]],
        "steps": [put(0, left="4em")],
    },
    "property_removal": {
        "boxes": [
            [None, "div", {"font-size": "10px"}],
            [0, "div", {"box-sizing": "border-box", "width": "120px", "height": "60px", "padding": "1em",
                        "padding-left": "7px"}],
            [1, "div", {"width": "10px", "height": "5px"}],
        ],
        "steps": [
            put(1, padding_left="0px"),
            put(0, font_size="20px"),
            put(1, padding="0px"),
            put(1, width="40px"),
            put(1, width="120px", font_size="30px"),
            put(2, width="2em"),
            put(1, font_size=""),
            put(0, font_size="24px"),
        ],
    },
    "scroll_buttons_page": {
        "boxes": [
            [None, "div", {"width": "80px", "height": "80px", "overflow": "hidden", "scrollbar-width": "none"}],
            [0, "div", {"width": "80px", "height": "500px"}],
        ],
        "button": "down",
        "steps": [["press", 0], ["press", 0], ["press", 0]],
    },
    "scroll_buttons_snap": {
        "boxes": [
            [None, "div", {"width": "100px", "height": "80px", "overflow": "scroll", "scrollbar-width": "none",
                           "scroll-snap-type": "x mandatory"}],
            [0, "div", {"width": "400px", "height": "300px", "position": "relative"}],
            *([1, "div", {"width": "20px", "height": "20px", "position": "absolute", "left": left, "top": "0px",
                          "scroll-snap-align": "end start"}] for left in ("40px", "200px")),
        ],
        "button": "right",
        "steps": [["press", 0], put(3, left="250px")],
    },
    "scroll_into_view_hidden": reveal("hidden"),
    "scroll_into_view_clip": reveal("clip"),
    "gutters_flex": gutters("flex"),
    "gutters_grid": gutters("grid"),
    "gutters_table": {
        "boxes": [
            [None, "table", {**SIZE, "border-spacing": "0px", "scrollbar-gutter": "stable", "overflow": "auto"}],
            [0, "tr", {}],
            [1, "td", {"height": "80px", "padding": "0px"}],
        ],
        "steps": [put(0, overflow="scroll"), put(0, overflow="hidden"), ["scroll", 0, 1000, 1000],
                  put(0, overflow_y="auto")],
    },
    # Not in a C program: the table of `accessibility_scroll_ownership.rs` in div-engine, whose sections have sizes.
    "gutters_table_sections": {
        "boxes": [
            [None, "table", {**SIZE, "border-spacing": "0px", "scrollbar-gutter": "stable", "overflow": "auto"}],
            [0, "tbody", SIZE],
            [1, "tr", SIZE],
            [2, "td", {**SIZE, "padding": "0px"}],
        ],
        "steps": [put(0, overflow="scroll"), put(0, overflow="hidden"), ["scroll", 0, 1000, 0],
                  ["scroll", 0, 0, 1000], ["scroll", 0, 1000, 1000], put(0, overflow_y="auto")],
    },
    # Not in a C program: how far a table scrolls when its content overflows.
    "table_scroll_range": {
        "boxes": [
            [None, "table", {**SIZE, "border-spacing": "0px", "border": "3px solid black", "padding": "4px",
                             "scrollbar-gutter": "stable", "overflow": "hidden"}],
            [0, "tr", {}],
            # Div's rows do not have the default `vertical-align: middle` yet.
            [1, "td", {"height": "80px", "padding": "0px", "vertical-align": "top"}],
            [2, "div", {"width": "10px", "height": "10px", "position": "relative", "left": "200px", "top": "150px"}],
        ],
        "steps": [
            ["scroll", 0, 1000, 1000],
            put(0, scrollbar_gutter="stable both-edges"),
            ["scroll", 0, 1000, 1000],
            put(3, left="-200px"),
            put(0, direction="rtl"),
            ["scroll", 0, -1000, 1000],
            put(0, scrollbar_gutter="stable"),
            ["scroll", 0, -1000, 1000],
            put(0, writing_mode="vertical-rl", direction="ltr"),
            ["scroll", 0, -1000, 1000],
            put(0, scrollbar_gutter="stable both-edges"),
            ["scroll", 0, -1000, 1000],
        ],
    },
    "gutters_image": {
        "boxes": [[None, "img", {**SIZE, "overflow": "scroll", "display": "block"}]],
        "steps": [
            put(0, overflow="hidden", scrollbar_gutter="stable"),
            put(0, direction="rtl"),
            put(0, scrollbar_gutter="stable both-edges"),
            put(0, direction="ltr", writing_mode="vertical-rl", scrollbar_gutter="stable"),
            put(0, scrollbar_gutter="stable both-edges"),
            put(0, scrollbar_width="none"),
        ],
    },
}
PLAY = """(async (example) => {
  const frame = () => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
  document.body.replaceChildren();
  const styles = [], boxes = [];
  const write = (i) => boxes[i].setAttribute("style",
    Object.entries(styles[i]).map(([name, value]) => `${name}:${value}`).join(";"));
  for (const [parent, tag, style] of example.boxes) {
    const box = document.createElement(tag);
    if (tag === "img") { box.src = IMAGE; await box.decode(); }
    styles.push({...style}); boxes.push(box); write(boxes.length - 1);
    (parent === null ? document.body : boxes[parent]).append(box);
  }
  if (example.button) {
    boxes[0].id = "origin";
    document.getElementById("button").textContent = `#origin::scroll-button(${example.button}) `
      + "{content:'next';appearance:none;position:fixed;left:200px;top:100px;width:24px;height:24px}";
  }
  const read = () => boxes.map(box => {
    const rect = box.getBoundingClientRect();
    return [rect.x, rect.y, rect.width, rect.height, box.clientWidth, box.clientHeight, box.scrollWidth,
            box.scrollHeight, box.scrollLeft, box.scrollTop];
  });
  await frame();
  const reads = [read()];
  for (const [kind, i, ...rest] of example.steps) {
    if (kind === "set") {
      for (const [name, value] of Object.entries(rest[0]))
        if (value === "") delete styles[i][name]; else styles[i][name] = value;
      write(i);
    } else if (kind === "scroll") {
      boxes[i].scrollTo(rest[0], rest[1]);
    } else if (kind === "reveal") {
      boxes[i].scrollIntoView({block: "nearest", inline: "nearest"});
    } else {
      const place = () => [boxes[i].scrollLeft, boxes[i].scrollTop].join();
      const before = place();
      press("x");
      let last;
      do { last = place(); await new Promise(done => setTimeout(done, 200)); } while (place() === before || place() !== last);
    }
    await frame();
    reads.push(read());
  }
  document.getElementById("button").textContent = "";
  return reads;
})"""
PAGE = "<!DOCTYPE html><html><head><style>html,body{margin:0}</style><style id=button></style></head><body></body></html>"


def record(chrome: Path | None, scale: float, page: Path) -> dict:
    with units.launch(chrome, scale) as browser:
        client = browser.client
        client.command("Page.navigate", {"url": page.as_uri()})
        browser.evaluate("new Promise(done => { const wait = () => location.href.endsWith('/page.html') && "
                         "document.readyState === 'complete' ? done() : setTimeout(wait, 10); wait(); })", True)
        found = browser.evaluate("devicePixelRatio")
        if found != scale:
            raise RuntimeError(f"the scale is {found}, not {scale}")
        records = {}
        for name, example in CASES.items():
            # The page asks for a press, and the press comes from the browser's own input.
            presses = sum(step[0] == "press" for step in example["steps"])
            browser.evaluate("window.asked = 0; window.press = () => { asked += 1; };")
            browser.evaluate(f"window.result = null; ({PLAY.replace('IMAGE', json.dumps(IMAGE))})({json.dumps(example)})"
                             ".then(value => { result = value; }, error => { result = String(error); }); 0")
            for press in range(1, presses + 1):
                browser.evaluate(f"new Promise(done => {{ const wait = () => asked >= {press} || result !== null ? done()"
                                 " : setTimeout(wait, 10); wait(); })", True)
                for kind in ("mousePressed", "mouseReleased"):
                    client.command("Input.dispatchMouseEvent",
                                   {"type": kind, "x": 212, "y": 112, "button": "left", "clickCount": 1})
            value = browser.evaluate("new Promise((done, fail) => { const start = Date.now(); const wait = () => "
                                     "result !== null ? done(result) : Date.now() - start > 10000 ? "
                                     "fail(new Error('no result')) : setTimeout(wait, 10); wait(); })", True)
            if isinstance(value, str):
                raise RuntimeError(f"{name}: {value}")
            records[name] = value
        return records


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    parser.add_argument("--log", type=Path, help=argparse.SUPPRESS)
    args = parser.parse_args()
    if units.PLATFORM == "windows":
        import capture_native_keys_oracle as native

        if native.desktop_name() != native.DESKTOP:
            return native.run_on_private_desktop(sys.argv[1:], __file__)
        if args.log:
            sys.stdout = sys.stderr = args.log.open("w", encoding="utf-8", buffering=1)
    records = {}
    with tempfile.TemporaryDirectory(prefix="div-c-examples-") as name:
        page = Path(name) / "page.html"
        page.write_text(PAGE, encoding="utf-8")
        for scale in SCALES:
            records[scale] = record(args.chrome, scale, page)
            if records[scale] != record(args.chrome, scale, page):
                raise RuntimeError("two captures differ")
    lines = []
    for name, example in CASES.items():
        reads = ",\n".join(f'   "{scale}": {json.dumps(records[scale][name])}' for scale in SCALES)
        lines.append(f"  {json.dumps(name)}: {{\n   \"case\": {json.dumps(example)},\n{reads}\n  }}")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(
        f'{{\n "chromium": "{units.offsets.CHROMIUM_VERSION}",\n "platform": "{units.PLATFORM}",\n'
        ' "reads": ["x", "y", "width", "height", "clientWidth", "clientHeight", "scrollWidth", "scrollHeight",'
        ' "scrollLeft", "scrollTop"],\n "image": ' + json.dumps(IMAGE) + ',\n "cases": {\n'
        + ",\n".join(lines) + "\n }\n}\n", encoding="utf-8", newline="\n")
    print(f"{len(CASES)} cases at {len(SCALES)} scales")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
