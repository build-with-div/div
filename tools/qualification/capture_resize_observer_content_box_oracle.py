#!/usr/bin/env python3
"""Capture pinned Chromium 147 ResizeObserver boxes where the content box clamps at zero.

On Linux run it in a network namespace whose only interface is loopback,
which CDP needs (`unshare --user --map-root-user --net`, bring `lo` up);
on Windows run it with Windows Python, which launches the pinned Windows
build through `windows_chrome.WindowsChrome` (classic scrollbars):

    python3 tools/qualification/capture_resize_observer_content_box_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300,
at device scales 1 and 1.25 (real zoom, `--force-device-scale-factor`),
through `scaled_capture.Browser`. There is no input and no text. Each case
is one element `#t` (sometimes with a child `#c`), set as the innerHTML of
`#host`, an absolutely positioned box at (10, 10). A fresh ResizeObserver
observes `#t` (box `content-box`) and the case records its first entry.

Cases cover borders and padding larger than a `border-box` size, the same
with `overflow: scroll` and `overflow: auto` (overflowing and not), so the
scrollbar takes more than is left, `scrollbar-gutter: stable` and
`stable both-edges` with `overflow: hidden` and `auto`, in `ltr`, `rtl`,
`vertical-rl` and `vertical-lr`, plus boxes that do not clamp for contrast.

Each record holds:

- `content_rect`: the entry's `contentRect` as [x, y, width, height];
- `content_box`, `border_box`, `device_pixel_content_box`: the entry's
  sizes as [inlineSize, blockSize];
- `client`: [clientLeft, clientTop, clientWidth, clientHeight];
- `offset`: [offsetWidth, offsetHeight];
- `computed`: `getComputedStyle()` width and height.

`resize-observer-root-v1` covers only the root element. The capture runs
twice, each run with fresh browsers, and the two runs must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import scaled_capture  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fidelity/fixtures/resize-observer-content-box-v1"
WIDTH, HEIGHT = 400, 300
SCALES = (1.0, 1.25)

PAGE = """<!doctype html><meta charset=utf-8><style>
html, body { margin: 0 }
#host { position: absolute; left: 10px; top: 10px }
#t { background: rgba(0, 0, 0, 0.1); border-style: solid; border-color: black }
</style><body><div id=host></div><script>
window.measure = html => new Promise(resolve => {
  const host = document.getElementById('host');
  host.innerHTML = html;
  const t = document.getElementById('t');
  const observer = new ResizeObserver(entries => {
    observer.disconnect();
    const entry = entries[0];
    const size = list => [list[0].inlineSize, list[0].blockSize];
    const r = entry.contentRect;
    const cs = getComputedStyle(t);
    resolve({
      content_rect: [r.x, r.y, r.width, r.height],
      content_box: size(entry.contentBoxSize),
      border_box: size(entry.borderBoxSize),
      device_pixel_content_box: size(entry.devicePixelContentBoxSize),
      client: [t.clientLeft, t.clientTop, t.clientWidth, t.clientHeight],
      offset: [t.offsetWidth, t.offsetHeight],
      computed: [cs.width, cs.height],
    });
  });
  observer.observe(t);
});
</script>"""

MODES = (
    ("ltr", ""),
    ("rtl", "direction:rtl;"),
    ("vertical-rl", "writing-mode:vertical-rl;"),
    ("vertical-lr", "writing-mode:vertical-lr;"),
)
TALL_CHILD = '<div id=c style="width:300px;height:300px"></div>'
BOXES = (
    # (name, style, child)
    ("border-box-clamped", "box-sizing:border-box;width:20px;height:20px;border-width:8px;"
                           "padding:10px", ""),
    ("border-box-clamped-one-axis", "box-sizing:border-box;width:60px;height:20px;"
                                    "border-width:8px;padding:10px 6px", ""),
    ("border-box-fractional-clamp", "box-sizing:border-box;width:35.5px;height:35.5px;"
                                    "border-width:7.25px;padding:10.5px", ""),
    ("content-box-zero", "width:0;height:0;border-width:8px;padding:10px", ""),
    ("scroll-clamped", "box-sizing:border-box;width:30px;height:30px;border-width:5px;"
                       "padding:5px;overflow:scroll", ""),
    ("scroll-content-box", "width:10px;height:10px;border-width:2px;padding:3px;"
                           "overflow:scroll", ""),
    ("scroll-fits", "box-sizing:border-box;width:80px;height:70px;border-width:5px;"
                    "padding:5px;overflow:scroll", ""),
    ("auto-overflowing-clamped", "box-sizing:border-box;width:30px;height:30px;"
                                 "border-width:5px;padding:5px;overflow:auto", TALL_CHILD),
    ("auto-overflowing", "box-sizing:border-box;width:80px;height:70px;border-width:5px;"
                         "padding:5px;overflow:auto", TALL_CHILD),
    ("auto-not-overflowing", "box-sizing:border-box;width:80px;height:70px;border-width:5px;"
                             "padding:5px;overflow:auto", ""),
    ("gutter-stable-hidden", "box-sizing:border-box;width:30px;height:30px;border-width:5px;"
                             "padding:5px;overflow:hidden;scrollbar-gutter:stable", ""),
    ("gutter-stable-auto", "box-sizing:border-box;width:30px;height:30px;border-width:5px;"
                           "padding:5px;overflow:auto;scrollbar-gutter:stable", ""),
    ("gutter-stable-auto-wide", "box-sizing:border-box;width:80px;height:70px;"
                                "border-width:5px;padding:5px;overflow:auto;"
                                "scrollbar-gutter:stable", ""),
    ("gutter-both-hidden", "box-sizing:border-box;width:30px;height:30px;border-width:5px;"
                           "padding:5px;overflow:hidden;scrollbar-gutter:stable both-edges", ""),
    ("gutter-both-auto", "box-sizing:border-box;width:40px;height:40px;border-width:2px;"
                         "padding:2px;overflow:auto;scrollbar-gutter:stable both-edges", ""),
    ("gutter-both-auto-wide", "box-sizing:border-box;width:80px;height:70px;border-width:5px;"
                              "padding:5px;overflow:auto;scrollbar-gutter:stable both-edges", ""),
    ("gutter-both-overflowing", "box-sizing:border-box;width:50px;height:50px;"
                                "border-width:2px;padding:2px;overflow:auto;"
                                "scrollbar-gutter:stable both-edges", TALL_CHILD),
    ("gutter-both-content-box-zero", "width:0;height:0;border-width:3px;padding:4px;"
                                     "overflow:hidden;scrollbar-gutter:stable both-edges", ""),
    ("gutter-stable-visible", "box-sizing:border-box;width:30px;height:30px;border-width:5px;"
                              "padding:5px;scrollbar-gutter:stable", ""),
)
CASES = [(f"{mode}-{name}", f'<div id=t style="{prefix}{style}">{child}</div>')
         for mode, prefix in MODES for name, style, child in BOXES]


def capture(chrome: Path, directory: Path) -> dict:
    page = directory / "page.html"
    page.write_text(PAGE, encoding="utf-8")
    result = {}
    for scale in SCALES:
        with scaled_capture.Browser(chrome, WIDTH, HEIGHT, scale) as browser:
            browser.load(page)
            result[f"{scale:g}"] = [browser.evaluate(f"measure({json.dumps(html)})")
                                    for _, html in CASES]
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    host = scaled_capture.host()
    scales = scaled_capture.run_twice(lambda directory: capture(args.chrome, directory))
    document = {
        "chromium": scaled_capture.CHROMIUM_VERSION,
        "platform": host,
        "sha256": {"chrome": scaled_capture.sha256(args.chrome)},
        "method": "headless CDP at 400x300, --force-device-scale-factor above 1, no input, no "
                  "network, default (classic) scrollbars; each case set as the innerHTML of "
                  "#host (absolute at 10,10), then the first ResizeObserver entry for #t",
        "page": PAGE,
        "record": "content_rect = contentRect [x, y, w, h]; content_box, border_box, "
                  "device_pixel_content_box = [inlineSize, blockSize]; client = [clientLeft, "
                  "clientTop, clientWidth, clientHeight]; offset = [offsetWidth, offsetHeight]; "
                  "computed = getComputedStyle [width, height]",
        "scales": {
            scale: [{"case": name, "html": html, **r} for (name, html), r in zip(CASES, results)]
            for scale, results in scales.items()
        },
    }
    output = args.output or FIXTURES / f"chromium-{host}.json"
    scaled_capture.write_fixture(output, document)
    print(f"wrote {output} ({len(CASES)} cases x {len(SCALES)} scales)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
