#!/usr/bin/env python3
"""Capture pinned Chromium 147 for SVG's `<image>` and `<foreignObject>`.

`tests/fidelity/fixtures/svg-embedded-v1/cases.json` holds the markup of each
case. This script makes the pictures the cases name (`quads.png`,
`photo.png` and SVG files) and captures, per device scale,
`<case>@<scale>.png`, and in `chromium-linux.json`:

- `rects`: `getBoundingClientRect` of every element with an id;
- `hits`: the id of `elementFromPoint`, or of its nearest ancestor with one,
  every 10 pixels;
- `focusable`: the ids of the elements that take focus from a script;
- `buttons`: the names of the buttons in the accessibility tree;
- `events`: which of `load` and `error` each `image` fired.

The files come from a server of this script on loopback. Run it in a network
namespace whose only interface is loopback: `unshare --user --map-root-user
--net`, then bring `lo` up. Everything is captured twice and must match.
`crates/divui/tests/svg_embedded.rs` reads the files. With `--fixtures
svg-viewport-v1` the cases are what an outer `svg` clips, for
`crates/divui/tests/svg_viewport.rs`.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import re
import struct
import sys
import threading
import zlib

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fidelity/fixtures"
AHEM = ROOT / "crates/div-text/fonts/Ahem.ttf"
SCALES = ["1", "1.25", "2"]


def png(width: int, height: int, color) -> bytes:
    def chunk(kind: bytes, data: bytes) -> bytes:
        return (struct.pack(">I", len(data)) + kind + data
                + struct.pack(">I", zlib.crc32(kind + data)))
    rows = b"".join(b"\0" + b"".join(bytes(color(x, y)) for x in range(width))
                    for y in range(height))
    return (b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))


def quads(x: int, y: int) -> tuple[int, int, int]:
    return [[(220, 20, 60), (0, 128, 0)], [(30, 60, 220), (250, 200, 0)]][y >= 10][x >= 20]


PICTURES = {
    "quads.png": png(40, 20, quads),
    "photo.png": png(96, 64, lambda x, y: (x * 5 % 256, y * 7 % 256, (x * y) % 256)),
    "ratio.svg": b"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 40 20'>"
                 b"<rect width='40' height='20' fill='#07c'/>"
                 b"<circle cx='10' cy='10' r='8' fill='#fc0'/></svg>",
    "sized.svg": b"<svg xmlns='http://www.w3.org/2000/svg' width='40' height='20'>"
                 b"<rect width='40' height='20' fill='#07c'/>"
                 b"<circle cx='10' cy='10' r='8' fill='#fc0'/></svg>",
}
for name, attributes in {
    "both.svg": "width='40' height='20' viewBox='0 0 40 20'",
    "square-view.svg": "width='40' height='20' viewBox='0 0 20 20'",
    "loose.svg": "viewBox='0 0 40 20' preserveAspectRatio='none'",
    "wide.svg": "width='40' viewBox='0 0 40 20'",
    "plain.svg": "",
}.items():
    PICTURES[name] = PICTURES["sized.svg"].replace(b"width='40' height='20'", attributes.encode(), 1)


# What a file may load: a `data:` URL, and no other.
PICTURES["nested.svg"] = (
    b"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 40 20'><rect width='40' height='20' "
    b"fill='#07c'/><image href='data:image/png;base64," + base64.b64encode(PICTURES["quads.png"])
    + b"' x='2' y='2' width='24' height='12'/><image href='/quads.png' x='28' y='2' width='10' "
    b"height='5'/></svg>")


def page(cases: dict, markup: str) -> str:
    return ("<!DOCTYPE html><style>@font-face{font-family:Ahem;src:url(/ahem.ttf)}"
            f"{cases['style']}</style><body>{markup}")


class Handler(BaseHTTPRequestHandler):
    cases: dict = {}

    def do_GET(self):  # noqa: N802
        name = self.path.strip("/")
        if name in PICTURES:
            kind = "image/svg+xml" if name.endswith(".svg") else "image/png"
            status, body = 200, PICTURES[name]
        elif name == "ahem.ttf":
            status, kind, body = 200, "font/ttf", AHEM.read_bytes()
        elif name.startswith("case/"):
            markup = self.cases["cases"][name.removeprefix("case/")]
            # A listener on the element: Chromium sends an SVG element's `load`
            # to no other.
            markup = re.sub(
                r'<image id="(\w)"',
                lambda image: image[0] + "".join(
                    f""" on{kind}="heard.{image[1]} = '{kind}'\"""" for kind in ("load", "error")
                ),
                markup,
            )
            status, kind, body = 200, "text/html", page(self.cases, markup).encode()
        else:
            status, kind, body = 404, "text/plain", b"none"
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_arguments):
        pass


LISTEN = "window.heard = {};"

READ = """
(async () => {
  await document.fonts.load('10px Ahem');
  await new Promise(done => setTimeout(done, 100));
  await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
  const round = value => Math.round(value * 1000) / 1000;
  const rects = {};
  for (const element of document.querySelectorAll('[id]')) {
    const {x, y, width, height} = element.getBoundingClientRect();
    rects[element.id] = [x, y, width, height].map(round);
  }
  const hits = [];
  for (let y = 5; y < innerHeight; y += 10) {
    const row = [];
    for (let x = 5; x < innerWidth; x += 10)
      row.push(document.elementFromPoint(x, y)?.closest('[id]')?.id ?? '');
    hits.push(row);
  }
  return {rects, hits, events: window.heard};
})()
"""

FOCUS = """
[...document.querySelectorAll('[id]')].filter(element => {
  element.focus();
  return document.activeElement === element;
}).map(element => element.id)
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--fixtures", default="svg-embedded-v1", help="the folder with the cases")
    parser.add_argument("--output", type=Path, help="default: that folder")
    args = parser.parse_args()
    folder = FIXTURES / args.fixtures
    args.output = args.output or folder
    text = (folder / "cases.json").read_bytes()
    Handler.cases = cases = json.loads(text)
    width, height = cases["viewport"]
    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    server.daemon_threads = True
    threading.Thread(target=server.serve_forever, daemon=True).start()
    origin = f"http://127.0.0.1:{server.server_port}"

    def capture(scale: str) -> tuple[dict, dict]:
        browser = offsets.LinuxChrome(args.chrome)
        launch = browser.harness.device_scale_launch
        browser.harness.device_scale_launch = lambda *_: launch(width, height, float(scale))
        records, shots = {}, {}
        with browser:
            command = browser.client.command
            command("Page.addScriptToEvaluateOnNewDocument", {"source": LISTEN})
            for name in cases["cases"]:
                url = f"{origin}/case/{name}"
                command("Page.navigate", {"url": url})
                browser.evaluate(
                    "new Promise(done => { const wait = () => document.readyState === 'complete' "
                    f"&& location.href === {json.dumps(url)} ? done() : setTimeout(wait, 10);"
                    " wait() })", await_promise=True)
                if browser.evaluate("[innerWidth, innerHeight, devicePixelRatio]") != [
                        width, height, float(scale)]:
                    raise RuntimeError("the viewport is not the one asked for")
                records[name] = browser.evaluate(READ, await_promise=True)
                shot = command("Page.captureScreenshot", {"format": "png"})
                shots[name] = base64.b64decode(shot["data"])
                records[name]["focusable"] = browser.evaluate(FOCUS)
                nodes = command("Accessibility.getFullAXTree")["nodes"]
                records[name]["buttons"] = [
                    node["name"]["value"] for node in nodes
                    if not node["ignored"] and node["role"]["value"] == "button"]
        return records, shots

    pictures: dict[str, bytes] = {}
    record: dict = {"chromium": offsets.CHROMIUM_VERSION, "platform": "linux",
                    "cases_sha256": hashlib.sha256(text).hexdigest(), "scales": SCALES}
    for scale in SCALES:
        first, second = capture(scale), capture(scale)
        for name in cases["cases"]:
            if first[0][name] != second[0][name] or first[1][name] != second[1][name]:
                raise RuntimeError(f"two captures of {name} at {scale} differ")
            pictures[f"{name}@{scale}.png"] = first[1][name]
        if scale == "1":
            record["records"] = first[0]
    used = {name: body for name, body in PICTURES.items() if f"/{name}" in text.decode()}
    for name, body in {**used, **pictures}.items():
        (args.output / name).write_bytes(body)
    text = json.dumps(record, separators=(",", ":")).replace('},"', '},\n"') + "\n"
    (args.output / "chromium-linux.json").write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {len(pictures)} pictures to {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
