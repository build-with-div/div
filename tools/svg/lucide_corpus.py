#!/usr/bin/env python3
"""Capture the Lucide icon gate of RFC 0009 from pinned Chromium.

RFC 0009's V1 stage 1 gate checks the 20 Lucide icons the components track
vendors (`tests/fidelity/components/assets/icons/lucide`, `lucide-static`
1.70.0, ISC) in 32 variants each, 640 captures in all:

- inline `<svg>` and `<img>` (the same icon file as a data URL);
- 16 and 24 CSS pixels;
- at an integer origin and at an origin offset by half a pixel on both axes;
- two colour pairs: dark ink on white and light ink on near-black;
- at device scales 1 and 2 (real zoom, RFC 0010).

Each scale is one sheet: one row per icon, one 32-pixel slot per variant,
the slot filled with the pair's background and the icon placed 4 pixels in
(plus the half-pixel offset). An inline icon takes its colour from the slot's
CSS `color` through `currentColor`. An image can't see the page's colour, so
its file gets the pair's ink as a `color` attribute on the root `<svg>`; no
other byte of the icon changes.

The capture goes through `render_chrome` in
`tools/accountability/run_all_pixel_comparisons.py`. The output for one OS:

- `<prefix>.json`: the cases, their slots and markup, and each sheet's PNG
  hash;
- `<prefix>-<scale>x.png`: Chromium's screenshot of each sheet.

    lucide_corpus.py list
    lucide_corpus.py capture --chrome PATH --output-prefix \\
        tests/fidelity/fixtures/svg-lucide-v1/chromium-linux
    lucide_corpus.py check tests/fidelity/fixtures/svg-lucide-v1/chromium-linux
    lucide_corpus.py pages --output-dir DIR

`pages` writes the sheets' HTML (`sheet-1x.html`, `sheet-2x.html`), the exact
pages Chromium was shown, for Div's renderer to load.

`check` needs no browser: it fails unless the fixture's cases, pages and
PNG hashes are the ones this script and the icon files give today.
"""

from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import sys
import tempfile
import time
import urllib.parse
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import paint_corpus  # noqa: E402

pixel_runner = paint_corpus.pixel_runner
SCHEMA = "div-svg-lucide-corpus-v1"
SLOT = 32
INSET = 4
KINDS = ("inline", "img")
SIZES = (16, 24)
ORIGINS = (("integer", 0.0), ("half", 0.5))
# (name, ink, background)
PAIRS = (("light", "#09090b", "#ffffff"), ("dark", "#fafafa", "#09090b"))
SCALES = (1, 2)


def icon_names() -> list[str]:
    names = sorted(p.stem for p in paint_corpus.LUCIDE.glob("*.svg"))
    assert len(names) == 20, names
    return names


def image_markup(svg: str, ink: str) -> str:
    """The icon as an image file: the same markup with the ink on the root."""
    assert svg.startswith("<svg ") and ' color="' not in svg, svg
    return f'<svg color="{ink}" ' + svg[len("<svg "):]


def data_url(svg: str) -> str:
    return "data:image/svg+xml," + urllib.parse.quote(svg, safe="")


def cases() -> list[dict]:
    out = []
    for name in icon_names():
        for kind in KINDS:
            for size in SIZES:
                svg = paint_corpus.lucide_markup(name, size)
                for origin, offset in ORIGINS:
                    for pair, ink, background in PAIRS:
                        c = {
                            "id": f"lucide/{name}/{kind}-{size}-{origin}-{pair}",
                            "icon": name, "kind": kind, "size": size,
                            "offset": [offset, offset], "ink": ink,
                            "background": background,
                        }
                        if kind == "inline":
                            c["svg"] = svg
                        else:
                            c["svg"] = image_markup(svg, ink)
                            c["src"] = data_url(c["svg"])
                        out.append(c)
    return out


def sheets() -> list[dict]:
    everything = cases()
    per_icon = len(KINDS) * len(SIZES) * len(ORIGINS) * len(PAIRS)
    assert len(everything) == 20 * per_icon == 320
    return [{"scale": s, "cases": [dict(c) for c in everything]} for s in SCALES]


def layout(sheet: dict) -> None:
    """One row per icon, one slot per variant."""
    per_icon = len(KINDS) * len(SIZES) * len(ORIGINS) * len(PAIRS)
    for index, c in enumerate(sheet["cases"]):
        c["slot"] = [(index % per_icon) * SLOT, (index // per_icon) * SLOT, SLOT, SLOT]
        c["x"] = c["slot"][0] + INSET + c["offset"][0]
        c["y"] = c["slot"][1] + INSET + c["offset"][1]
        assert INSET + c["offset"][0] + c["size"] < SLOT
    sheet["width"] = per_icon * SLOT
    sheet["height"] = (len(sheet["cases"]) // per_icon) * SLOT


def page_html(sheet: dict) -> str:
    parts = []
    for c in sheet["cases"]:
        left, top = c["slot"][0], c["slot"][1]
        if c["kind"] == "inline":
            icon = c["svg"]
        else:
            icon = f'<img src="{c["src"]}" width="{c["size"]}" height="{c["size"]}" alt="">'
        parts.append(
            f'<div style="left:{left}px;top:{top}px;width:{SLOT}px;height:{SLOT}px;'
            f'background:{c["background"]};color:{c["ink"]}">'
            f'<div style="left:{INSET + c["offset"][0]}px;top:{INSET + c["offset"][1]}px">'
            f"{icon}</div></div>"
        )
    return ("<!doctype html><meta charset=utf-8>"
            "<style>html{overflow:hidden;background:#fff}body{margin:0}"
            "div{position:absolute}svg,img{display:block}</style>\n"
            + "\n".join(parts) + "\n")


def corpus_sha256(all_sheets: list[dict]) -> str:
    text = json.dumps([{k: v for k, v in s.items() if not k.startswith("png")}
                       for s in all_sheets], sort_keys=True)
    return hashlib.sha256(text.encode()).hexdigest()


def check(prefix: Path, all_sheets: list[dict]) -> int:
    fixture = json.loads((prefix.parent / f"{prefix.name}.json").read_text(encoding="utf-8"))
    problems = []
    if fixture.get("schema") != SCHEMA:
        problems.append(f"schema {fixture.get('schema')!r}")
    if not fixture.get("pinned") or paint_corpus.EXPECTED_CHROMIUM not in fixture.get("chromium", ""):
        problems.append(f"not the pinned Chromium: {fixture.get('chromium')!r}")
    for sheet in all_sheets:
        sheet["method"] = pixel_runner.device_scale_method(sheet["scale"])
        sheet["page_sha256"] = hashlib.sha256(page_html(sheet).encode("utf-8")).hexdigest()
    if fixture.get("corpus_sha256") != corpus_sha256(all_sheets):
        problems.append("the corpus hash differs from this script's")
    stored = fixture.get("sheets", [])
    if len(stored) != len(all_sheets):
        problems.append(f"{len(stored)} sheets, this script has {len(all_sheets)}")
    for mine, theirs in zip(all_sheets, stored):
        for key, value in mine.items():
            if key != "cases" and theirs.get(key) != value:
                problems.append(f"{mine['scale']}x sheet: {key} differs")
        if theirs.get("cases") != mine["cases"]:
            ids = [c["id"] for c, d in zip(mine["cases"], theirs.get("cases", [])) if c != d]
            problems.append(f"{mine['scale']}x sheet: cases differ "
                            f"({len(theirs.get('cases', []))} stored; first different: {ids[:3]})")
    for sheet in fixture.get("sheets", []):
        png = prefix.parent / sheet["png"]
        got = hashlib.sha256(png.read_bytes()).hexdigest() if png.exists() else "missing"
        if got != sheet["png_sha256"]:
            problems.append(f"{sheet['png']}: sha256 {got}, fixture says {sheet['png_sha256']}")
    for p in problems:
        print(f"lucide_corpus check: {p}", file=sys.stderr)
    if not problems:
        print(f"lucide_corpus check: {prefix} is current "
              f"({sum(len(s['cases']) for s in all_sheets)} captures)")
    return 1 if problems else 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("list")
    cap = sub.add_parser("capture")
    cap.add_argument("--chrome", type=Path, required=True)
    cap.add_argument("--output-prefix", type=Path, required=True)
    chk = sub.add_parser("check")
    chk.add_argument("prefix", type=Path)
    pgs = sub.add_parser("pages")
    pgs.add_argument("--output-dir", type=Path, required=True)
    args = parser.parse_args()

    all_sheets = sheets()
    for sheet in all_sheets:
        ids = [c["id"] for c in sheet["cases"]]
        if len(set(ids)) != len(ids):
            raise SystemExit("duplicate case ids")
        layout(sheet)
    if args.command == "list":
        for sheet in all_sheets:
            for c in sheet["cases"]:
                print(f'{sheet["scale"]}x\t{c["id"]}\t{c["x"]},{c["y"]}')
        print(f"{sum(len(s['cases']) for s in all_sheets)} captures", file=sys.stderr)
        return 0
    if args.command == "check":
        return check(args.prefix, all_sheets)
    if args.command == "pages":
        args.output_dir.mkdir(parents=True, exist_ok=True)
        for sheet in all_sheets:
            page = args.output_dir / f"sheet-{sheet['scale']}x.html"
            page.write_text(page_html(sheet), encoding="utf-8", newline="\n")
            print(f"{page} sha256 {hashlib.sha256(page.read_bytes()).hexdigest()}")
        return 0

    version = paint_corpus.browser_version(args.chrome)
    prefix = args.output_prefix
    prefix.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="div-svg-lucide-", ignore_cleanup_errors=True) as tmp:
        for sheet in all_sheets:
            page = Path(tmp) / f"sheet-{sheet['scale']}x.html"
            page.write_text(page_html(sheet), encoding="utf-8", newline="\n")
            png = prefix.parent / f"{prefix.name}-{sheet['scale']}x.png"
            for attempt in range(3):
                if pixel_runner.render_chrome(
                    str(page), str(png), str(args.chrome), str(args.chrome.parent),
                    logical_width=sheet["width"], logical_height=sheet["height"],
                    device_scale=float(sheet["scale"]),
                ):
                    break
                print(f"{sheet['scale']}x capture attempt {attempt + 1} failed", file=sys.stderr)
                time.sleep(1)
            else:
                raise SystemExit(f"could not capture the {sheet['scale']}x sheet")
            sheet["png"] = png.name
            sheet["png_sha256"] = hashlib.sha256(png.read_bytes()).hexdigest()
            sheet["method"] = pixel_runner.device_scale_method(sheet["scale"])
            sheet["page_sha256"] = hashlib.sha256(page.read_bytes()).hexdigest()

    header = {
        "schema": SCHEMA,
        "captured": datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds"),
        "chromium": version,
        "pinned": paint_corpus.EXPECTED_CHROMIUM in version,
        "platform": sys.platform,
        "corpus_sha256": corpus_sha256(all_sheets),
    }
    lines = ["{"]
    lines += [f"{json.dumps(k)}: {json.dumps(v)}," for k, v in sorted(header.items())]
    lines.append('"sheets": [')
    sheet_texts = []
    for sheet in all_sheets:
        meta = {k: v for k, v in sheet.items() if k != "cases"}
        body = ",\n".join(json.dumps(c, sort_keys=True) for c in sheet["cases"])
        sheet_texts.append(json.dumps(meta, sort_keys=True)[:-1] + ', "cases": [\n' + body + "]}")
    lines.append(",\n".join(sheet_texts))
    lines.append("]}")
    out = prefix.parent / f"{prefix.name}.json"
    out.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    json.loads(out.read_text(encoding="utf-8"))
    print(f"captured {[len(s['cases']) for s in all_sheets]} cases from {version} into {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
