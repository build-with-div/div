#!/usr/bin/env python3
"""Capture pinned Chromium 147 frames of inline SVG details and `::backdrop`s.

The cases are tests/fidelity/fixtures/area-paint-v1/svg.txt, painted on one
sheet, and backdrops.txt, one page each with an open modal dialog. They are
captured with the census harness's Chromium launcher, which uses real zoom
above scale 1 (--force-device-scale-factor and a viewport-only CDP override in
headless Chromium; RFC 0010). The frames are written as <page>-<scale>.png
next to the cases, with manifest.json recording each file's SHA-256.

The native test crates/divui/tests/area_paint_oracle.rs builds the same pages
through the public API.

    python3 tools/qualification/capture_area_paint_oracle.py \
        --chrome ~/openui-oracle/chrome/linux-147.0.7727.50/chrome-linux64/chrome
    python3 tools/qualification/capture_area_paint_oracle.py --chrome ... --check
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
EVIDENCE = ROOT / "tests/fidelity/fixtures/area-paint-v1"
EXPECTED_CHROMIUM = "147.0.7727.50"
COLUMNS, CELL_WIDTH, CELL_HEIGHT = 10, 60, 50
BACKDROP_VIEWPORT = (200, 160)
SVG_SCALES = ["1", "2"]
BACKDROP_SCALES = ["1", "1.5", "2"]


def cases(name: str) -> list[tuple[str, str]]:
    result = []
    for line in (EVIDENCE / name).read_text(encoding="utf-8").splitlines():
        if line.strip() and not line.startswith("#"):
            case, text = line.split("|", 1)
            result.append((case.strip(), text.strip()))
    return result


def svg_sheet() -> tuple[str, tuple[int, int]]:
    items = cases("svg.txt")
    body = "".join(
        f'<div style="position: absolute; left: {index % COLUMNS * CELL_WIDTH}px; '
        f'top: {index // COLUMNS * CELL_HEIGHT}px">{markup}</div>'
        for index, (_, markup) in enumerate(items)
    )
    rows = (len(items) + COLUMNS - 1) // COLUMNS
    page = (
        '<!DOCTYPE html><html lang="en"><head><style>'
        "html,body{margin:0;overflow:hidden;background:white}svg{display:block}"
        "</style></head><body>" + body + "</body></html>"
    )
    return page, (COLUMNS * CELL_WIDTH, rows * CELL_HEIGHT)


def backdrop_page(declarations: str) -> str:
    return (
        "<!DOCTYPE html><html><head><style>"
        "html,body{margin:0;overflow:hidden;background:white}"
        "dialog{margin:0;padding:0;border:none;outline:none;width:10px;height:10px;"
        "font-size:10px;background-color:rgb(0,255,0)}"
        "dialog::backdrop{" + declarations + "}"
        "</style></head><body><dialog></dialog>"
        "<script>document.querySelector('dialog').showModal()</script></body></html>"
    )


def load_harness():
    path = ROOT / "tools/accountability/run_all_pixel_comparisons.py"
    spec = importlib.util.spec_from_file_location("run_all_pixel_comparisons", path)
    harness = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(harness)
    return harness


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--check", action="store_true", help="fail unless a recapture matches")
    args = parser.parse_args()
    output = subprocess.run([str(args.chrome), "--version"], capture_output=True, text=True).stdout
    version = output.strip().split()[-1] if output.strip() else ""
    if version != EXPECTED_CHROMIUM:
        raise SystemExit(f"expected Chromium {EXPECTED_CHROMIUM}, found {version!r}")
    harness = load_harness()
    sheet, sheet_size = svg_sheet()
    pages = [("svg", sheet, sheet_size, SVG_SCALES)] + [
        (f"backdrop-{name}", backdrop_page(declarations), BACKDROP_VIEWPORT, BACKDROP_SCALES)
        for name, declarations in cases("backdrops.txt")
    ]
    with tempfile.TemporaryDirectory(prefix="div-area-paint-oracle-") as directory:
        directory = Path(directory)
        files = {}
        for name, page, (width, height), scales in pages:
            path = directory / f"{name}.html"
            path.write_text(page, encoding="utf-8")
            for scale in scales:
                frame = f"{name}-{scale}.png"
                if not harness.render_chrome(
                    str(path), str(directory / frame), str(args.chrome), str(args.chrome.parent),
                    logical_width=width, logical_height=height, device_scale=float(scale),
                ):
                    raise SystemExit(f"Chromium capture of {name} failed at scale {scale}")
                files[frame] = sha256(directory / frame)
        manifest = {
            "chromium": EXPECTED_CHROMIUM,
            "chrome_sha256": sha256(args.chrome),
            "platform": "linux",
            "cases": {name: sha256(EVIDENCE / name) for name in ("svg.txt", "backdrops.txt")},
            "files": files,
        }
        if args.check:
            committed = json.loads((EVIDENCE / "manifest.json").read_text(encoding="utf-8"))
            if committed != manifest:
                raise SystemExit("recapture differs from the committed fixtures")
            print(f"recapture matches the committed fixtures ({len(files)} frames)")
            return 0
        for name in files:
            shutil.copyfile(directory / name, EVIDENCE / name)
    (EVIDENCE / "manifest.json").write_text(
        json.dumps(manifest, indent=1) + "\n", encoding="utf-8", newline="\n"
    )
    print(f"wrote {len(files)} frames to {EVIDENCE}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
