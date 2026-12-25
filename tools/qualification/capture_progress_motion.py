#!/usr/bin/env python3
"""Record where the bar of a progress element without a value is in pinned
Chromium 147, for a few seconds.

Each sample has the page's clock before and after the screenshot, and the
first and the end pixel of each bar: 200, 400 and 20 pixels wide, and one of
200 in a right-to-left element. The page is offline.

    python tools/qualification/capture_progress_motion.py \\
        --chrome <chrome.exe> --output out/progress-motion.json

`crates/divui/tests/progress_motion_oracle.rs` compares Div with the samples.
"""

from __future__ import annotations

import argparse
import base64
import importlib.util
import io
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
WIDTHS = [("ltr", 200), ("ltr", 400), ("ltr", 20), ("rtl", 200)]
SECONDS = 6


def main() -> None:
    from PIL import Image

    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    arguments = parser.parse_args()
    spec = importlib.util.spec_from_file_location("windows_chrome", ROOT / "tools/qualification/windows_chrome.py")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    bars = "".join(f"<progress dir={direction} style='position:absolute;left:20px;top:{10 + 30 * index}px;"
                   f"width:{width}px;height:16px;accent-color:red'></progress>" for index, (direction, width) in enumerate(WIDTHS))
    samples = []
    with module.WindowsChrome(arguments.chrome, 600, 200, 1.0) as browser, tempfile.TemporaryDirectory() as directory:
        page = Path(directory) / "page.html"
        page.write_text(f"<!DOCTYPE html><body style='margin:0'>{bars}", encoding="utf-8")
        browser.load(page)
        start = browser.evaluate("performance.now()")
        while not samples or samples[-1]["before"] < start + 1000 * SECONDS:
            before = browser.evaluate("performance.now()")
            picture = browser.client.command("Page.captureScreenshot", {"format": "png"})["data"]
            after = browser.evaluate("performance.now()")
            image = Image.open(io.BytesIO(base64.b64decode(picture))).convert("RGB")
            spans = []
            for index, (_, width) in enumerate(WIDTHS):
                row = [image.getpixel((20 + x, 18 + 30 * index)) for x in range(width)]
                red = [x for x, (r, g, _) in enumerate(row) if r > 200 and g < 60]
                spans.append([red[0], red[-1] + 1])
            samples.append({"before": round(before, 1), "after": round(after, 1), "bars": spans})
    lines = ",\n".join(json.dumps(sample) for sample in samples)
    head = json.dumps({"chromium": module.CHROMIUM_VERSION, "widths": WIDTHS})[:-1]
    arguments.output.write_text(f'{head}, "samples": [\n{lines}\n]}}\n', encoding="utf-8", newline="\n")
    print(f"{len(samples)} samples")


if __name__ == "__main__":
    main()
