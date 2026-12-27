#!/usr/bin/env python3
"""Capture what pinned Chromium 147's 2D canvas does with its sources.

One result, tests/fidelity/fixtures/canvas-sources-v1/chromium-linux.json:

- images: the PNG and SVG files, generated here, that the draws use.
- draws: the pixels of each script in DRAWS, on a software canvas.
- states: the error `drawImage` and `createPattern` throw for an `<img>` with
  no picture, a broken one, one that is still loading, and other elements.
- fonts: `ctx.font` after a relative size, on a canvas whose own font size is
  20px in a document whose root's is 16px.
- blobs: the type of a `toBlob` and `toDataURL` result.

    python3 tools/canvas/capture_canvas_sources.py --chrome <chrome>
    ... --check   fails unless a recapture matches the committed oracle
"""

from __future__ import annotations

import argparse
import base64
import importlib.util
import json
from pathlib import Path
import struct
import tempfile
import zlib

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests/fidelity/fixtures/canvas-sources-v1/chromium-linux.json"

SVG = '<svg xmlns="http://www.w3.org/2000/svg" {}>{}</svg>'
RECTS = ('<rect x="0" y="0" width="5" height="6" fill="#ff0000"/>'
         '<rect x="3" y="2" width="5" height="3" fill="#0000ff"/>')

# (canvas width, canvas height, script). `ctx` is a fresh context and the
# images are named variables.
DRAWS = {
    "pattern-tiny": (16, 8, "ctx.fillStyle = ctx.createPattern(strip, 'repeat');"
                            "ctx.scale(0.4, 0.4); ctx.fillRect(0, 0, 40, 20)"),
    "pattern-tiny-stroke": (16, 8, "ctx.strokeStyle = ctx.createPattern(strip, 'repeat');"
                                   "ctx.scale(0.4, 0.4); ctx.lineWidth = 9;"
                                   "ctx.strokeRect(10, 6, 20, 8)"),
    "pattern-tiny-copy": (16, 8, "ctx.fillStyle = '#0f0'; ctx.fillRect(0, 0, 16, 8);"
                                 "ctx.fillStyle = ctx.createPattern(strip, 'repeat');"
                                 "ctx.globalCompositeOperation = 'copy';"
                                 "ctx.scale(0.4, 0.4); ctx.fillRect(0, 0, 20, 10)"),
    "pattern-tiny-shadow": (16, 8, "ctx.fillStyle = ctx.createPattern(strip, 'repeat');"
                                   "ctx.shadowColor = '#0f0'; ctx.shadowOffsetX = 4;"
                                   "ctx.scale(0.4, 0.4); ctx.fillRect(0, 0, 20, 10)"),
    "pattern-zero-transform": (16, 8, "const p = ctx.createPattern(strip, 'repeat');"
                                      "p.setTransform({a: 0, d: 0}); ctx.fillStyle = p;"
                                      "ctx.fillRect(0, 0, 16, 8)"),
    "canvas-pattern-zero-transform": (
        16, 8, "const c = document.createElement('canvas'); c.width = c.height = 4;"
               "const x = c.getContext('2d'); x.fillStyle = '#f0f'; x.fillRect(0, 0, 4, 4);"
               "const p = ctx.createPattern(c, 'repeat'); p.setTransform({a: 0, d: 0});"
               "ctx.fillStyle = p; ctx.fillRect(0, 0, 16, 8)"),
    "p3": (4, 2, "ctx.drawImage(p3, 0, 0)"),
    "p3-scaled": (8, 8, "ctx.drawImage(p3large, 0, 0, 8, 8)"),
    "p3-pattern": (8, 2, "ctx.fillStyle = ctx.createPattern(p3, 'repeat');"
                         "ctx.fillRect(0, 0, 8, 2)"),
    "gamma-neutral": (4, 2, "ctx.drawImage(gammaNeutral, 0, 0)"),
    "gamma-linear": (4, 2, "ctx.drawImage(gammaLinear, 0, 0)"),
    "svg": (12, 10, "ctx.drawImage(svg, 1, 1)"),
    "svg-scaled": (20, 20, "ctx.drawImage(svg, 1, 2, 17, 15)"),
    "svg-sub": (12, 10, "ctx.drawImage(svg, 2, 1, 4, 4, 1, 1, 8, 8)"),
    "svg-fraction": (12, 10, "ctx.drawImage(svg, 1.5, 1.25)"),
    "svg-alpha": (12, 10, "ctx.globalAlpha = 0.5; ctx.drawImage(svg, 1, 1)"),
    "svg-shadow": (16, 12, "ctx.shadowColor = '#0a0'; ctx.shadowOffsetX = 3;"
                           "ctx.shadowOffsetY = 2; ctx.drawImage(svg, 1, 1)"),
    "svg-copy": (12, 10, "ctx.fillRect(0, 0, 12, 10);"
                         "ctx.globalCompositeOperation = 'copy'; ctx.drawImage(svg, 1, 1)"),
    "svg-transform": (24, 20, "ctx.scale(2, 1.5); ctx.drawImage(svg, 1, 1)"),
    "svg-unsmoothed": (20, 20, "ctx.imageSmoothingEnabled = false;"
                               "ctx.drawImage(svg, 1, 2, 17, 15)"),
    "svg-pattern": (20, 14, "ctx.fillStyle = ctx.createPattern(svg, 'repeat');"
                            "ctx.fillRect(1, 1, 18, 12)"),
    "svg-pattern-scaled": (24, 20, "ctx.fillStyle = ctx.createPattern(svg, 'repeat');"
                                   "ctx.scale(2, 2); ctx.fillRect(0, 0, 12, 10)"),
    "svg-view-box": (20, 12, "ctx.drawImage(svgViewBox, 0, 0, 20, 12)"),
    "svg-width-only": (20, 20, "ctx.drawImage(svgWidth, 0, 0)"),
}

FONTS = [
    "700 2em serif", "600 1.5rem sans-serif", "italic 700 150%/2 serif", "bold 2em serif",
    "oblique 10deg 2em serif", "700 12px serif", "2em serif", "small-caps 100 .5em/3em serif",
]

RUN_JS = r"""
(async (images, draws, fonts) => {
  const loaded = {};
  for (const [name, [type, data]] of Object.entries(images)) {
    const image = new Image();
    image.src = `data:${type};base64,${data}`;
    await image.decode();
    loaded[name] = image;
  }
  const sizes = {};
  for (const [name, image] of Object.entries(loaded)) {
    sizes[name] = [image.naturalWidth, image.naturalHeight];
  }
  const pixels = {};
  for (const [name, [width, height, script]] of Object.entries(draws)) {
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d", {willReadFrequently: true});
    new Function("ctx", ...Object.keys(loaded), script)(ctx, ...Object.values(loaded));
    const data = ctx.getImageData(0, 0, width, height).data;
    pixels[name] = {width, height, rgba:
      Array.from(data, byte => byte.toString(16).padStart(2, "0")).join("")};
  }

  const context = document.createElement("canvas").getContext("2d");
  const attempt = call => {
    try {
      const value = call();
      return value === undefined || value === null ? String(value) : "object";
    } catch (error) {
      return error.name;
    }
  };
  const settled = image => new Promise(resolve => {
    image.onload = () => resolve(image);
    image.onerror = () => resolve(image);
  });
  const withSrc = src => {
    const image = new Image();
    image.src = src;
    return image;
  };
  const good = `data:image/png;base64,${images.p3[1]}`;
  const removed = await settled(withSrc(good));
  removed.removeAttribute("src");
  const emptied = await settled(withSrc(good));
  emptied.src = "";
  const zero = document.createElement("canvas");
  zero.width = 0;
  const elements = {
    no_src: new Image(),
    empty_src: withSrc(""),
    loading: withSrc(good + "#loading"),
    broken: await settled(withSrc("data:image/png;base64,AAAA")),
    broken_svg: await settled(withSrc("data:image/svg+xml,<svg")),
    src_removed: removed,
    src_emptied: emptied,
    zero_canvas: zero,
    div: document.createElement("div"),
  };
  const states = {};
  for (const [name, element] of Object.entries(elements)) {
    states[name] = {
      drawImage: attempt(() => context.drawImage(element, 0, 0)),
      createPattern: attempt(() => context.createPattern(element, "repeat")),
    };
  }

  document.documentElement.style.fontSize = "16px";
  const styled = document.createElement("canvas");
  styled.style.fontSize = "20px";
  document.documentElement.appendChild(styled);
  const text = styled.getContext("2d");
  const serialized = fonts.map(font => {
    text.font = "10px sans-serif";
    text.font = font;
    return [font, text.font];
  });

  const small = document.createElement("canvas");
  small.width = small.height = 2;
  const blobs = {};
  for (const type of ["image/png", "image/jpeg", "image/bogus", "IMAGE/PNG"]) {
    const blob = await new Promise(resolve => small.toBlob(resolve, type, 0.5));
    blobs[type] = [blob.type, small.toDataURL(type, 0.5).split(",")[0]];
  }
  blobs.empty = [String(await new Promise(resolve => zero.toBlob(resolve))), zero.toDataURL()];
  return JSON.stringify({sizes, draws: pixels, states, fonts: serialized, blobs});
})
"""


def chunk(kind: bytes, data: bytes) -> bytes:
    return (struct.pack(">I", len(data)) + kind + data
            + struct.pack(">I", zlib.crc32(kind + data)))


def png(width: int, height: int, rgba: bytes, extra: bytes = b"") -> bytes:
    """An RGBA PNG with `extra` chunks before its pixels."""
    rows = b"".join(b"\0" + rgba[y * width * 4:(y + 1) * width * 4] for y in range(height))
    return (b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
            + extra + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


def inverse(m):
    (a, b, c), (d, e, f), (g, h, i) = m
    det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)
    return [[(e * i - f * h) / det, (c * h - b * i) / det, (b * f - c * e) / det],
            [(f * g - d * i) / det, (a * i - c * g) / det, (c * d - a * f) / det],
            [(d * h - e * g) / det, (b * g - a * h) / det, (a * e - b * d) / det]]


def product(m, n):
    return [[sum(m[r][k] * n[k][c] for k in range(len(n))) for c in range(len(n[0]))]
            for r in range(3)]


def display_p3_profile() -> bytes:
    """A matrix/TRC ICC profile (ICC.1:2010) for Display P3: the P3 primaries,
    a D65 white adapted to D50 by the Bradford transform, and sRGB's curve."""
    def xyz(x, y):
        return [x / y, 1.0, (1 - x - y) / y]

    primaries = [xyz(0.680, 0.320), xyz(0.265, 0.690), xyz(0.150, 0.060)]
    columns = [[primaries[c][r] for c in range(3)] for r in range(3)]
    white = [[v] for v in xyz(0.3127, 0.3290)]
    scale = product(inverse(columns), white)
    to_xyz = [[columns[r][c] * scale[c][0] for c in range(3)] for r in range(3)]
    bradford = [[0.8951, 0.2664, -0.1614], [-0.7502, 1.7135, 0.0367], [0.0389, -0.0685, 1.0296]]
    d50 = [[0.9642], [1.0], [0.8249]]
    source, target = product(bradford, white), product(bradford, d50)
    gain = [[target[r][0] / source[r][0] if r == c else 0.0 for c in range(3)] for r in range(3)]
    adapted = product(product(product(inverse(bradford), gain), bradford), to_xyz)

    def fixed(value):
        return struct.pack(">i", round(value * 65536))

    def text(value):
        return b"mluc" + struct.pack(">IIIHHII", 0, 1, 12, 0x656E, 0x5553,
                                     len(value) * 2, 28) + value.encode("utf-16-be")

    curve = (b"para" + struct.pack(">IHH", 0, 3, 0)
             + b"".join(map(fixed, [2.4, 1 / 1.055, 0.055 / 1.055, 1 / 12.92, 0.04045])))
    tags = {b"desc": text("Test P3"), b"cprt": text("CC0"),
            b"wtpt": b"XYZ \0\0\0\0" + b"".join(fixed(v[0]) for v in d50)}
    for c, name in enumerate([b"rXYZ", b"gXYZ", b"bXYZ"]):
        tags[name] = b"XYZ \0\0\0\0" + b"".join(fixed(adapted[r][c]) for r in range(3))
    for name in [b"rTRC", b"gTRC", b"bTRC"]:
        tags[name] = curve
    table, body = struct.pack(">I", len(tags)), b""
    start = 128 + 4 + 12 * len(tags)
    for name, data in tags.items():
        data += b"\0" * (-len(data) % 4)
        table += name + struct.pack(">II", start + len(body), len(data))
        body += data
    size = start + len(body)
    header = (struct.pack(">I", size) + b"\0\0\0\0" + struct.pack(">I", 0x04000000)
              + b"mntrRGB XYZ " + struct.pack(">6H", 2025, 1, 1, 0, 0, 0) + b"acsp"
              + b"\0" * 28 + b"".join(fixed(v[0]) for v in d50))
    return header.ljust(128, b"\0") + table + body


def images() -> dict[str, tuple[str, bytes]]:
    colors = [(200, 100, 50, 255), (0, 255, 0, 255), (255, 0, 0, 255), (10, 20, 240, 255),
              (200, 100, 50, 128), (128, 128, 128, 255), (30, 200, 90, 64), (0, 0, 0, 0)]
    small = bytes(value for color in colors for value in color)
    large = bytes(value for y in range(32) for x in range(32)
                  for value in (x * 8, y * 8, 255 - x * 4 - y * 4, 255))
    profile = chunk(b"iCCP", b"p3\0\0" + zlib.compress(display_p3_profile()))

    def svg(attributes):
        return "image/svg+xml", SVG.format(attributes, RECTS).encode()

    return {
        "strip": ("image/png", png(1, 64, bytes((0, 0, 255, 255)) * 64)),
        "p3": ("image/png", png(4, 2, small, profile)),
        "p3large": ("image/png", png(32, 32, large, profile)),
        "gammaNeutral": ("image/png", png(4, 2, small, chunk(b"gAMA", struct.pack(">I", 45455)))),
        "gammaLinear": ("image/png", png(4, 2, small, chunk(b"gAMA", struct.pack(">I", 100000)))),
        "svg": svg('width="8" height="6"'),
        "svgViewBox": svg('viewBox="0 0 8 6"'),
        "svgWidth": svg('width="16" viewBox="0 0 8 6"'),
    }


def load_module(path: Path, name: str):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def capture(chrome: Path) -> dict:
    accountability = load_module(
        ROOT / "tools/accountability/run_all_pixel_comparisons.py", "run_all_pixel_comparisons"
    )
    traces = load_module(ROOT / "tools/canvas/capture_canvas_traces.py", "capture_canvas_traces")
    files = {name: (kind, base64.b64encode(data).decode("ascii"))
             for name, (kind, data) in images().items()}
    arguments = ", ".join(map(json.dumps, [files, DRAWS, FONTS]))
    with tempfile.TemporaryDirectory(
        prefix="div-canvas-sources-", ignore_cleanup_errors=True
    ) as profile:
        process, client = traces.start_chrome(accountability, str(chrome), profile, "linux")
        try:
            version = traces.version(client)
            if version != traces.CHROMIUM_VERSION:
                raise SystemExit(f"expected Chromium {traces.CHROMIUM_VERSION}, found {version!r}")
            reply = client.command("Runtime.evaluate", {
                "expression": f"({RUN_JS.strip()})({arguments})",
                "returnByValue": True, "awaitPromise": True,
            })
            if "exceptionDetails" in reply:
                raise SystemExit(json.dumps(reply["exceptionDetails"])[:2000])
        finally:
            accountability._close_chromium_client(client)
            accountability._stop_chromium_process(process)
    result = json.loads(reply["result"]["value"])
    return {"chromium": version, "platform": "linux",
            "images": {name: list(file) for name, file in files.items()}, **result}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--check", action="store_true", help="fail unless a recapture matches")
    args = parser.parse_args()
    first, second = (json.dumps(capture(args.chrome), indent=1) + "\n" for _ in range(2))
    if first != second:
        raise SystemExit("two captures disagree")
    if args.check:
        if OUTPUT.read_text(encoding="utf-8") != first:
            raise SystemExit("the recapture differs from the committed oracle")
    else:
        OUTPUT.parent.mkdir(parents=True, exist_ok=True)
        OUTPUT.write_text(first, encoding="utf-8", newline="\n")
    print(f"{len(DRAWS)} draws")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
