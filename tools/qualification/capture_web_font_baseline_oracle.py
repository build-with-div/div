#!/usr/bin/env python3
"""Record where pinned Chromium puts the baseline of web fonts.

    capture_web_font_baseline_oracle.py --output tests/fidelity/fixtures/web-font-baseline-v1/chromium-linux.json

Each case is one line of text in a font of `tests/fidelity/components/assets`
loaded with `@font-face`, at a font size and line height, in the four census
profiles. Recorded in device pixels: the distance from the top of the block
to the baseline (the bottom of an empty inline-block on the line) and the
block's height. Run it on Linux without a network, as the other captures.
"""

from __future__ import annotations

import argparse
import json
import sys
import tempfile
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests/fidelity/components/harness"))
import reference_harness as harness  # noqa: E402

FONTS = {
    "Geist": "fonts/geist/Geist-Variable.woff2",
    "Geist Mono": "fonts/geist/GeistMono-Variable.woff2",
    "Inter": "fonts/inter/InterVariable.woff2",
}
LINES = [("12px", "16px"), ("14px", "20px"), ("16px", "24px"), ("18px", "18px"),
         ("18px", "28px"), ("16px", "normal"), ("14px", "normal")]
MEASURE = """
document.fonts.ready.then(() => [...document.querySelectorAll('div')].map(block => {
  const line = block.getBoundingClientRect();
  const mark = block.firstElementChild.getBoundingClientRect();
  const device = value => Math.round(value * devicePixelRatio * 100) / 100;
  return [device(mark.bottom - line.top), device(line.height)];
}))
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--chrome", type=Path, default=harness.DEFAULT_CHROME)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    version = harness.chromium_version(args.chrome)
    if version != harness.EXPECTED_CHROMIUM:
        raise SystemExit(f"Chromium {version} is not the pinned {harness.EXPECTED_CHROMIUM}")
    assets = harness.ASSETS_MANIFEST.parent
    cases = [{"family": family, "font_size": size, "line_height": line, "device_px": {}}
             for family in FONTS for size, line in LINES]
    rules = "".join(
        f"@font-face{{font-family:'{family}';src:url('file:{urllib.request.pathname2url(str(assets / file))}')}}"
        for family, file in FONTS.items())
    lines = "".join(
        f"<div style=\"font:{case['font_size']}/{case['line_height']} '{case['family']}'\">Hxg"
        "<span style='display:inline-block;width:1px;height:1px'></span></div>" for case in cases)
    with tempfile.TemporaryDirectory() as scratch:
        page = Path(scratch) / "page.html"
        page.write_text(f"<!DOCTYPE html><style>{rules}body{{margin:0}}</style>{lines}")
        for profile in harness.census_profiles():
            with harness.chromium_page(args.chrome, profile) as client:
                client.command("Emulation.setDeviceMetricsOverride", harness.viewport_override(profile))
                client.command("Page.navigate", {"url": "file:" + urllib.request.pathname2url(str(page))})
                harness.evaluate(client, harness.TRACE_SETTLE_SCRIPT)
                for case, measured in zip(cases, harness.evaluate(client, MEASURE), strict=True):
                    case["device_px"][f"{profile.device_scale:g}"] = measured
    harness.write_json(args.output, {
        "schema": "div-web-font-baseline-v1",
        "chromium": {"version": version, "binary_sha256": harness.sha256_file(args.chrome)},
        "fonts": {family: harness.sha256_file(assets / file) for family, file in FONTS.items()},
        "columns": ["baseline", "height"],
        "cases": cases,
    })
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
