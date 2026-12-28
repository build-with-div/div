#!/usr/bin/env python3
"""Capture `line-height` with math functions in pinned Chromium 147.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_line_height_math_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300
and 1x, through the browser of the offset-metrics capture. Each case is a
`line-height` value at one font size (`FONT_SIZES`, DejaVu Sans), declared
in the inline style of a block holding one line of text (`x`). The page
records:

- `declared`: the inline style's serialization of `line-height`, or an
  empty string when Chrome dropped the declaration;
- `computed`: `getComputedStyle().lineHeight`;
- `height`: the block's `getBoundingClientRect().height`, the used line box
  height of its one line;
- `lh`: the height of a block with the same style holding no text and a
  child of `height: 1lh`;
- `child_computed`: `getComputedStyle().lineHeight` of a child at
  `font-size: 2em` that inherits the value, showing whether a number or a
  length is inherited.

Values mix px, em, %, unitless numbers and negative results in `calc()`,
`min()`, `max()` and `clamp()`. Each case sits in its own block, read
one at a time, so no case starts at a fractional position. `calc-v1`
(Windows, Arial) holds `calc()` with numbers and percentages; this fixture
adds the comparison functions, negative results and Linux. The capture runs
twice and the two runs must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/line-height-math-v1/chromium-linux.json"

FONT_SIZES = [10, 13.5, 16, 20, 33]

VALUES = [
    "normal", "1.5", "20px", "150%", "2em",
    "calc(1.5)", "calc(-2)", "calc(0)", "calc(10px - 20px)", "calc(20px - 10px)", "calc(50% + 2px)",
    "calc(50% - 20px)", "calc(1em * 2)", "calc(1em / 2)", "calc(2em - 1em)", "calc(1em - 30px)",
    "calc(1.5 * 2)", "calc(3 / 2)", "calc(1 - 2)", "calc(1.25 + 0.25)", "calc(100% * 1.5)",
    "calc(150%)", "calc(-50%)", "calc(1em + 50%)", "calc(1rem + 1em)", "calc(1ex * 3)",
    "calc(10px * 1.333)", "calc(1px * 17.3)", "calc(0.1px)", "calc(1em * -1)",
    "min(2, 3)", "max(2, 3)", "min(-1, 2)", "max(-1, -2)", "clamp(1, 1.5, 2)", "clamp(1, 3, 2)",
    "clamp(2, 1, 3)", "min(20px, 2em)", "max(20px, 2em)", "min(20px, 150%)", "max(20px, 150%)",
    "clamp(0px, 1em, 30px)", "clamp(10px, 2em, 30px)", "clamp(30px, 1em, 10px)",
    "clamp(0px, 200%, 25px)", "min(1em, 10px - 20px)", "max(-10px, -20px)", "min(-10px, 5px)",
    "min(1.5em, 100%, 22px)", "max(50%, 1em, 12px)", "clamp(-10px, -5px, 0px)",
    "min(2, 20px)", "max(1.5, 1em)", "clamp(1, 20px, 2)", "calc(min(2, 3) * 1.5)",
    "calc(max(1em, 10px) + 2px)", "min(calc(1em + 2px), 30px)", "calc(1em + 1.5)",
    "calc(50% * 2 - 1em)", "calc((1em + 10px) / 2)", "min(1em)", "max(150%)", "clamp(none, 1em, 30px)",
    "round(1.4em, 1px)", "round(up, 1.5em, 2px)", "abs(-20px)", "sign(-1) * 2", "calc(sign(-1em) * 2)",
    "calc(abs(-1.5))", "calc(infinity * 1px)", "calc(-infinity * 1px)", "calc(infinity)", "calc(NaN)",
    "calc(1px * NaN)", "calc(1 / 0)", "-2", "-10px", "0", "0px", "calc(0px)",
]

PAGE = """<!doctype html><meta charset=utf-8><style>
body { margin: 0; font-family: 'DejaVu Sans' }
.slot { position: absolute; left: 0; top: 0; width: 200px }
.box { margin: 0 }
.unit { height: 1lh }
</style><body><div class=slot id=slot></div><script>
window.measure = (value, size) => {
  const slot = document.getElementById('slot');
  slot.innerHTML = '<div class=box id=t>x<div id=c style="font-size: 2em">x</div></div>'
    + '<div class=box id=u><div class=unit></div></div>';
  const t = document.getElementById('t'), u = document.getElementById('u');
  const c = document.getElementById('c');
  c.remove();
  for (const e of [t, u]) { e.style.fontSize = size + 'px'; e.style.lineHeight = value; }
  const declared = t.style.lineHeight;
  const height = t.getBoundingClientRect().height;
  const lh = u.getBoundingClientRect().height;
  const computed = getComputedStyle(t).lineHeight;
  t.textContent = '';
  t.appendChild(c);
  const childComputed = getComputedStyle(c).lineHeight;
  const childHeight = c.getBoundingClientRect().height;
  return {declared, computed, height, lh, child_computed: childComputed, child_height: childHeight};
};
</script>"""


def capture(chrome: Path, directory: Path) -> list:
    path = directory / "page.html"
    path.write_text(PAGE, encoding="utf-8")
    out = []
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(path)
        if not browser.evaluate("document.fonts.check(\"10px 'DejaVu Sans'\")"):
            raise RuntimeError("DejaVu Sans is not available")
        for size in FONT_SIZES:
            for value in VALUES:
                out.append(browser.evaluate(f"measure({json.dumps(value)}, {json.dumps(size)})"))
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-line-height-math-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    cases = [(s, v) for s in FONT_SIZES for v in VALUES]
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network; DejaVu Sans; each case set "
                  "with element.style.lineHeight on a block at left 0 top 0, width 200px",
        "page": PAGE,
        "record": "declared: inline serialization ('' = dropped); computed: getComputedStyle lineHeight; "
                  "height: block height with one line of 'x'; lh: height of a 1lh child; "
                  "child_computed / child_height: an inheriting child at font-size 2em holding 'x'",
        "results": [{"font_size": s, "line_height": v, **r} for (s, v), r in zip(cases, first)],
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output} ({len(cases)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
