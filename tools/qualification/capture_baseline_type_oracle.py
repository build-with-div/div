#!/usr/bin/env python3
"""Capture where pinned Chromium 147 places inline content on a line in each writing mode.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_baseline_type_oracle.py [--chrome PATH]

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 600x400
and 1x (`oracle_browsers.LinuxBrowser`), with no input and no network, in
the default font (no `font-family` anywhere; the fixture records the
platform fonts Chrome used for the text).

For each `writing-mode` in `WRITING_MODES` crossed with each
`text-orientation` in `ORIENTATIONS`, the block `#line` (at (10, 10),
`font-size: 16px`, `line-height: normal`, white-space nowrap) holds one line:

- `#t`: a `<span>` with the text "Hg";
- `#ib`: an empty `display: inline-block` of 20x30 px (no in-flow content);
- `#ibt`: a `display: inline-block` holding the text "Ab";
- `#img`: an `<img>` of a 1x1 data: PNG with `width=24 height=12`.

The record holds `getBoundingClientRect()` of `#line` (the block, which is
one line box) and each element, as [x, y, width, height] relative to the
viewport, and `CSS.getPlatformFontsForNode` for `#t` and `#ibt`. The capture
runs twice and the two runs must match.
"""

from __future__ import annotations

import argparse
import base64
import json
from pathlib import Path
import struct
import sys
import zlib

sys.path.insert(0, str(Path(__file__).resolve().parent))
import oracle_browsers as ob  # noqa: E402

NAME = "baseline-type-v1"
WIDTH, HEIGHT = 600, 400
WRITING_MODES = ("horizontal-tb", "vertical-rl", "vertical-lr", "sideways-rl", "sideways-lr")
ORIENTATIONS = ("mixed", "upright", "sideways")
IDS = ("line", "t", "ib", "ibt", "img")


def png_1x1() -> str:
    """A 1x1 opaque red PNG as a data: URL, built byte for byte here."""
    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    raw = (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 1, 1, 8, 2, 0, 0, 0))
           + chunk(b"IDAT", zlib.compress(b"\x00\xff\x00\x00", 9)) + chunk(b"IEND", b""))
    return "data:image/png;base64," + base64.b64encode(raw).decode("ascii")


def line_html(mode: str, orientation: str) -> str:
    return (f'<div id=line style="position:absolute;left:10px;top:10px;writing-mode:{mode};'
            f'text-orientation:{orientation};font-size:16px;line-height:normal;white-space:nowrap">'
            '<span id=t>Hg</span><span id=ib style="display:inline-block;width:20px;height:30px;'
            'background:green"></span><span id=ibt style="display:inline-block">Ab</span>'
            f'<img id=img width=24 height=12 src="{png_1x1()}"></div>')


def cases() -> list[tuple[str, str]]:
    return [(mode, orientation) for mode in WRITING_MODES for orientation in ORIENTATIONS]


PAGE = """<!doctype html><meta charset=utf-8><style>
html, body { margin: 0 }
</style><body><div id=slot></div><script>
const frames = () => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
window.show = async (html, ids) => {
  document.getElementById('slot').innerHTML = html;
  await document.getElementById('img').decode();
  await document.fonts.ready;
  await frames();
  const line = document.getElementById('line'), cs = getComputedStyle(line);
  const out = {computed: {writing_mode: cs.writingMode, text_orientation: cs.textOrientation,
                          font_family: cs.fontFamily}};
  for (const id of ids) {
    const r = document.getElementById(id).getBoundingClientRect();
    out[id] = [r.left, r.top, r.width, r.height];
  }
  return out;
};
</script>"""


def measure(browser) -> list:
    out = []
    for mode, orientation in cases():
        info = browser.evaluate(f"show({json.dumps(line_html(mode, orientation))}, {json.dumps(IDS)})",
                                await_promise=True)
        info["fonts_t"] = browser.platform_fonts("#t")
        info["fonts_ibt"] = browser.platform_fonts("#ibt")
        out.append(info)
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ob.add_arguments(parser, NAME)
    args = parser.parse_args()
    result = ob.run_twice(args, PAGE, WIDTH, HEIGHT, measure)
    document = {
        **ob.platform_fields(args, result["version"]),
        "method": f"headless CDP at {WIDTH}x{HEIGHT} and 1x, no input, no network, default font",
        "page": PAGE,
        "record": "computed = #line's computed writing-mode, text-orientation and font-family; "
                  "line/t/ib/ibt/img = getBoundingClientRect [x, y, w, h] in the viewport; "
                  "fonts_t/fonts_ibt = CSS.getPlatformFontsForNode",
        "results": [{"writing_mode": mode, "text_orientation": orientation,
                     "html": line_html(mode, orientation), **r}
                    for (mode, orientation), r in zip(cases(), result["data"])],
    }
    output = ob.output_path(args, NAME)
    ob.write_fixture(output, document)
    print(f"wrote {output} ({len(document['results'])} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
