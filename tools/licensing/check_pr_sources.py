#!/usr/bin/env python3
"""Check the Sources section of a pull request description (LICENSING.md).

    PR_BODY="$(gh pr view N --json body -q .body)" \
        python tools/licensing/check_pr_sources.py --base <base commit>
    python tools/licensing/check_pr_sources.py --body-file body.md --base <base commit>

The description must have a `## Sources` section with text outside HTML
comments. Every ledger source or material that the change adds to
licensing/ledger.toml must be named there by its id (L0042, M0007).
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
import tomllib
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.licensing.common import ROOT  # noqa: E402

LEDGER = "licensing/ledger.toml"
_HEADING = re.compile(r"^#{1,6}\s+(.*?)\s*#*\s*$")
_COMMENT = re.compile(r"<!--.*?-->", re.S)


def sources_section(body: str) -> str | None:
    """The text of the `Sources` section, without HTML comments, or None."""
    body = _COMMENT.sub("", body.replace("\r\n", "\n"))
    section: list[str] | None = None
    for line in body.split("\n"):
        heading = _HEADING.match(line)
        if heading:
            if section is not None:
                break
            if heading.group(1).strip().lower() == "sources":
                section = []
            continue
        if section is not None:
            section.append(line)
    return None if section is None else "\n".join(section).strip()


def ledger_ids(text: str | None) -> set[str]:
    if not text:
        return set()
    data = tomllib.loads(text)
    return {row["id"] for kind in ("source", "material") for row in data.get(kind, []) if "id" in row}


def added_ids(root: Path, base: str) -> set[str]:
    old = subprocess.run(["git", "show", f"{base}:{LEDGER}"], cwd=root, capture_output=True)
    before = ledger_ids(old.stdout.decode("utf-8")) if old.returncode == 0 else set()
    path = root / LEDGER
    after = ledger_ids(path.read_text(encoding="utf-8")) if path.is_file() else set()
    return after - before


def check(body: str, added: set[str]) -> list[str]:
    section = sources_section(body)
    if section is None:
        return ["the description has no '## Sources' section (see .github/pull_request_template.md)"]
    if not section:
        return ["the '## Sources' section is empty; say what the change used (LICENSING.md)"]
    named = set(re.findall(r"\b[LM]\d{4}\b", section))
    missing = sorted(added - named)
    if missing:
        return [f"the '## Sources' section does not name the ledger entries this change adds: {', '.join(missing)}"]
    return []


def main(argv: list[str] | None = None, root: Path = ROOT) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--base", required=True, help="the pull request's base commit")
    parser.add_argument("--body-file", type=Path, help="read the description from a file, not $PR_BODY")
    args = parser.parse_args(argv)
    if args.body_file:
        body = args.body_file.read_text(encoding="utf-8")
    elif "PR_BODY" in os.environ:
        body = os.environ["PR_BODY"]
    else:
        print("set PR_BODY or pass --body-file", file=sys.stderr)
        return 2
    try:
        errors = check(body, added_ids(root, args.base))
    except tomllib.TOMLDecodeError as error:
        print(f"{LEDGER} is invalid: {error}", file=sys.stderr)
        return 1
    for error in errors:
        print(error, file=sys.stderr)
    print("pull request sources: " + ("ok" if not errors else f"{len(errors)} errors"))
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
