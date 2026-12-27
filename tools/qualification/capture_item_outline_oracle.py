#!/usr/bin/env python3
"""Whether the next box covers an outline that reaches it, in pinned Linux
Chromium, for block, flex and grid parents.

The cases are tests/fidelity/fixtures/item-outline-v1/cases.txt; the picture
goes beside them. crates/divui/tests/item_outline.rs draws the same boxes in
Div and compares every pixel.

    python3 tools/qualification/capture_item_outline_oracle.py --chrome CHROME [--check]

Run it without network (unshare --user --map-root-user --net).
"""

import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
EVIDENCE = ROOT / "tests/fidelity/fixtures/item-outline-v1"
CHROMIUM = "147.0.7727.50"
WIDTH, HEIGHT = 450, 240


def page() -> str:
    cells = []
    for line in (EVIDENCE / "cases.txt").read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        _, parent, first, second = (field.strip() for field in line.split("|"))
        left, top = len(cells) % 5 * 90 + 10, len(cells) // 5 * 80 + 10
        cells.append(
            f'<div style="position:absolute;left:{left}px;top:{top}px;{parent}">'
            f'<div style="width:24px;height:24px;background:#cccccc;outline:2px solid #0000ff;{first}"></div>'
            f'<div style="width:24px;height:24px;background:#222222;{second}"></div></div>')
    return ("<!DOCTYPE html><style>html,body{margin:0;overflow:hidden;background:white}</style>"
            + "".join(cells))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--check", action="store_true", help="fail unless a recapture matches")
    args = parser.parse_args()
    version = subprocess.run([args.chrome, "--version"], capture_output=True, text=True).stdout
    if version.split()[-1:] != [CHROMIUM]:
        raise SystemExit(f"expected Chromium {CHROMIUM}, found {version!r}")
    path = ROOT / "tools/accountability/run_all_pixel_comparisons.py"
    spec = importlib.util.spec_from_file_location(path.stem, path)
    harness = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(harness)
    with tempfile.TemporaryDirectory(prefix="div-item-outline-") as directory:
        html, picture = Path(directory) / "page.html", Path(directory) / "1.png"
        html.write_text(page(), encoding="utf-8")
        if not harness.render_chrome(
            str(html), str(picture), str(args.chrome), str(args.chrome.parent),
            logical_width=WIDTH, logical_height=HEIGHT,
        ):
            raise SystemExit("the capture failed")
        manifest = {"chromium": CHROMIUM, "platform": "linux", "viewport": [WIDTH, HEIGHT],
                    "files": {"1.png": hashlib.sha256(picture.read_bytes()).hexdigest()}}
        committed = EVIDENCE / "manifest.json"
        if args.check:
            if json.loads(committed.read_text(encoding="utf-8")) != manifest:
                raise SystemExit("the recapture differs from the committed picture")
            print("the recapture matches the committed picture")
            return
        shutil.copyfile(picture, EVIDENCE / "1.png")
        committed.write_text(json.dumps(manifest, indent=1) + "\n", encoding="utf-8", newline="\n")
        print("wrote the picture")


if __name__ == "__main__":
    main()
