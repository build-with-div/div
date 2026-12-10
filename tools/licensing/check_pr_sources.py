#!/usr/bin/env python3
"""Check the Sources section of a pull request description (LICENSING.md).

    PR_BODY="$(gh pr view N --json body -q .body)" \
        python tools/licensing/check_pr_sources.py --base <base commit>
    python tools/licensing/check_pr_sources.py --body-file body.md --base <base commit>

The description must have a `## Sources` section with text outside HTML
comments. Every ledger source or material that the change adds to
licensing/ledger.toml must be named there by its id (L0042, M0007), and
every file it adds to licensing/provenance-baseline.toml by its path, with
the approval.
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
BASELINE = "licensing/provenance-baseline.toml"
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
    return {row["id"] for kind in ("source", "material", "fact") for row in data.get(kind, []) if "id" in row}


def _show(root: Path, base: str, path: str) -> str | None:
    result = subprocess.run(["git", "show", f"{base}:{path}"], cwd=root, capture_output=True)
    return result.stdout.decode("utf-8") if result.returncode == 0 else None


def _current(root: Path, path: str) -> str | None:
    file = root / path
    return file.read_text(encoding="utf-8") if file.is_file() else None


def baseline_paths(text: str | None) -> set[str]:
    return {row["path"] for row in tomllib.loads(text).get("file", [])} if text else set()


def added_ids(root: Path, base: str) -> set[str]:
    return ledger_ids(_current(root, LEDGER)) - ledger_ids(_show(root, base, LEDGER))


def added_baseline(root: Path, base: str) -> set[str]:
    return baseline_paths(_current(root, BASELINE)) - baseline_paths(_show(root, base, BASELINE))


def check(body: str, added: set[str], baseline_added: set[str] = frozenset()) -> list[str]:
    section = sources_section(body)
    if section is None:
        return ["the description has no '## Sources' section (see .github/pull_request_template.md)"]
    if not section:
        return ["the '## Sources' section is empty; say what the change used (LICENSING.md)"]
    errors = []
    named = set(re.findall(r"\b[LMF]\d{4}\b", section))
    missing = sorted(added - named)
    if missing:
        errors.append(f"the '## Sources' section does not name the ledger entries this change adds: "
                      f"{', '.join(missing)}")
    unnamed = sorted(path for path in baseline_added if path not in section)
    if unnamed:
        errors.append(f"the '## Sources' section does not name the baseline files this change adds, with "
                      f"their approval: {', '.join(unnamed)}")
    return errors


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
        errors = check(body, added_ids(root, args.base), added_baseline(root, args.base))
    except tomllib.TOMLDecodeError as error:
        print(f"{LEDGER} is invalid: {error}", file=sys.stderr)
        return 1
    for error in errors:
        print(error, file=sys.stderr)
    print("pull request sources: " + ("ok" if not errors else f"{len(errors)} errors"))
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
