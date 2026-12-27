#!/usr/bin/env python3
"""Summarise comparisons with Chrome per CSS area and property.

Reads complete census and coverage results (a directory per run holding
`*-summary.json` and `<profile>/<test id>/test.html`) and writes the counts
the website's support page shows. Only counts are written: no test content.

    python tools/site/support_matrix.py --date 2026-12-10 \
        --run <results>/expanded-head --run <results>/coverage-head
    ... --check            fail when the committed data differs
    ... --table areas.md   also write the per-area Markdown table

A property is counted for the tests whose own CSS writes its name. A
shorthand is counted under its own name, not under its longhands.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PROPERTIES = ROOT / "site/src/data/properties.json"
OUTPUT = ROOT / "site/src/data/support.json"

SHORTHANDS = (
    "background", "border", "border-bottom", "border-color", "border-left",
    "border-radius", "border-right", "border-style", "border-top",
    "border-width", "column-rule", "columns", "flex", "flex-flow", "font",
    "gap", "grid", "grid-area", "grid-column", "grid-row", "grid-template",
    "inset", "list-style", "margin", "outline", "overflow", "padding",
    "place-content", "place-items", "place-self", "text-decoration",
)

# The blocks the harness adds to every test page; they say nothing about it.
HARNESS = re.compile(r'<style style="display:none!important">.*?</style>', re.S)
STYLE_BLOCK = re.compile(r"<style\b[^>]*>(.*?)</style>", re.S | re.I)
STYLE_ATTRIBUTE = re.compile(r"""\sstyle\s*=\s*("([^"]*)"|'([^']*)')""", re.I)
COMMENT = re.compile(r"/\*.*?\*/", re.S)
DECLARATION = re.compile(r"(?:^|[{;])\s*([a-zA-Z-]+)\s*:(?=[^{}]*?(?:;|\}|$))")


def declared_names(html: str) -> set[str]:
    """The property names a test page's own CSS declares."""
    html = HARNESS.sub("", html)
    css = [COMMENT.sub("", block) for block in STYLE_BLOCK.findall(html)]
    markup = STYLE_BLOCK.sub("", html)
    css += [double or single for _, double, single in STYLE_ATTRIBUTE.findall(markup)]
    return {name.lower() for text in css for name in DECLARATION.findall(text)}


def read_run(directory: Path) -> tuple[dict, dict[str, set[str]]]:
    """A run's summary and the property names each of its tests declares."""
    summaries = sorted(directory.glob("*-summary.json"))
    if len(summaries) != 1:
        raise SystemExit(f"{directory}: expected one *-summary.json, found {len(summaries)}")
    summary = json.loads(summaries[0].read_text(encoding="utf-8"))
    pages = directory / summary["profiles"][0]["profile"]
    names = {}
    for test in summary["profiles"][0]["tests"]:
        page = pages / test["id"] / "test.html"
        names[test["id"]] = declared_names(page.read_text(encoding="utf-8"))
    return summary, names


def summarize(runs: list[tuple[dict, dict[str, set[str]]]], known: list[str], date: str) -> dict:
    """Counts per area and profile, and per known property."""
    areas: dict[tuple[str, str], dict[str, list[int]]] = {}
    properties = {name: [0, 0] for name in sorted(set(known) | set(SHORTHANDS))}
    scales: dict[str, float] = {}
    commits = set()
    for summary, names in runs:
        commits.add(summary["commit"])
        exact_total = total = 0
        for profile in summary["profiles"]:
            key = profile["profile"]
            scales[key] = profile["device_scale"]
            for test in profile["tests"]:
                exact = test["status"] == "exact"
                total += 1
                exact_total += exact
                area = (summary["suite"], test["id"].split("/")[1])
                cell = areas.setdefault(area, {}).setdefault(key, [0, 0])
                cell[0] += exact
                cell[1] += 1
                for name in names[test["id"]]:
                    if name in properties:
                        properties[name][0] += exact
                        properties[name][1] += 1
        expected = (summary["results"]["exact"], summary["results"]["total"])
        if (exact_total, total) != expected:
            raise SystemExit(f"{summary['suite']}: counted {exact_total}/{total}, the summary says {expected}")
    if len(commits) != 1:
        raise SystemExit(f"the runs are of different commits: {sorted(commits)}")
    return {
        "commit": commits.pop(),
        "date": date,
        "profiles": [{"name": name, "scale": scales[name]} for name in sorted(scales, key=lambda n: (scales[n], n))],
        "areas": [
            {"suite": suite, "area": area, "profiles": cells}
            for (suite, area), cells in sorted(areas.items())
        ],
        # [exact, total]; [0, 0] is "not measured".
        "properties": properties,
    }


def table(data: dict) -> str:
    """The per-area counts as a Markdown table: exact of measured."""
    names = [profile["name"] for profile in data["profiles"]]
    lines = [
        f"Commit {data['commit'][:10]}, {data['date']}. Exact / compared.",
        "",
        "| Suite | Area | " + " | ".join(names) + " |",
        "| --- | --- |" + " ---: |" * len(names),
    ]
    for row in data["areas"]:
        cells = [
            "{}/{}".format(*row["profiles"][name]) if name in row["profiles"] else "not measured"
            for name in names
        ]
        lines.append(f"| {row['suite']} | {row['area']} | " + " | ".join(cells) + " |")
    return "\n".join(lines) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--run", action="append", required=True, type=Path)
    parser.add_argument("--date", required=True, help="when the runs were made")
    parser.add_argument("--out", type=Path, default=OUTPUT)
    parser.add_argument("--table", type=Path)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args(argv)
    known = [entry["property"] for entry in json.loads(PROPERTIES.read_text(encoding="utf-8"))["properties"]]
    data = summarize([read_run(run) for run in args.run], known, args.date)
    text = json.dumps(data, indent=1) + "\n"
    if args.table:
        args.table.write_text(table(data), encoding="utf-8", newline="\n")
    if args.check:
        if args.out.read_text(encoding="utf-8") != text:
            print(f"{args.out} differs from these results", file=sys.stderr)
            return 1
        return 0
    args.out.write_text(text, encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
