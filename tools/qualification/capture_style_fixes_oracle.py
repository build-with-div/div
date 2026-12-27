#!/usr/bin/env python3
"""Capture two things of pinned Chromium 147 that Div's style tests check.

* `line_widths`: the computed `border-*-width`, `outline-width` and
  `column-rule-width` of fractional lengths at several device scales.
* `frames`: HTML boxes with `clip-path: url(#id)` and `mask: url(#id)`, as PNG
  files, at device scales 1 and 2.

It launches Chrome as `capture_device_pixel_boxes_oracle.py` does, in a
network namespace whose only interface is loopback, and captures twice:

    unshare --user --map-root-user --net sh -c 'ip link set lo up && exec \\
        python3 tools/qualification/capture_style_fixes_oracle.py --chrome ...'

The browser profiles and pages stay in the system's temporary folder.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import urllib.request

import capture_device_pixel_boxes_oracle as boxes

FIXTURES = boxes.ROOT / "tests/fidelity/fixtures/style-fixes-v1"
WIDTHS = ("0px", "0.1px", "0.5px", "0.8px", "1px", "1.2px", "1.5px", "1.9px", "2.5px",
          "3.4px", "0.05em", "thin", "medium", "thick")
LINES = ("border-top-width", "border-left-width", "outline-width", "column-rule-width")
LINE_SCALES = (1.0, 1.25, 1.5, 2.0, 3.0)
FRAME_SCALES = (1.0, 2.0)
SIZE = (200, 160)

MEASURE = """(() => {
  const out = {};
  for (const width of %s) {
    const e = document.createElement("div");
    e.style.cssText = "font-size:16px;border-style:solid;outline-style:solid;" +
      "column-rule-style:solid;width:10px;height:10px;" +
      %s.map(name => name + ":" + width).join(";");
    document.body.append(e);
    const inner = document.createElement("div");
    inner.style.cssText = "border-style:solid;border-width:inherit;width:10px;height:10px";
    e.append(inner);
    const s = getComputedStyle(e);
    out[width] = [%s.map(name => s.getPropertyValue(name)),
                  e.getBoundingClientRect().width - 10,
                  getComputedStyle(inner).borderTopWidth];
  }
  return out;
})()""" % (json.dumps(WIDTHS), json.dumps(LINES), json.dumps(LINES))

DEFS = """<svg width="0" height="0" style="position:absolute"><defs>
<clipPath id="user"><rect x="10" y="5" width="40" height="30"/></clipPath>
<clipPath id="unit" clipPathUnits="objectBoundingBox"><rect x="0.25" y="0.5" width="0.5" height="0.5"/></clipPath>
<clipPath id="nested"><rect x="0" y="0" width="60" height="60" clip-path="url(#user)"/></clipPath>
<clipPath id="all"><rect x="0" y="0" width="200" height="160"/></clipPath>
<clipPath id="empty"></clipPath>
<mask id="white"><rect x="10" y="10" width="50" height="30" fill="white"/></mask>
<mask id="gray"><rect x="0" y="0" width="100" height="100" fill="#808080"/></mask>
<mask id="alpha" style="mask-type:alpha"><rect x="10" y="10" width="50" height="30" fill="black"/></mask>
<mask id="share" maskUnits="objectBoundingBox" maskContentUnits="objectBoundingBox" x="0" y="0" width="1" height="1"><rect x="0.25" y="0.25" width="0.5" height="0.5" fill="white"/></mask>
<mask id="wide"><rect x="-100" y="-100" width="400" height="400" fill="white"/></mask>
<rect id="shape" width="20" height="20"/></defs></svg>"""
BOX = ('<div style="position:absolute;left:30px;top:20px;width:80px;height:60px;'
       'padding:4px;border:6px solid blue;background:lime;{style}">{inner}</div>')
CHILD = '<div style="width:120px;height:100px;background:red;margin:20px 0 0 30px"></div>'
SVG = ('<svg width="80" height="60" style="position:absolute;left:30px;top:20px;'
       'background:lime;{style}"><rect width="30" height="60" fill="red"/></svg>')


def box(style: str, inner: str = CHILD) -> str:
    return DEFS + BOX.format(style=style, inner=inner)


FRAMES = {
    "clip-user": box("clip-path:url(#user)"),
    "clip-unit": box("clip-path:url(#unit)"),
    "clip-nested": box("clip-path:url(#nested)"),
    "clip-empty": box("clip-path:url(#empty)"),
    "clip-missing": box("clip-path:url(#nothing)"),
    "clip-wrong-element": box("clip-path:url(#shape)"),
    "clip-opacity": box("clip-path:url(#user);opacity:0.5"),
    "clip-stacking": DEFS + '<div style="width:80px;height:60px;background:lime;'
        'clip-path:url(#all)"><div style="position:relative;z-index:-1;width:120px;'
        'height:40px;background:red"></div></div>',
    "clip-containing-block": box(
        "clip-path:url(#user);position:static;margin:20px",
        '<div style="position:absolute;left:0;top:0;width:35px;height:30px;background:red"></div>'),
    "clip-svg": DEFS + SVG.format(style="clip-path:url(#user)"),
    "mask-white": box("mask:url(#white)"),
    "mask-gray": box("mask:url(#gray)"),
    "mask-alpha": box("mask-image:url(#alpha)"),
    "mask-share": box("mask:url(#share)"),
    "mask-region": box("mask:url(#wide)"),
    "mask-missing": box("mask:url(#nothing)"),
    "mask-wrong-element": box("mask:url(#shape)"),
    "mask-and-clip": box("mask:url(#white);clip-path:url(#user)"),
    "mask-svg": DEFS + SVG.format(style="mask:url(#white)"),
}


def capture(chrome: Path, scale: float, directory: Path) -> tuple[dict, dict]:
    spec = importlib.util.spec_from_file_location("run_all_pixel_comparisons", boxes.HARNESS)
    h = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(h)
    flags, _ = h.device_scale_launch(*SIZE, scale)
    profile = tempfile.mkdtemp(prefix="div-style-fixes-")
    process = subprocess.Popen(
        [str(chrome), "--headless", "--disable-gpu", "--no-sandbox", "--no-first-run",
         "--no-default-browser-check", "--disable-background-networking",
         "--disable-component-update", "--remote-debugging-port=0",
         f"--user-data-dir={profile}", *flags, "about:blank"],
        env=h.chrome_environment(str(chrome.parent), use_ahem_noaa=True, use_real_font=False),
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    client, frames = None, {}
    try:
        port = h._wait_for_devtools_endpoint(profile, process, timeout=30)
        client = h._CdpWebSocket(h._page_websocket_url(port, timeout=30))

        def evaluate(expression: str):
            answer = client.command("Runtime.evaluate", {
                "expression": expression, "awaitPromise": True, "returnByValue": True})
            if "exceptionDetails" in answer:
                raise RuntimeError(json.dumps(answer["exceptionDetails"])[:800])
            return answer["result"].get("value")

        def load(name: str, body: str) -> None:
            _, override = h.device_scale_launch(*SIZE, scale)
            client.command("Emulation.setDeviceMetricsOverride", override)
            page = directory / f"{name}.html"
            page.write_text(boxes.PAGE.replace("{body}", body), encoding="utf-8")
            url = "file:" + urllib.request.pathname2url(str(page.resolve()))
            client.command("Page.navigate", {"url": url})
            evaluate("new Promise(done => { if (document.readyState === 'complete') done(); "
                     "else addEventListener('load', done, {once: true}); }).then(() => new Promise("
                     "done => requestAnimationFrame(() => requestAnimationFrame(() => done(0)))))")
            view = evaluate("[location.href, innerWidth, innerHeight, devicePixelRatio]")
            if not view[0].endswith(f"/{name}.html") or view[1:] != [*SIZE, scale]:
                raise RuntimeError(f"{name}: the page or viewport is wrong: {view}")

        client.command("Page.enable")
        product = client.command("Browser.getVersion").get("product", "")
        if boxes.CHROMIUM_VERSION not in product:
            raise SystemExit(f"unexpected browser version: {product}")
        load("widths", "")
        widths = evaluate(MEASURE)
        if scale in FRAME_SCALES:
            for name, body in FRAMES.items():
                load(name, body)
                shot = client.command("Page.captureScreenshot", {"format": "png"})
                frames[f"{name}@{scale:g}"] = base64.b64decode(shot["data"])
    finally:
        if client is not None:
            h._close_chromium_client(client)
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        process.wait(timeout=10)
    return widths, frames


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES)
    args = parser.parse_args()
    boxes.only_loopback()
    widths, frames = {}, {}
    directory = Path(tempfile.mkdtemp(prefix="div-style-fixes-pages-"))
    for scale in LINE_SCALES:
        pair = [capture(args.chrome, scale, directory) for _ in range(2)]
        if pair[0] != pair[1]:
            raise RuntimeError(f"the two captures at {scale} differ")
        widths[f"{scale:g}"] = pair[0][0]
        frames.update(pair[0][1])
    args.output.mkdir(parents=True, exist_ok=True)
    for name, png in frames.items():
        (args.output / f"{name}.png").write_bytes(png)
    document = {
        "chromium": boxes.CHROMIUM_VERSION, "platform": "linux",
        "method": "headless CDP, --force-device-scale-factor above 1, two equal captures",
        "sha256": {"chrome": boxes.sha256(args.chrome), "script": boxes.sha256(Path(__file__))},
        "size": SIZE, "lines": LINES, "line_widths": widths, "pages": FRAMES,
        "frames": {name: hashlib.sha256(png).hexdigest() for name, png in frames.items()},
    }
    (args.output / "chromium-linux.json").write_text(
        json.dumps(document, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {len(frames)} frames to {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
