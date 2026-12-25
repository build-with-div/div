#!/usr/bin/env python3
"""Where pinned Linux Chromium draws text whose box starts at a fraction of a
pixel, in block, grid, flex, flow-root, list-item and decorated inline boxes.

The cases are tests/fidelity/fixtures/fractional-baseline-v1/cases.txt; one
picture per device scale goes beside them. crates/divui/tests/
fractional_baseline.rs draws the same boxes in Div and compares every pixel.

    python3 tools/qualification/capture_fractional_baseline_oracle.py --chrome CHROME [--check]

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
EVIDENCE = ROOT / "tests/fidelity/fixtures/fractional-baseline-v1"
FONT = ROOT / "tests/fidelity/components/assets/fonts/inter/InterVariable.woff2"
CHROMIUM = "147.0.7727.50"
WIDTH, HEIGHT = 490, 520
SCALES = ["1", "1.25", "1.5", "2"]


def page() -> str:
    offsets, cells, row = [], [], 0
    for line in (EVIDENCE / "cases.txt").read_text(encoding="utf-8").splitlines():
        if line.startswith("offsets:"):
            offsets = line.split()[1:]
        elif line.strip() and not line.startswith("#"):
            boxes = [box.strip().partition(" ") for box in line.split("|", 1)[1].split(" > ")]
            opened = "".join(f'<{tag} style="{style}">' for tag, _, style in boxes)
            closed = "".join(f"</{tag}>" for tag, _, _ in reversed(boxes))
            for column, offset in enumerate(offsets):
                cells.append(
                    f'<div style="position:absolute;left:{column * 70}px;top:{row * 40}px;width:70px">'
                    f'<div style="height:{offset}px"></div>{opened}Hxgp{closed}</div>')
            row += 1
    return (
        "<!DOCTYPE html><html><head><style>"
        f"@font-face{{font-family:'Inter';src:url('{FONT.as_uri()}') format('woff2');"
        "font-weight:100 900;font-style:normal;font-display:block}"
        "html,body{margin:0;overflow:hidden;background:white;color:black;"
        "font-family:'Inter';font-size:13px;line-height:20px}"
        "</style></head><body>" + "".join(cells) + "</body></html>")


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
    with tempfile.TemporaryDirectory(prefix="div-fractional-baseline-") as directory:
        html = Path(directory) / "page.html"
        html.write_text(page(), encoding="utf-8")
        files = {}
        for scale in SCALES:
            frame = Path(directory) / f"{scale}.png"
            if not harness.render_chrome(
                str(html), str(frame), str(args.chrome), str(args.chrome.parent),
                use_real_font=True, logical_width=WIDTH, logical_height=HEIGHT,
                device_scale=float(scale),
            ):
                raise SystemExit(f"the capture failed at scale {scale}")
            files[frame.name] = hashlib.sha256(frame.read_bytes()).hexdigest()
        manifest = {
            "chromium": CHROMIUM, "platform": "linux", "viewport": [WIDTH, HEIGHT],
            "text": "real-font profile (tools/accountability/run_all_pixel_comparisons.py)",
            "font": {"inter/InterVariable.woff2": hashlib.sha256(FONT.read_bytes()).hexdigest()},
            "files": files,
        }
        committed = EVIDENCE / "manifest.json"
        if args.check:
            if json.loads(committed.read_text(encoding="utf-8")) != manifest:
                raise SystemExit("the recapture differs from the committed pictures")
            print(f"the recapture matches the {len(files)} committed pictures")
            return
        for name in files:
            shutil.copyfile(Path(directory) / name, EVIDENCE / name)
        committed.write_text(json.dumps(manifest, indent=1) + "\n", encoding="utf-8", newline="\n")
        print(f"wrote {len(files)} pictures")


if __name__ == "__main__":
    main()
