#!/usr/bin/env python3
"""Capture pinned Chromium 147's block sizes under `aspect-ratio` with each `box-sizing`.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_aspect_ratio_box_sizing_oracle.py [--chrome PATH]

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 800x600
and 1x (`oracle_browsers.LinuxBrowser`), with no input and no text.

Each case is one block `#b` (`display: block`, `padding: 10px`,
`border: 5px solid`) as the only child of a 400 px wide block container at
(10, 10), with `box-sizing` `border-box` or `content-box`, `aspect-ratio`
of each `RATIOS` value, and each sizing of `SIZINGS`. The record is
`#b.getBoundingClientRect()` relative to the container, [x, y, w, h], and
`getComputedStyle(#b)`'s `width`, `height` and `aspectRatio` (as
`computed_aspect_ratio`). The capture runs twice and the
two runs must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import oracle_browsers as ob  # noqa: E402

NAME = "aspect-ratio-box-sizing-v1"
WIDTH, HEIGHT = 800, 600
BOX_SIZINGS = ("border-box", "content-box")
RATIOS = ("2/1", "auto 2/1", "2/1 auto", "auto", "1.5", "0.3333/1")
TALL = '<div style="height:200px"></div>'
SIZINGS = {
    "width": ("width:200px;height:auto", ""),
    "height": ("height:100px", ""),
    "height-auto-width-auto": ("", ""),
    "width-min-height": ("width:200px;min-height:150px", ""),
    "width-max-height": ("width:200px;max-height:50px", ""),
    "width-min-height-0": ("width:200px;min-height:0", ""),
    "height-min-width": ("height:100px;min-width:300px", ""),
    "height-max-width": ("height:100px;max-width:100px", ""),
    "width-max-width": ("width:200px;max-width:150px", ""),
    "width-min-width": ("width:200px;min-width:250px", ""),
    "height-min-height": ("height:50px;min-height:80px", ""),
    "height-max-height": ("height:100px;max-height:60px", ""),
    "width-height": ("width:200px;height:50px", ""),
    "width-percent": ("width:50%", ""),
    "width-tall-content": ("width:200px", TALL),
    "width-tall-content-min-height-0": ("width:200px;min-height:0", TALL),
    "width-tall-content-overflow-hidden": ("width:200px;overflow:hidden", TALL),
    "width-max-height-percent": ("width:200px;max-height:20%", ""),
    "width-min-height-fit-content": ("width:200px;min-height:fit-content", TALL),
    "fit-content-width": ("width:fit-content", ""),
}


def cases() -> list[dict]:
    out = []
    for box in BOX_SIZINGS:
        for ratio in RATIOS:
            for name, (style, content) in SIZINGS.items():
                full = (f"display:block;box-sizing:{box};aspect-ratio:{ratio};padding:10px;"
                        f"border:5px solid black;{style}")
                html = ('<div id=cb style="position:absolute;left:10px;top:10px;width:400px;'
                        f'height:500px"><div id=b style="{full}">{content}</div></div>')
                out.append({"box_sizing": box, "aspect_ratio": ratio, "sizing": name, "style": full,
                            "html": html})
    return out


PAGE = """<!doctype html><meta charset=utf-8><style>
html, body { margin: 0 }
</style><body><div id=slot></div><script>
window.show = (html) => {
  document.getElementById('slot').innerHTML = html;
  const cb = document.getElementById('cb'), b = document.getElementById('b');
  const o = cb.getBoundingClientRect(), r = b.getBoundingClientRect(), cs = getComputedStyle(b);
  return {rect: [r.left - o.left, r.top - o.top, r.width, r.height], width: cs.width,
          height: cs.height, computed_aspect_ratio: cs.aspectRatio};
};
</script>"""


def measure(browser) -> list:
    return [browser.evaluate(f"show({json.dumps(c['html'])})") for c in cases()]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ob.add_arguments(parser, NAME)
    args = parser.parse_args()
    result = ob.run_twice(args, PAGE, WIDTH, HEIGHT, measure)
    document = {
        **ob.platform_fields(args, result["version"]),
        "method": f"headless CDP at {WIDTH}x{HEIGHT} and 1x, no input, no network",
        "page": PAGE,
        "record": "rect = #b getBoundingClientRect minus the 400x500 container's origin [x, y, w, h]; "
                  "width/height/computed_aspect_ratio = getComputedStyle(#b); the container is 400 px wide "
                  "and 500 px high",
        "results": [{**c, **r} for c, r in zip(cases(), result["data"])],
    }
    output = ob.output_path(args, NAME)
    ob.write_fixture(output, document)
    print(f"wrote {output} ({len(document['results'])} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
