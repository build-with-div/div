#!/usr/bin/env python3
"""Record the pixels pinned Chromium 147 draws for a modal dialog's backdrop.

Each scene is a 200x200 page with a small modal dialog at the top left. The
record is the colour of the pixel at (150, 150), where only the backdrop
covers the page. `crates/divui/tests/top_layer_paint.rs` and
`backdrop_stylesheet.rs` draw the same scenes.
"""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_document_root_oracle as root_oracle  # noqa: E402

OUTPUT = root_oracle.ROOT / "tests/fidelity/fixtures/backdrop-pixels-v1/chromium-linux.json"
AT = {"x": 150, "y": 150, "width": 1, "height": 1, "scale": 1}
BLUE = "background-color: rgb(0, 0, 255); opacity: 0.5"

# Scene: (the page's background, the backdrop's declarations).
SCENES = {
    "default_over_red": ("rgb(255, 0, 0)", ""),
    "half_blue_over_red": ("rgb(255, 0, 0)", BLUE),
    "half_blue_over_white": ("rgb(255, 255, 255)", BLUE),
}

SHOW = """
(async ([page, backdrop]) => {
  document.head.innerHTML = `<style>dialog::backdrop { ${backdrop} }</style>`;
  document.body.innerHTML =
    `<div style="position: absolute; left: 0; top: 0; width: 200px; height: 200px;
      z-index: 1000; background-color: ${page}"></div>
     <dialog style="margin: 0; padding: 0; border: none; width: 10px; height: 10px"></dialog>`;
  document.querySelector('dialog').showModal();
  for (let i = 0; i < 3; i++) await new Promise((done) => requestAnimationFrame(done));
})(%s)
"""

READ = """
(async () => {
  const image = new Image();
  image.src = 'data:image/png;base64,%s';
  await image.decode();
  const context = new OffscreenCanvas(1, 1).getContext('2d');
  context.drawImage(image, 0, 0);
  return [...context.getImageData(0, 0, 1, 1).data];
})()
"""


def capture(chrome: root_oracle.LinuxChrome) -> dict:
    pixels = {}
    for name, scene in SCENES.items():
        chrome.evaluate(SHOW % json.dumps(scene), await_promise=True)
        shot = chrome.client.command(
            "Page.captureScreenshot", {"format": "png", "clip": AT, "fromSurface": True})
        pixels[name] = chrome.evaluate(READ % shot["data"], await_promise=True)
    return pixels


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    if os.name == "nt":
        raise SystemExit("Linux only")
    runs = []
    with tempfile.TemporaryDirectory(prefix="div-backdrop-oracle-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(root_oracle.PAGE, encoding="utf-8")
        for _ in range(2):
            with root_oracle.LinuxChrome(args.chrome) as chrome:
                chrome.load(page)
                runs.append(capture(chrome))
    if runs[0] != runs[1]:
        raise SystemExit(f"two runs differ: {runs}")
    record = {
        "chromium": root_oracle.CHROMIUM_VERSION,
        "platform": "linux",
        "scenes": {name: list(scene) for name, scene in SCENES.items()},
        "rgba_at_150_150": runs[0],
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with open(args.output, "x", encoding="utf-8", newline="\n") as output:
        json.dump(record, output, indent=1)
        output.write("\n")
    print(json.dumps(runs[0]))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
