#!/usr/bin/env python3
"""Check that every upstream citation in Div matches the provenance ledger.

    python tools/licensing/check_provenance.py
    python tools/licensing/check_provenance.py --base <commit>   # also the ratchet rules

The scan covers tracked text files under crates/, tools/, tests/ and include/
(tools/licensing/citations.py). Each upstream citation must name a ledger
source that lists the citing file: in `ported_to` when the wording around it
is port-style ("ported from", "extracted from", "mirrors"...), else in
`ported_to` or `referenced_by`. Port-style wording without a file name must
be in a file the ledger lists, or in a crate manifest, crate root or module
root summarising ported files inside it. Every tracked file is also checked
for copyleft licence grants in its header and SPDX lines.

Files awaiting reimplementation are listed in
licensing/provenance-baseline.toml with the exact violations they have. The
baseline must match the tree: a file with fewer violations than listed has to
be removed from it. With `--base`, the baseline may only shrink relative to
that commit, and a baseline file may change only by deletion or a whole-file
replacement.

Output names files, lines, cited names and classes only, never file content.
"""

from __future__ import annotations

import argparse
import collections
import difflib
import re
import subprocess
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.licensing import citations  # noqa: E402
from tools.licensing.common import (  # noqa: E402
    ROOT, Ledger, LedgerError, copyleft_grant, is_plain_text_name, leading_comment, load_ledger, tracked_files,
)

BASELINE = "licensing/provenance-baseline.toml"
# A whole-file replacement keeps at most this share of the old file's
# substantive lines (lines with at least this many letters or digits).
MAX_KEPT_SHARE = 0.10
SUBSTANTIVE = 12


@dataclass(frozen=True)
class Violation:
    path: str
    line: int
    key: str
    reason: str

    def __str__(self) -> str:
        return f"{self.path}:{self.line}: {self.key}: {self.reason}"


def provenance_violations(ledger: Ledger, findings: list[citations.Finding]) -> list[Violation]:
    listed: set[str] = {file for source in ledger.sources for file in source.uses}
    ported: set[str] = {file for source in ledger.sources for file in source.ported_to}
    out: list[Violation] = []
    for finding in findings:
        if finding.name is None:
            if finding.path not in listed and not summarises_ports(finding.path, ported):
                out.append(Violation(finding.path, finding.line, finding.key(),
                                     "port-style wording in a file the ledger does not list"))
            continue
        matches = [s for s in ledger.sources if s.matches(finding.name)]
        if not matches:
            out.append(Violation(finding.path, finding.line, finding.key(), "no allowlisted ledger source"))
            continue
        if finding.wording == "port":
            if not any(finding.path in s.ported_to for s in matches):
                ids = ", ".join(s.id for s in matches)
                out.append(Violation(finding.path, finding.line, finding.key(),
                                     f"port-style wording; add the file to ported_to of {ids}"))
        elif not any(finding.path in s.uses for s in matches):
            ids = ", ".join(s.id for s in matches)
            out.append(Violation(finding.path, finding.line, finding.key(),
                                 f"citation not recorded; add the file to {ids}"))
    return out


def summarises_ports(path: str, ported: set[str]) -> bool:
    """A crate manifest, crate root or module root may describe the crate or
    module as a whole; its port-style wording is covered when the ledger lists
    ported files inside that crate or module."""
    pure = PurePosixPath(path)
    if pure.name == "Cargo.toml":
        scope = pure.parent
    elif pure.name in ("lib.rs", "mod.rs"):
        scope = pure.parent
    else:
        return False
    prefix = f"{scope}/"
    return any(file.startswith(prefix) for file in ported)


def copyleft_headers(root: Path, tracked: list[str]) -> list[Violation]:
    out: list[Violation] = []
    for path in tracked:
        file = root / path
        if not file.is_file() or file.is_symlink():
            continue
        text = citations.read_text(file)
        if text is None:
            continue
        header = leading_comment(text, plain=is_plain_text_name(PurePosixPath(path).name))
        spdx_lines = "\n".join(line for line in text.splitlines() if "SPDX-License-Identifier" in line)
        marker = copyleft_grant(header + "\n" + spdx_lines)
        if marker:
            out.append(Violation(path, 1, f"copyleft header ({marker})", "copyleft licence header"))
    return out


def load_baseline(text: str) -> dict[str, collections.Counter]:
    data = tomllib.loads(text) if text.strip() else {}
    baseline: dict[str, collections.Counter] = {}
    for row in data.get("file", []):
        path = row["path"]
        if path in baseline:
            raise ValueError(f"{path} is listed twice in the baseline")
        baseline[path] = collections.Counter({key: int(count) for key, count in row.get("violations", {}).items()})
    return baseline


def render_baseline(violations: dict[str, collections.Counter]) -> str:
    lines = ["# Files awaiting reimplementation (LICENSING.md), with the provenance",
             "# violations each one has today. This list may only shrink: remove a file",
             "# when a pull request replaces or deletes it. Generated by",
             "# tools/licensing/check_provenance.py --write-baseline; do not add entries.",
             "schema = 1"]
    for path in sorted(violations):
        lines += ["", "[[file]]", f'path = "{path}"', "[file.violations]"]
        for key, count in sorted(violations[path].items()):
            escaped = key.replace("\\", "\\\\").replace('"', '\\"')
            lines.append(f'"{escaped}" = {count}')
    return "\n".join(lines) + "\n"


def git(root: Path, *args: str, check: bool = True) -> subprocess.CompletedProcess:
    return subprocess.run(["git", *args], cwd=root, capture_output=True, check=check)


def show(root: Path, revision: str, path: str) -> bytes | None:
    result = git(root, "show", f"{revision}:{path}", check=False)
    return result.stdout if result.returncode == 0 else None


def substantive_lines(raw: bytes) -> list[str]:
    lines = raw.decode("utf-8", errors="replace").splitlines()
    return [line.strip() for line in lines if len(re.findall(r"[A-Za-z0-9]", line)) >= SUBSTANTIVE]


def kept_share(old: bytes, new: bytes) -> float:
    """The share of the old file's substantive lines that the new file keeps."""
    before, after = substantive_lines(old), substantive_lines(new)
    if not before:
        return 0.0
    matcher = difflib.SequenceMatcher(None, before, after, autojunk=False)
    kept = sum(block.size for block in matcher.get_matching_blocks())
    return kept / len(before)


def ratchet(root: Path, base: str, baseline: dict[str, collections.Counter]) -> list[str]:
    errors: list[str] = []
    old_raw = show(root, base, BASELINE)
    old = load_baseline(old_raw.decode("utf-8")) if old_raw is not None else None
    if old is not None:
        for path, counts in baseline.items():
            if path not in old:
                errors.append(f"{path}: added to {BASELINE}; the baseline may only shrink")
                continue
            for key, count in counts.items():
                if count > old[path].get(key, 0):
                    errors.append(f"{path}: {key} grew in {BASELINE}; the baseline may only shrink")
        frozen = set(old)
    else:
        frozen = set()
    changed = git(root, "diff", "--name-status", "--no-renames", base, "HEAD").stdout.decode("utf-8").splitlines()
    for line in changed:
        status, _, path = line.partition("\t")
        if path not in frozen or status.startswith("D"):
            continue
        before, after = show(root, base, path), show(root, "HEAD", path)
        if before is None or after is None:
            continue
        share = kept_share(before, after)
        if share > MAX_KEPT_SHARE:
            errors.append(f"{path}: awaits reimplementation and may change only by deletion or a whole-file "
                          f"replacement; this change keeps {share:.0%} of its substantive lines")
    return errors


def main(argv: list[str] | None = None, root: Path = ROOT) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--base", help="commit to apply the ratchet rules against (the PR's base)")
    parser.add_argument("--write-baseline", nargs="+", metavar="PATH",
                        help="write the baseline for exactly these files (initial seeding only)")
    args = parser.parse_args(argv)
    try:
        ledger = load_ledger(root / "licensing" / "ledger.toml", root)
    except LedgerError as error:
        print(f"licensing/ledger.toml is invalid:\n{error}", file=sys.stderr)
        return 1
    tracked = tracked_files(root)
    findings = citations.scan_repository(root, tracked, tuple(ledger.scan_exclude))
    violations = provenance_violations(ledger, findings)
    headers = copyleft_headers(root, tracked)
    by_file: dict[str, collections.Counter] = collections.defaultdict(collections.Counter)
    for violation in violations:
        by_file[violation.path][violation.key] += 1

    if args.write_baseline:
        wanted = set(args.write_baseline)
        missing = sorted(wanted - set(tracked))
        if missing:
            print("not tracked: " + ", ".join(missing), file=sys.stderr)
            return 1
        (root / BASELINE).write_text(render_baseline({p: c for p, c in by_file.items() if p in wanted}),
                                     encoding="utf-8", newline="\n")
        outside = sorted(set(by_file) - wanted)
        print(f"wrote {BASELINE}: {len(wanted & set(by_file))} files")
        for path in outside:
            print(f"not in the baseline: {path}: {sum(by_file[path].values())} violations")
        return 0

    try:
        raw = (root / BASELINE).read_text(encoding="utf-8") if (root / BASELINE).is_file() else ""
        baseline = load_baseline(raw)
    except (ValueError, tomllib.TOMLDecodeError) as error:
        print(f"{BASELINE} is invalid: {error}", file=sys.stderr)
        return 1
    errors: list[str] = []
    for violation in violations:
        allowed = baseline.get(violation.path, collections.Counter())
        if by_file[violation.path][violation.key] > allowed.get(violation.key, 0):
            errors.append(str(violation))
    for path, counts in sorted(baseline.items()):
        for key, count in sorted(counts.items()):
            actual = by_file.get(path, collections.Counter()).get(key, 0)
            if actual < count:
                errors.append(f"{path}: {key}: the baseline lists {count}, the file has {actual}; "
                              f"shrink {BASELINE}")
    errors += [str(v) for v in headers]
    if args.base:
        errors += ratchet(root, args.base, baseline)
    for error in sorted(set(errors)):
        print(error, file=sys.stderr)
    cited = sum(1 for f in findings if f.name)
    print(f"provenance: {cited} citations and {len(findings) - cited} port-style claims in "
          f"{len({f.path for f in findings})} files; {len(ledger.sources)} ledger sources; "
          f"{len(baseline)} baseline files; {len(set(errors))} errors")
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
