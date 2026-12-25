#!/usr/bin/env python3
"""Generate the source images of the `draw-image-*` canvas traces.

The images are computed, not copied from anywhere:

- `opaque-8x6.png`: every pixel a different opaque colour, for upscaling;
- `alpha-12x10.png`: colours and alpha that both vary from pixel to pixel,
  fully transparent and fully opaque pixels included;
- `detail-64x48.png`: opaque rings and one-pixel stripes, for downscaling;
- `detail-alpha-50x37.png`: the same with varying alpha, and sides that do
  not halve evenly.

Usage:
  python3 tools/canvas/generate_trace_images.py \\
      tests/fidelity/fixtures/canvas-traces-v1/images
"""

import argparse
from pathlib import Path

from capture_canvas_traces import png_rgba


def opaque(x, y):
    return (37 * x + 11 * y) % 256, (200 - 23 * x + 41 * y) % 256, (90 * x * y + 17) % 256, 255


def alpha(x, y):
    a = (0, 255, 128, 40, 200)[(x + 2 * y) % 5]
    return (21 * x + 60) % 256, (25 * y + 9 * x) % 256, (255 - 20 * x) % 256, a


def detail(x, y):
    if x >= 40:
        return (240, 20, 60, 255) if x % 2 else (10, 220, 190, 255)
    ring = ((x - 18) ** 2 + (y - 22) ** 2) // 40 % 2
    return (250 - 3 * x, 30 + 4 * y, 40, 255) if ring else (20, 60 + 2 * x, 250 - 4 * y, 255)


def detail_alpha(x, y):
    r, g, b, _ = detail(x, y)
    return r, g, b, (x * 5 + y * 3) % 256


IMAGES = {
    "opaque-8x6.png": (8, 6, opaque),
    "alpha-12x10.png": (12, 10, alpha),
    "detail-64x48.png": (64, 48, detail),
    "detail-alpha-50x37.png": (50, 37, detail_alpha),
}


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    args.directory.mkdir(parents=True, exist_ok=True)
    for name, (width, height, pixel) in IMAGES.items():
        rgba = bytes(v for y in range(height) for x in range(width) for v in pixel(x, y))
        (args.directory / name).write_bytes(png_rgba(width, height, rgba))


if __name__ == "__main__":
    main()
