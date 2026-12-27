#!/usr/bin/env python3
"""Capture the height of a line with a unitless `line-height` in pinned Chromium 147.

For font sizes and factors that are not whole 64ths of a pixel, the height of
a box with one line of text, and with three. `crates/divui/tests/number_line_height.rs`
builds the same boxes in Div.

Run it where the pinned Linux Chrome has no network:
`unshare --user --map-root-user --net`, then bring `lo` up. Each capture runs
twice and must match.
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
FIXTURE = ROOT / "tests/fidelity/fixtures/number-line-height-v1/chromium-linux.json"
SIZES = ["8.1px", "10.3px", "11.9px", "12px", "12.8px", "13px", "13.3333px", "13.6px", "14.4px", "15.2px", "16px",
         "17.28px", "18.72px", "19.99px", "24.7px", "33.333px"]
HEIGHTS = ["1", "1.1", "1.15", "1.25", "1.3", "1.33", "1.4", "1.45", "1.5", "1.6", "1.625", "1.7", "1.75", "2", "2.3",
           "145%", "1.45em"]
MEASURE = """
Array.from(document.querySelectorAll("p"), p => {
  const one = p.getBoundingClientRect().height;
  p.innerHTML = "a<br>b<br>c";
  const three = p.getBoundingClientRect().height;
  p.innerHTML = "a";
  return [one, three];
})
"""


def record(chrome: Path, directory: Path) -> list:
    page = directory / "page.html"
    boxes = "".join(f'<p style="font-size:{size};line-height:{height}">a</p>' for size in SIZES for height in HEIGHTS)
    page.write_text(f"<!DOCTYPE html><style>p{{margin:0}}</style>{boxes}", encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(page)
        return browser.evaluate(MEASURE)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-line-height-") as name:
        runs = [record(args.chrome, Path(name)) for _ in range(2)]
    if runs[0] != runs[1]:
        raise RuntimeError("two captures differ")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    rows = []
    for i, size in enumerate(SIZES):
        found = runs[0][i * len(HEIGHTS):(i + 1) * len(HEIGHTS)]
        cells = ", ".join(f"{json.dumps(height)}: {json.dumps(pair)}" for height, pair in zip(HEIGHTS, found))
        rows.append(f"  {json.dumps(size)}: {{{cells}}}")
    args.output.write_text(
        f'{{\n "chromium": "{offsets.CHROMIUM_VERSION}",\n "platform": "linux",\n'
        ' "heights": "font-size: line-height: the height of one line, and of three",\n "sizes": {\n'
        + ",\n".join(rows) + "\n }\n}\n", encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
