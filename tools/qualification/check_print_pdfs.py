#!/usr/bin/env python3
"""Compare Div's PDF files with what pinned Chromium 147 prints.

    DIV_PRINT_PDFS=<directory> cargo test -p divui --test print_oracle
    python3 tools/qualification/check_print_pdfs.py <directory>

Each file is read back like Chromium's own (`print_pdf_reader.py`), painted at
96 pixels per inch and compared with the recording: the text, and every pixel
of every page that no edge goes through.
The cases in `div-gaps.json` are left out.
"""
from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).parent))
import capture_print_oracle  # noqa: E402


def painted(page: dict) -> list[list[str | None]]:
    """The page's pixels, with `None` for one that an edge goes through."""
    width, height = (round(side) for side in page["size"])
    rows = [["#ffffff"] * width for _ in range(height)]
    near = lambda side: round(side) if abs(side - round(side)) <= 0.02 else side  # noqa: E731
    for left, top, across, down, color in page["rects"]:
        left, top, right, bottom = (near(side) for side in (left, top, left + across, top + down))
        inner = max(math.ceil(left), 0), min(math.floor(right), width)
        for y in range(max(math.floor(top), 0), min(math.ceil(bottom), height)):
            row = rows[y]
            is_covered = top <= y and y + 1 <= bottom
            if is_covered and inner[1] > inner[0]:
                row[inner[0]:inner[1]] = [color] * (inner[1] - inner[0])
            for x in range(max(math.floor(left), 0), min(math.ceil(right), width)):
                if is_covered and inner[0] <= x < inner[1]:
                    continue
                if row[x] != color:
                    row[x] = None
    return rows


def different_links(one: dict, other: dict) -> str | None:
    """Compare the links by the whole pixels that those to one target cover."""
    areas = []
    for page in (one, other):
        covered, touched = {}, {}
        for left, top, across, down, target in page.get("links", []):
            if target is None:
                continue
            if isinstance(target, list):
                target = f"page {target[0]} at {round(target[1])}"
            right, bottom = left + across, top + down
            for kinds, x, y in (
                (covered, range(math.ceil(left), math.floor(right)), range(math.ceil(top), math.floor(bottom))),
                (touched, range(math.floor(left), math.ceil(right)), range(math.floor(top), math.ceil(bottom))),
            ):
                kinds.setdefault(target, set()).update((a, b) for a in x for b in y)
        areas.append((covered, touched))
    for (covered, _), (_, touched) in (areas, areas[::-1]):
        for target, pixels in covered.items():
            if not pixels <= touched.get(target, set()):
                return f"links {one.get('links')}, Chromium {other.get('links')}"
    return None


def difference(found: list[dict], expected: list[dict]) -> str | None:
    if len(found) != len(expected):
        return f"{len(found)} pages, Chromium {len(expected)}"
    for number, (one, other) in enumerate(zip(found, expected), 1):
        # A page of Div's file has whole pixels, and one of Chromium's whole
        # 1/300 inches. `print_oracle.rs` compares the size without this half.
        if any(abs(a - b) > 1.5 for a, b in zip(one["size"], other["size"])):
            return f"page {number}: size {one['size']}, Chromium {other['size']}"
        if sorted(one["text"].replace(" ", "")) != sorted(other["text"].replace(" ", "")):
            return f"page {number}: text {one['text']!r}, Chromium {other['text']!r}"
        if problem := different_links(one, other):
            return f"page {number}: {problem}"
        pictures = painted({**one, "size": other["size"]}), painted(other)
        for y, rows in enumerate(zip(*pictures)):
            for x, (pixel, expected) in enumerate(zip(*rows)):
                if pixel and expected and pixel != expected:
                    return f"page {number}: {pixel} at {x},{y}, Chromium {expected}"
    return None


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("directory", type=Path)
    parser.add_argument("--oracle", type=Path, default=capture_print_oracle.FIXTURES / "chromium-linux.json")
    args = parser.parse_args()
    gaps = json.loads((capture_print_oracle.FIXTURES / "div-gaps.json").read_text(encoding="utf-8"))["cases"]
    cases = json.loads(args.oracle.read_text(encoding="utf-8"))["cases"]
    wrong = []
    for name, case in cases.items():
        if name in gaps:
            continue
        data = (args.directory / f"{name.replace(':', '=')}.pdf").read_bytes()
        try:
            found = capture_print_oracle.read(data)
        except SystemExit as problem:
            wrong.append(f"{name}: {problem}")
            continue
        if problem := difference(found, case["pages"]):
            wrong.append(f"{name}: {problem}")
    print("\n".join(wrong))
    print(f"{len(cases) - len(gaps)} files, {len(wrong)} differ")
    return 1 if wrong else 0


if __name__ == "__main__":
    raise SystemExit(main())
