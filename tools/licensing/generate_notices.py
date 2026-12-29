#!/usr/bin/env python3
"""Generate NOTICE and each crate's THIRD_PARTY.md from licensing/ledger.toml.

    python tools/licensing/generate_notices.py           # write the files
    python tools/licensing/generate_notices.py --check   # fail if any differs

A crate gets a THIRD_PARTY.md when the ledger records a port into one of
its files or material it bundles. `--check` also fails on a THIRD_PARTY.md
that the ledger no longer produces.
"""

from __future__ import annotations

import argparse
import sys
from collections import defaultdict
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.licensing import vulkan_notices  # noqa: E402
from tools.licensing.common import ROOT, Ledger, LedgerError, Material, Source, load_ledger  # noqa: E402

MARKER = ("<!-- Generated from licensing/ledger.toml by tools/licensing/generate_notices.py. "
          "Do not edit by hand. -->")
TREE_NOTICE = "chromium-147"


def crate_of(path: str, crates: list[str]) -> str | None:
    best = None
    for crate in crates:
        if path.startswith(crate + "/") and (best is None or len(crate) > len(best)):
            best = crate
    return best


def all_crates(root: Path) -> list[str]:
    return sorted(str(p.parent.relative_to(root).as_posix()) for p in root.glob("crates/*/Cargo.toml"))


def notice_text(ledger: Ledger, notice_id: str, root: Path) -> str:
    return (root / ledger.notices[notice_id].file).read_text(encoding="utf-8").rstrip("\n") + "\n"


def code(text: str) -> str:
    return f"`{text}`"


def fence(text: str) -> list[str]:
    return ["```text", *text.rstrip("\n").split("\n"), "```"]


def ported_list(files: list[str], strip: str = "") -> str:
    shown = [code(f[len(strip):] if strip and f.startswith(strip) else f) for f in files]
    if len(shown) <= 2:
        return " and ".join(shown)
    return ", ".join(shown[:-1]) + " and " + shown[-1]


def source_sections(ledger: Ledger, sources: list[Source], root: Path, strip: str, level: str) -> list[str]:
    """Markdown for the ported sources: one table under the tree licence,
    then one section per notice of its own."""
    lines: list[str] = []
    tree = [s for s in sources if s.notice == TREE_NOTICE]
    own: dict[str, list[Source]] = defaultdict(list)
    for source in sources:
        if source.notice != TREE_NOTICE:
            own[source.notice].append(source)
    if tree:
        lines += [f"{level} Files under the Chromium licence", "",
                  "These files say they are governed by a BSD-style licence found in Chromium's",
                  "`LICENSE` file, which follows the table.", "",
                  "| Ledger id | File | Revision | Copyright | Ported to |",
                  "| --- | --- | --- | --- | --- |"]
        for s in tree:
            name = code(s.path) + (f" ({s.note})" if s.note else "")
            lines.append(f"| {s.id} | {name} | {s.revision} | {('Copyright ' + s.copyright) if s.copyright else 'The Chromium Authors'} | "
                         f"{ported_list([f for f in s.ported_to if f.startswith(strip)] or s.ported_to, strip)} |")
        lines += ["", *fence(notice_text(ledger, TREE_NOTICE, root)), ""]
    if own:
        lines += [f"{level} Files with their own notices", ""]
        for notice_id in sorted(own, key=lambda n: min(s.id for s in own[n])):
            group = sorted(own[notice_id], key=lambda s: s.id)
            names = " and ".join(code(s.path) for s in group)
            ids = ", ".join(s.id for s in group)
            targets = sorted({f for s in group for f in s.ported_to if f.startswith(strip)} or
                             {f for s in group for f in s.ported_to})
            lines += [f"{level}# {names} ({ids})", "",
                      f"Revision {group[0].revision}. Ported to {ported_list(targets, strip)}."]
            description = ledger.notices[notice_id].description
            if description:
                lines += ["", description]
            lines += ["", *fence(notice_text(ledger, notice_id, root)), ""]
    return lines


def earlier_versions(ledger: Ledger, sources: list[Source], root: Path, strip: str, level: str,
                     name: str) -> list[str]:
    """Retired sources: the files earlier versions contained, and the notices
    those versions carry."""
    lines = [f"{level} Earlier versions", "",
             f"Earlier versions of `{name}` contained code ported from the upstream files below. The ledger",
             "records the commit that replaced each Div file with Div's own code. The notices stay for the",
             "versions that contained the files.", "",
             "| Ledger id | File | Revision | Ported to | Replaced in |",
             "| --- | --- | --- | --- | --- |"]
    for s in sources:
        targets = [f for f in s.ported_to if f.startswith(strip)] or s.ported_to
        lines.append(f"| {s.id} | {code(s.path)} | {s.revision} | {ported_list(targets, strip)} | "
                     f"{s.retired_in[:12]} |")
    lines.append("")
    for notice_id in sorted({s.notice for s in sources}, key=lambda n: min(s.id for s in sources if s.notice == n)):
        ids = ", ".join(s.id for s in sources if s.notice == notice_id)
        lines += [f"Notice for {ids}:", "", *fence(notice_text(ledger, notice_id, root)), ""]
    return lines


def material_table(materials: list[Material]) -> list[str]:
    lines = ["| Material | Version | License | Where | How it is used |", "| --- | --- | --- | --- | --- |"]
    for m in materials:
        lines.append(f"| {m.name} | {m.version} | {m.licence_display or m.spdx} | {m.where} | {m.use} |")
    return lines


def crate_file(ledger: Ledger, crate: str, root: Path) -> str:
    sources = sorted((s for s in ledger.sources if not s.retired
                      and any(f.startswith(crate + "/") for f in s.ported_to)), key=lambda s: s.id)
    retired = sorted((s for s in ledger.sources if s.retired
                      and any(f.startswith(crate + "/") for f in s.ported_to)), key=lambda s: s.id)
    materials = [m for m in ledger.materials if crate in m.crates]
    notes = ledger.crates.get(crate)
    name = Path(crate).name
    title = notes.title if notes and notes.title else f"Third-party notices for {name}"
    lines = [f"# {title}", "", MARKER, ""]
    if notes and notes.intro:
        lines += [notes.intro.rstrip("\n"), ""]
    elif sources:
        lines += [f"`{name}` contains code ported from the upstream files below, at the revisions",
                  "shown. Their notices follow, as their licences require. Each row's ledger id is",
                  "its entry in `licensing/ledger.toml`.", ""]
    if sources:
        lines += source_sections(ledger, sources, root, crate + "/", "##")
    if materials:
        if sources:
            lines += ["## Bundled material", ""]
        lines += material_table(materials) + [""]
    if retired:
        lines += earlier_versions(ledger, retired, root, crate + "/", "##", name)
    if notes and notes.outro:
        lines += [notes.outro.rstrip("\n"), ""]
    return "\n".join(lines).rstrip("\n") + "\n"


def notice_file(ledger: Ledger, root: Path) -> str:
    lines = ["Div", "Copyright 2026 Div Contributors", "",
             "Div is licensed under the Apache License, Version 2.0 (see LICENSE). It",
             "contains code ported from the third-party sources below and bundles the",
             "third-party material listed at the end, under the licences reproduced or",
             "referenced here. Each entry's id is its record in licensing/ledger.toml.", "",
             "This file is generated from licensing/ledger.toml by",
             "tools/licensing/generate_notices.py. Do not edit it by hand.", ""]
    ported = sorted((s for s in ledger.sources if s.ported_to), key=lambda s: s.id)
    by_upstream: dict[str, list[Source]] = defaultdict(list)
    for source in ported:
        by_upstream[source.upstream].append(source)
    for upstream, sources in sorted(by_upstream.items()):
        name = ledger.upstreams[upstream]["name"]
        lines += ["=" * 78, f"{name}", "=" * 78, ""]
        tree = [s for s in sources if s.notice == TREE_NOTICE]
        if tree:
            lines += [f"Files governed by {name}'s LICENSE ({ledger.notices[TREE_NOTICE].spdx}):", ""]
            for s in tree:
                lines += notice_entry(s)
            lines += ["", notice_text(ledger, TREE_NOTICE, root).rstrip("\n"), ""]
        own: dict[str, list[Source]] = defaultdict(list)
        for s in sources:
            if s.notice != TREE_NOTICE:
                own[s.notice].append(s)
        for notice_id in sorted(own, key=lambda n: min(s.id for s in own[n])):
            group = sorted(own[notice_id], key=lambda s: s.id)
            lines.append("-" * 78)
            for s in group:
                lines += notice_entry(s)
            lines += ["", notice_text(ledger, notice_id, root).rstrip("\n"), ""]
    lines += ["=" * 78, "Bundled third-party material", "=" * 78, "",
              "Fonts and data are redistributed unmodified, unless their entry says otherwise,",
              "under their own licences, whose texts are in the files named here.", ""]
    for m in sorted(ledger.materials, key=lambda m: m.id):
        notice = ledger.notices[m.notice].file if m.notice in ledger.notices else m.notice
        lines.append(f"  {m.id}  {strip_markdown(m.name)} {strip_markdown(m.version)}: {m.spdx}"
                     + (f"; licence text in {notice}" if notice else ""))
    return "\n".join(lines).rstrip("\n") + "\n"


def notice_entry(s: Source) -> list[str]:
    where = f"         ported to {', '.join(s.ported_to)}"
    if s.retired:
        where += f" in earlier versions; replaced in {s.retired_in[:12]}"
    return [f"  {s.id}  {s.path} @ {s.revision}", where]


def strip_markdown(text: str) -> str:
    return text.replace("`", "")


def outputs(ledger: Ledger, root: Path) -> dict[str, str]:
    crates = all_crates(root)
    wanted: set[str] = set()
    for source in ledger.sources:
        for file in source.ported_to:
            crate = crate_of(file, crates)
            if crate:
                wanted.add(crate)
    for material in ledger.materials:
        wanted.update(material.crates)
    files = {"NOTICE": notice_file(ledger, root)}
    files.update(vulkan_notices.generated(ledger, root))
    for crate in sorted(wanted):
        files[f"{crate}/THIRD_PARTY.md"] = crate_file(ledger, crate, root)
    return files


def main(argv: list[str] | None = None, root: Path = ROOT) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--check", action="store_true", help="fail if a generated file differs")
    args = parser.parse_args(argv)
    try:
        ledger = load_ledger(root / "licensing" / "ledger.toml", root)
    except LedgerError as error:
        print(f"licensing/ledger.toml is invalid:\n{error}", file=sys.stderr)
        return 1
    files = outputs(ledger, root)
    stale = sorted(str(p.relative_to(root).as_posix()) for p in root.glob("crates/*/THIRD_PARTY.md")
                   if str(p.relative_to(root).as_posix()) not in files)
    if args.check:
        bad = [name for name, text in files.items()
               if not (root / name).is_file() or (root / name).read_bytes() != text.encode("utf-8")]
        for name in bad:
            print(f"{name} is out of date; run tools/licensing/generate_notices.py", file=sys.stderr)
        for name in stale:
            print(f"{name} is not produced by the ledger; record its sources there", file=sys.stderr)
        if bad or stale:
            return 1
        print(f"notices match the ledger: {len(files)} files")
        return 0
    for name, text in files.items():
        (root / name).write_bytes(text.encode("utf-8"))
    for name in stale:
        print(f"warning: {name} is not produced by the ledger", file=sys.stderr)
    print(f"wrote {len(files)} files")
    return 1 if stale else 0


if __name__ == "__main__":
    raise SystemExit(main())
