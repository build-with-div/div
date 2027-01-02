#!/usr/bin/env python3
"""Capture pinned Chromium 147's offset metrics: `offsetParent`, `offsetLeft`,
`offsetTop`, `offsetWidth` and `offsetHeight`.

Sample-editor gap 27 asks Div for these CSSOM View attributes. This oracle
records what Chrome-for-Testing 147.0.7727.50 reports, on its own pages, so
Div's values come from observed behavior and the CSSOM View definitions, not
from any engine's source. It runs headless Linux Chrome through CDP, with no
input, at 1x. Run it in a network namespace whose only interface is
loopback, which CDP needs, as the outer user: `unshare --user
--map-root-user --net`, bring `lo` up, then a nested `unshare --user
--map-user=<uid> --map-group=<gid>`; an outside connect must fail.

Div's root element is both the viewport and the document's root, so the
browser's `<html>` has no margin and `<body>` stands for Div's root: it has
no margin, padding or border, fills the viewport and holds its children's
margins (`display: flow-root`), so its box is the initial containing block,
as Div's root is. A browser `offsetParent` of `body` is Div's root. No page
overflows the viewport (the capture checks), so no root scrollbar takes
space. No scenario has text, and the markup uses only `div`, `span` and
table elements with double-quoted attributes, which the test builds in Div
as they are.

Scenarios:

- `walk`: the offset parent and offsets for static, relative, absolute,
  fixed, sticky, `display: none`, `display: contents`, table cell,
  transformed and contained ancestors, a positioned inline, a detached
  element, then after scrolling a positioned and a static scroller.
- `rounding`: absolutely positioned boxes at fractional and negative
  positions and fractional sizes, inside a parent at a fractional position,
  fractional margins and borders, and a transformed box.
- `inline`: inline boxes that wrap over two lines, with and without padding
  and borders, an empty inline and an inline-block, with `font-size: 0`.
- `columns`: a box split across two columns, and the boxes around it.

Each record is `[parent, left, top, width, height]`, where `parent` is the
offset parent's id, `"body"`, or null. Each capture runs twice and must
match. The test `crates/divui/tests/offset_metrics_oracle.rs` reads the JSON.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import urllib.request

sys.path.insert(0, str(Path(__file__).resolve().parent))
import mac_chrome  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/offset-metrics-v1/chromium-linux.json"
HARNESS = ROOT / "tools/accountability/run_all_pixel_comparisons.py"
CHROMIUM_VERSION = "147.0.7727.50"
WIDTH, HEIGHT = 400, 300

PAGE = """<!DOCTYPE html><html><head><style>
html { margin: 0; padding: 0 }
body { margin: 0; padding: 0; height: 300px; display: flow-root }
</style></head><body>{body}</body></html>"""

RECORD = """
const settle = () => new Promise(resolve =>
  requestAnimationFrame(() => requestAnimationFrame(resolve)));
const name = e => e === null ? null : (e === document.body ? "body" :
  (e === document.documentElement ? "html" : e.id));
const record = e => [name(e.offsetParent), e.offsetLeft, e.offsetTop,
                     e.offsetWidth, e.offsetHeight];
const all = () => {
  const out = {body: record(document.body)};
  for (const e of document.querySelectorAll("[id]")) out[e.id] = record(e);
  return out;
};
"""

WALK_BODY = (
    '<div id="static1" style="height:20px;margin:3px 0 0 5px"></div>'
    '<div id="rel" style="position:relative;margin:10px 0 0 12px;border:5px solid black;'
    'padding:7px;width:200px">'
    '<div id="inRel" style="height:10px;margin-left:2px"></div>'
    '<div id="plain" style="padding:4px;border:1px solid black"><div id="deep" style="height:5px">'
    '</div></div>'
    '<div id="absInRel" style="position:absolute;left:30px;top:40px;width:20px;height:10px">'
    '</div></div>'
    '<div id="fixed" style="position:fixed;left:15px;top:25px;width:30px;height:12px"></div>'
    '<div id="none" style="display:none"><div id="inNone"></div></div>'
    '<div id="contents" style="display:contents;position:relative">'
    '<div id="inContents" style="position:absolute;left:300px;top:0;width:4px;height:4px">'
    '</div></div>'
    '<div id="xform" style="transform:translate(3px,4px);margin-left:9px;width:100px">'
    '<div id="inXform" style="height:6px"></div>'
    '<div id="fixedInXform" style="position:fixed;left:2px;top:1px;width:3px;height:3px">'
    '</div></div>'
    '<div id="contain" style="contain:layout;margin-left:11px">'
    '<div id="inContain" style="height:6px"></div></div>'
    '<div id="sticky" style="position:sticky;top:0;margin-left:13px">'
    '<div id="inSticky" style="height:6px"></div></div>'
    '<table id="table" style="border-spacing:3px;border:2px solid black;margin-left:4px"><tbody>'
    '<tr><td id="td" style="padding:5px;border:1px solid black">'
    '<div id="inTd" style="height:4px;width:10px"></div>'
    '<div id="absInTd" style="position:absolute;width:5px;height:5px"></div>'
    '<div id="relInTd" style="position:relative;left:1px;width:3px;height:2px"></div></td>'
    '<th id="th" style="padding:2px"><div id="inTh" style="width:8px;height:8px"></div></th>'
    '</tr></tbody></table>'
    '<div id="scroller" style="position:relative;height:30px;overflow:auto;'
    'scrollbar-width:none"><div id="tall" style="height:200px"></div>'
    '<div id="afterTall" style="height:5px"></div></div>'
    '<div id="scroller2" style="height:12px;width:100px;overflow:auto;padding:2px;'
    'scrollbar-width:none"><div id="tall2" style="height:100px"></div>'
    '<div id="afterTall2" style="height:5px"></div></div>'
    '<div id="line" style="font-size:0;line-height:0">'
    '<span id="relSpan" style="position:relative;padding:3px;border:2px solid black;'
    'margin-left:7px"><span id="inSpan" style="display:inline-block;width:6px;height:6px">'
    '</span></span></div>'
)
WALK = """
(async () => {""" + RECORD + """
  const steps = {};
  await settle();
  steps.initial = all();
  steps.initial.detached = record(document.createElement("div"));
  document.getElementById("scroller").scrollTop = 30;
  document.getElementById("scroller2").scrollTop = 40; await settle();
  steps.scrolled = all();
  return steps;
})()
"""

LEFTS = ("10", "10.3", "10.5", "10.7")
SIZES = ("20", "20.3", "20.5", "20.7")
NEGATIVES = "".join(
    f'<div id="n{i}" style="position:absolute;left:{left}px;top:{top}px;width:1px;height:1px">'
    "</div>"
    for i, (left, top) in enumerate((("-2.3", "-1.5"), ("-2.5", "-1.7"), ("-2.7", "-1.3")))
)


def rounding_body() -> str:
    boxes = []
    for i, left in enumerate(LEFTS):
        for j, size in enumerate(SIZES):
            boxes.append(
                f'<div id="h{i}{j}" style="position:absolute;left:{left}px;'
                f'top:{30 * i + 2}px;width:{size}px;height:4px"></div>'
                f'<div id="v{i}{j}" style="position:absolute;top:{left}px;'
                f'left:{30 * j + 200}px;height:{size}px;width:4px"></div>'
            )
    return (
        '<div id="frac" style="position:absolute;left:5.6px;top:3.4px;width:380px;'
        'height:150px">' + "".join(boxes) + NEGATIVES + "</div>"
        '<div id="flow" style="position:absolute;left:0;top:170px;width:300px">'
        '<div id="m1" style="margin-left:2.4px;margin-top:1.6px;width:30.4px;height:5.6px">'
        '</div><div id="m2" style="margin-left:2.6px;margin-top:0.5px;width:30.5px;'
        'height:5.5px"></div><div id="m3" style="padding-left:1.5px;border:0.5px solid black;'
        'width:10.25px;height:3.75px"></div></div>'
        '<div id="xformed" style="position:absolute;left:20px;top:200px;width:40.5px;'
        'height:10.5px;transform:scale(2) rotate(10deg)"></div>'
    )


ROUNDING = """
(async () => {""" + RECORD + """
  await settle();
  return {initial: all()};
})()
"""

INLINE_BODY = (
    '<div id="para" style="position:relative;width:120px;font-size:0;line-height:0">'
    '<span id="lead" style="display:inline-block;width:30px;height:10px"></span>'
    '<span id="wrap"><span id="w1" style="display:inline-block;width:50px;height:10px"></span>'
    '<span id="w2" style="display:inline-block;width:50px;height:12px"></span>'
    '<span id="w3" style="display:inline-block;width:50px;height:10px"></span></span>'
    '<span id="padded" style="padding:2px 3px;border:1px solid black;margin-left:4px">'
    '<span id="p1" style="display:inline-block;width:20px;height:8px"></span></span>'
    '<span id="empty"></span>'
    '<span id="ib" style="display:inline-block;width:13.5px;height:7.5px;margin-left:0.5px"></span>'
    '</div>'
)
INLINE = ROUNDING

COLUMNS_BODY = (
    '<div id="cols" style="position:relative;width:210px;height:40px;column-count:2;'
    'column-gap:10px;column-fill:auto">'
    '<div id="before" style="height:10px"></div>'
    '<div id="split" style="height:50px;border:1px solid black;margin-left:3px">'
    '<div id="inSplit" style="height:45px"></div></div>'
    '<div id="after" style="height:5px"></div></div>'
)
COLUMNS = ROUNDING


class LinuxChrome:
    """Headless Linux Chrome over CDP: a page of WIDTHxHEIGHT CSS pixels."""

    def __init__(self, chrome: Path, scale: float = 1.0):
        self.scale = scale
        spec = importlib.util.spec_from_file_location("run_all_pixel_comparisons", HARNESS)
        self.harness = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.harness)
        self.chrome = chrome
        self.profile = tempfile.mkdtemp(prefix="div-offset-oracle-")
        self.process = None
        self.client = None

    def __enter__(self) -> "LinuxChrome":
        flags, override = self.harness.device_scale_launch(WIDTH, HEIGHT, self.scale)
        self.process = subprocess.Popen(
            mac_chrome.launch_command([
                str(self.chrome), "--headless", "--disable-gpu", "--no-sandbox", "--no-first-run",
                "--no-default-browser-check", "--disable-background-networking",
                "--disable-component-update", "--remote-debugging-port=0",
                f"--user-data-dir={self.profile}", *flags, "about:blank",
            ]),
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True,
        )
        h = self.harness
        port = h._wait_for_devtools_endpoint(self.profile, self.process, timeout=30)
        self.client = h._CdpWebSocket(h._page_websocket_url(port, timeout=30))
        self.client.command("Page.enable")
        self.client.command("Emulation.setDeviceMetricsOverride", override)
        version = self.client.command("Browser.getVersion")
        if CHROMIUM_VERSION not in version.get("product", ""):
            raise SystemExit(f"unexpected browser version: {version}")
        return self

    def load(self, html: Path) -> None:
        url = "file:" + urllib.request.pathname2url(str(html.resolve()))
        self.client.command("Page.navigate", {"url": url})
        self.evaluate(
            "new Promise(resolve => { const done = () => requestAnimationFrame(() => "
            "requestAnimationFrame(resolve));"
            "if (document.readyState === 'complete') done();"
            "else addEventListener('load', done, {once: true}); })",
            await_promise=True,
        )
        metrics = self.evaluate("({width: innerWidth, height: innerHeight, dpr: devicePixelRatio})")
        if metrics != {"width": WIDTH, "height": HEIGHT, "dpr": self.scale}:
            raise RuntimeError(f"viewport emulation failed: {metrics}")

    def evaluate(self, expression: str, await_promise: bool = False):
        result = self.client.command("Runtime.evaluate", {
            "expression": expression, "awaitPromise": await_promise, "returnByValue": True,
        })
        if "exceptionDetails" in result:
            raise RuntimeError(json.dumps(result["exceptionDetails"])[:500])
        return result.get("result", {}).get("value")

    def __exit__(self, *_exc) -> None:
        if self.client is not None:
            self.harness._close_chromium_client(self.client)
        if self.process is not None:
            try:
                os.killpg(self.process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            self.process.wait(timeout=10)
        shutil.rmtree(self.profile, ignore_errors=True)


def capture(chrome: Path, directory: Path) -> dict:
    result = {}
    pages = (("walk", WALK_BODY, WALK), ("rounding", rounding_body(), ROUNDING),
             ("inline", INLINE_BODY, INLINE), ("columns", COLUMNS_BODY, COLUMNS))
    with LinuxChrome(chrome) as browser:
        for name, body, script in pages:
            page = directory / f"{name}.html"
            page.write_text(PAGE.replace("{body}", body), encoding="utf-8")
            browser.load(page)
            overflow = browser.evaluate(
                "[document.documentElement.scrollWidth, document.documentElement.scrollHeight]")
            if overflow != [WIDTH, HEIGHT]:
                raise RuntimeError(f"{name} overflows the viewport: {overflow}")
            result[name] = {"body": body, "steps": browser.evaluate(script, await_promise=True)}
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-offset-metrics-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP, no input, 1x, no network",
        "viewport": [WIDTH, HEIGHT],
        "page": PAGE,
        "record": ("[offsetParent id | 'body' | null, offsetLeft, offsetTop, offsetWidth, "
                   "offsetHeight]"),
        "scenarios": first,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
