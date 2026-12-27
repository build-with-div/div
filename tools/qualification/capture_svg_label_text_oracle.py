#!/usr/bin/env python3
"""How pinned Linux Chromium draws SVG `<text>` at fractions of a pixel, with
the LCD text of its real-font profile.

The rows are tests/fidelity/fixtures/svg-label-text-v1/cases.txt; one picture
per device scale goes beside them. crates/divui/tests/svg_label_text.rs draws
the same labels in Div and compares every pixel.

    python3 tools/qualification/capture_svg_label_text_oracle.py --chrome CHROME [--check]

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
EVIDENCE = ROOT / "tests/fidelity/fixtures/svg-label-text-v1"
FONT = ROOT / "tests/fidelity/components/assets/fonts/inter/InterVariable.woff2"
CHROMIUM = "147.0.7727.50"
WIDTH, HEIGHT = 480, 400
SCALES = ["1", "1.25", "1.5", "2"]


def page() -> str:
    offsets, labels, row = [], [], 0
    for line in (EVIDENCE / "cases.txt").read_text(encoding="utf-8").splitlines():
        if line.startswith("offsets:"):
            offsets = line.split()[1:]
        elif line.strip() and not line.startswith("#"):
            attributes = line.split("|", 1)[1].strip()
            for column, offset in enumerate(offsets):
                x, y = 30 + column * 58, 18 + row * 50
                labels.append(f'<text x="{x + float(offset)}" y="{y}" {attributes}>Feb</text>')
                labels.append(f'<text x="{x}" y="{y + 22 + float(offset)}" {attributes}>May</text>')
            row += 1
    return (
        "<!DOCTYPE html><html><head><style>"
        f"@font-face{{font-family:'Inter';src:url('{FONT.as_uri()}') format('woff2');"
        "font-weight:100 900;font-style:normal;font-display:block}"
        "html,body{margin:0;overflow:hidden;background:white}"
        "svg{display:block;font-family:'Inter'}"
        f'</style></head><body><svg width="{WIDTH}" height="{HEIGHT}">' + "".join(labels)
        + "</svg></body></html>")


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
    with tempfile.TemporaryDirectory(prefix="div-svg-label-text-") as directory:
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
        cases = (EVIDENCE / "cases.txt").read_bytes()
        manifest = {
            "chromium": CHROMIUM, "platform": "linux", "viewport": [WIDTH, HEIGHT],
            "chrome_sha256": hashlib.sha256(args.chrome.read_bytes()).hexdigest(),
            "text": "real-font profile (tools/accountability/run_all_pixel_comparisons.py)",
            "font": {"inter/InterVariable.woff2": hashlib.sha256(FONT.read_bytes()).hexdigest()},
            "cases_sha256": hashlib.sha256(cases).hexdigest(),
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
