#!/usr/bin/env python3
"""Capture what `text-size-adjust` does on a desktop page in pinned Chromium 147.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_text_size_adjust_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300
and 1x, the desktop page of the offset-metrics capture (no mobile emulation).
Each case loads a fresh page in which `#t` has `font-size: 16px;
line-height: 1.5` and one declaration of `text-size-adjust` or of its alias
`-webkit-text-size-adjust` (or none), and holds a text run `#run`, a
`10em` by `1em` box `#em` and a child `#child` with `font-size: 1.5em`.
After two animation frames it records the computed `font-size`,
`line-height` and `text-size-adjust` of `#t` and `#child`, the width of
`#run` and the size of `#em`. Every case is captured on a page without a
`<meta name=viewport>` and on one with `width=device-width`. The capture
runs twice and the two runs must match.

`crates/div-engine/tests/text_size_adjust_oracle.rs` holds Div to these
values.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

# `python -I` leaves the script's directory off the path; the CDP browser
# comes from the offset-metrics capture.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/text-size-adjust-v1/chromium-linux.json"

PAGES = {
    "no_meta": "",
    "meta_device_width": "<meta name=viewport content='width=device-width'>",
}

PAGE = """<!doctype html><meta charset=utf-8>{meta}<style>
body{{margin:0;font-family:"DejaVu Sans"}}
#t{{font-size:16px;line-height:1.5}} #child{{font-size:1.5em}}
#em{{display:inline-block;width:10em;height:1em;vertical-align:top}}
</style><div id=t style="{declaration}"><span id=run>Hamburgefonstiv</span><span id=em></span>
<div id=child>Hamburgefonstiv</div></div>"""

PROPERTIES = ("text-size-adjust", "-webkit-text-size-adjust")
VALUES = ("auto", "none", "0%", "50%", "100%", "150%", "200%", "1000%")

RECORD = """(() => {
  const t = document.getElementById('t'), child = document.getElementById('child');
  const style = element => {
    const s = getComputedStyle(element);
    return {font_size: s.fontSize, line_height: s.lineHeight,
            text_size_adjust: s.getPropertyValue('text-size-adjust')};
  };
  const em = document.getElementById('em').getBoundingClientRect();
  return {t: style(t), child: style(child),
          run_width: document.getElementById('run').getBoundingClientRect().width,
          em_box: [em.width, em.height]};
})()"""


def cases() -> dict[str, str]:
    """Each case's name and the declaration on `#t`."""
    result = {"no_declaration": ""}
    for prop in PROPERTIES:
        for value in VALUES:
            result[f"{prop}: {value}"] = f"{prop}: {value}"
    return result


def capture(chrome: Path, directory: Path) -> dict:
    results: dict = {}
    with offsets.LinuxChrome(chrome) as browser:
        for page_name, meta in PAGES.items():
            for case, declaration in cases().items():
                page = directory / "page.html"
                page.write_text(PAGE.format(meta=meta, declaration=declaration), encoding="utf-8")
                browser.load(page)
                results.setdefault(page_name, {})[case] = browser.evaluate(RECORD)
    return results


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-text-size-adjust-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, desktop (no mobile emulation), no input, no network",
        "page": PAGE,
        "pages": PAGES,
        "cases": cases(),
        "record": "computed font-size, line-height and text-size-adjust of #t and #child; "
                  "width of #run; width and height of #em",
        "results": first,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
