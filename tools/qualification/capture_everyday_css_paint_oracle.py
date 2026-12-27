#!/usr/bin/env python3
"""Record what pinned Chromium 147 draws for everyday CSS effects.

`tests/fidelity/fixtures/everyday-css-paint-v1/cases.json` names small trees of
`[style, children]` elements: gradients, background layers, borders, shadows,
transforms, filters, blending, clips, colours. Each is drawn on a white page
without text, and the page's top left 160x120 pixels are kept as a PNG.

`crates/divui/tests/everyday_css_paint.rs` draws the same trees. Chromium is
the oracle only: none of its source is read.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_document_root_oracle as root_oracle  # noqa: E402

FIXTURES = root_oracle.ROOT / "tests/fidelity/fixtures/everyday-css-paint-v1"
CLIP = {"x": 0, "y": 0, "width": 160, "height": 120, "scale": 1}

SCRIPT = """
(async () => {
  document.documentElement.style.background = 'white';
  document.body.style.margin = '0';
  document.body.replaceChildren();
  const build = (parent, [style, children]) => {
    const element = document.createElement('div');
    element.setAttribute('style', style);
    parent.append(element);
    for (const child of children) build(element, child);
  };
  for (const child of %s) build(document.body, child);
  for (let i = 0; i < 3; i++) await new Promise((done) => requestAnimationFrame(done));
})()
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES)
    args = parser.parse_args()
    if os.name == "nt":
        raise SystemExit("Linux only")
    frames = args.output / "chromium-linux"
    if frames.exists():
        raise SystemExit(f"{frames} exists")
    frames.mkdir(parents=True)
    cases = (FIXTURES / "cases.json").read_bytes()
    hashes = {}
    with tempfile.TemporaryDirectory(prefix="div-everyday-paint-oracle-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(root_oracle.PAGE, encoding="utf-8")
        with root_oracle.LinuxChrome(args.chrome) as chrome:
            chrome.load(page)
            for name, tree in json.loads(cases).items():
                chrome.evaluate(SCRIPT % json.dumps(tree), await_promise=True)
                shot = chrome.client.command(
                    "Page.captureScreenshot", {"format": "png", "clip": CLIP, "fromSurface": True})
                data = base64.b64decode(shot["data"])
                (frames / f"{name}.png").write_bytes(data)
                hashes[name] = hashlib.sha256(data).hexdigest()
    record = {
        "chromium": root_oracle.CHROMIUM_VERSION,
        "platform": "linux",
        "cases_sha256": hashlib.sha256(cases).hexdigest(),
        "frames": hashes,
    }
    with open(args.output / "chromium-linux.json", "x", encoding="utf-8", newline="\n") as output:
        json.dump(record, output, indent=1)
        output.write("\n")
    print(f"{len(hashes)} frames")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
