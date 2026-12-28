#!/usr/bin/env python3
"""Compare Div's PDF files with what pinned Chromium 147 prints.

    DIV_PRINT_PDFS=<directory> cargo test -p divui --test print_oracle
    python3 tools/qualification/check_print_pdfs.py <directory>

Each file is read back like Chromium's own (`print_pdf_reader.py`), painted at
96 pixels per inch and compared with the recording: every pixel of every page,
and the text. A page with an edge between two pixels is compared by its text.
The cases in `div-gaps.json` are left out.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).parent))
import capture_print_oracle  # noqa: E402
import print_pdf_reader  # noqa: E402


def painted(page: dict) -> bytes | None:
    width, height = (round(side) for side in page["size"])
    rows = [bytearray(b"\xff" * 3 * width) for _ in range(height)]
    for left, top, across, down, color in page["rects"]:
        if any(abs(side - round(side)) > 0.02 for side in (left, top, across, down)):
            return None
        left, top, right, bottom = (round(side) for side in (left, top, left + across, top + down))
        left, right = max(left, 0), min(right, width)
        for row in rows[max(top, 0):max(bottom, 0)]:
            row[left * 3:right * 3] = bytes.fromhex(color[1:]) * max(right - left, 0)
    return b"".join(rows)


def difference(found: list[dict], expected: list[dict]) -> str | None:
    if len(found) != len(expected):
        return f"{len(found)} pages, Chromium {len(expected)}"
    for number, (one, other) in enumerate(zip(found, expected), 1):
        if any(abs(a - b) > 1 for a, b in zip(one["size"], other["size"])):
            return f"page {number}: size {one['size']}, Chromium {other['size']}"
        if sorted(one["text"].replace(" ", "")) != sorted(other["text"].replace(" ", "")):
            return f"page {number}: text {one['text']!r}, Chromium {other['text']!r}"
        one, other = painted({**one, "size": other["size"]}), painted(other)
        if one and other and one != other:
            return f"page {number}: another picture"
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
            found = [capture_print_oracle.picture(page) for page in print_pdf_reader.read(data)]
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
