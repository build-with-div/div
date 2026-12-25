#!/usr/bin/env python3
"""Check that every upstream citation in Div matches the provenance ledger.

    python tools/licensing/check_provenance.py
    python tools/licensing/check_provenance.py --base <commit>   # also the ratchet rules
    python tools/licensing/check_provenance.py --shrink-baseline # after violations go away

The scan covers tracked text files under crates/, tools/, tests/ and include/
(tools/licensing/citations.py). Each upstream citation must name a ledger
source that lists the citing file: in `ported_to` when the wording around it
is port-style ("ported from", "extracted from", "mirrors"...), else in
`ported_to` or `referenced_by`. Port-style wording without a file name must
be in a file the ledger lists, or in a crate manifest, crate root or module
root summarising ported files inside it. Every tracked file is also checked
for copyleft licence grants in its header and SPDX lines.

Files awaiting reimplementation are listed in
licensing/provenance-baseline.toml with their class and the exact violations
they have; licensing/provenance-baseline.txt repeats the classes in a plain
form (BASELINE_TXT_GRAMMAR). Violations may not exceed the baseline, and a
file with fewer has its counts lowered with --shrink-baseline. With --base:

- entries the base did not have, raised counts and a change from class R to
  P need an `approval` naming where it was approved;
- a class R file may only be deleted, replaced as a whole (at most 10% of
  its substantive lines kept, none of its old citation lines kept, and no
  violations left), or extended by additions alone (no line removed or
  changed, no new upstream citation);
- class P files may be edited freely within their counts;
- the ratchet reads committed files only, so uncommitted changes to tracked
  files are an error rather than going unchecked.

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
BASELINE_TXT = "licensing/provenance-baseline.txt"
BASELINE_TXT_GRAMMAR = """\
# Grammar: one entry per line, `<class> <path>`, separated by one space.
# <class> is R (replace only) or P (pending, edits allowed); <path> is
# repository-relative with forward slashes. Lines starting with # are
# comments. Sorted by path. Generated from provenance-baseline.toml by
# tools/licensing/check_provenance.py; do not edit by hand.
"""
CLASSES = ("R", "P")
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


@dataclass
class Entry:
    path: str
    klass: str
    approval: str
    counts: collections.Counter
    owner: str = ""


def load_baseline(text: str) -> dict[str, Entry]:
    data = tomllib.loads(text) if text.strip() else {}
    if data and data.get("schema") != 2:
        raise ValueError("schema must be 2")
    baseline: dict[str, Entry] = {}
    for row in data.get("file", []):
        path = row["path"]
        if path in baseline:
            raise ValueError(f"{path} is listed twice")
        klass = row.get("class")
        if klass not in CLASSES:
            raise ValueError(f"{path}: class must be R or P")
        counts = collections.Counter({key: int(count) for key, count in row.get("violations", {}).items()})
        if any(count <= 0 for count in counts.values()):
            raise ValueError(f"{path}: violation counts must be positive")
        baseline[path] = Entry(path, klass, str(row.get("approval", "")).strip(), counts,
                               str(row.get("owner", "")).strip())
    return baseline


def _quote(text: str) -> str:
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'


def render_baseline(entries: dict[str, Entry]) -> str:
    lines = ["# Files whose provenance is being re-established by independent",
             "# reimplementation (LICENSING.md), with their class and the provenance",
             "# violations each one has. R: delete, replace whole, or add lines only.",
             "# P: edits allowed, violations may not grow. The list may only shrink;",
             "# an addition needs an `approval` and the pull request's Sources section",
             "# must name the file. Counts: tools/licensing/check_provenance.py",
             "# --shrink-baseline.",
             "schema = 2"]
    for path in sorted(entries):
        entry = entries[path]
        lines += ["", "[[file]]", f"path = {_quote(path)}", f'class = "{entry.klass}"']
        if entry.owner:
            lines.append(f"owner = {_quote(entry.owner)}")
        if entry.approval:
            lines.append(f"approval = {_quote(entry.approval)}")
        lines.append("[file.violations]")
        for key, count in sorted(entry.counts.items()):
            lines.append(f"{_quote(key)} = {count}")
    return "\n".join(lines) + "\n"


def render_plain(entries: dict[str, Entry]) -> str:
    return BASELINE_TXT_GRAMMAR + "".join(f"{entries[p].klass} {p}\n" for p in sorted(entries))


def write_baseline(root: Path, entries: dict[str, Entry]) -> None:
    (root / BASELINE).write_text(render_baseline(entries), encoding="utf-8", newline="\n")
    (root / BASELINE_TXT).write_text(render_plain(entries), encoding="utf-8", newline="\n")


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


def additions_only(old: bytes, new: bytes) -> bool:
    """True when `new` is `old` with lines inserted and none removed or changed."""
    before = old.decode("utf-8", errors="replace").splitlines()
    after = new.decode("utf-8", errors="replace").splitlines()
    matcher = difflib.SequenceMatcher(None, before, after, autojunk=False)
    return all(tag in ("equal", "insert") for tag, *_ in matcher.get_opcodes())


class Scanner:
    def __init__(self, root: Path, ledger: Ledger, tracked: list[str]):
        self.ledger = ledger
        self.basenames, self.paths = citations.own_names(tracked)

    def findings(self, path: str, raw: bytes) -> list[citations.Finding]:
        text = raw.decode("utf-8", errors="replace")
        return citations.scan_text(path, text, self.basenames, self.paths)

    def violations(self, path: str, raw: bytes) -> list[Violation]:
        return provenance_violations(self.ledger, self.findings(path, raw))


def class_r_change(scanner: Scanner, path: str, old: bytes, new: bytes) -> str | None:
    """None when a change to a class R file is allowed, else the reason."""
    old_findings = scanner.findings(path, old)
    new_findings = scanner.findings(path, new)
    old_keys = collections.Counter(f.key() for f in old_findings)
    new_keys = collections.Counter(f.key() for f in new_findings)
    if additions_only(old, new):
        if new_keys - old_keys:
            return "adds an upstream citation to a class R file"
        return None
    share = kept_share(old, new)
    if share > MAX_KEPT_SHARE:
        return (f"class R files change only by deletion, whole-file replacement or added lines; this change "
                f"removes or changes lines and keeps {share:.0%} of the substantive lines")
    old_lines = old.decode("utf-8", errors="replace").splitlines()
    new_lines = {line.strip() for line in new.decode("utf-8", errors="replace").splitlines()}
    kept = sorted(f.line for f in old_findings if old_lines[f.line - 1].strip() in new_lines)
    if kept:
        return f"a whole-file replacement keeps old citation lines (old lines {', '.join(map(str, kept))})"
    if scanner.violations(path, new):
        return "a whole-file replacement must leave no violations (every citation in the ledger)"
    return None


def ratchet(root: Path, base: str, baseline: dict[str, Entry], scanner: Scanner) -> list[str]:
    errors: list[str] = []
    old_raw = show(root, base, BASELINE)
    old: dict[str, Entry] = load_baseline(old_raw.decode("utf-8")) if old_raw is not None else {}
    for path, entry in sorted(baseline.items()):
        before = old.get(path)
        loosened = (before is None or any(count > before.counts.get(key, 0) for key, count in entry.counts.items())
                    or (before.klass == "R" and entry.klass == "P"))
        if loosened and (not entry.approval or (before is not None and entry.approval == before.approval)):
            errors.append(f"{path}: added to or raised in {BASELINE} without a new `approval`; the baseline "
                          f"may only shrink unless an approval is recorded")
    frozen = {path for path, entry in old.items() if entry.klass == "R"}
    changed = git(root, "diff", "--name-status", "--no-renames", base, "HEAD").stdout.decode("utf-8").splitlines()
    for line in changed:
        status, _, path = line.partition("\t")
        if path not in frozen or status.startswith("D"):
            continue
        before_raw, after_raw = show(root, base, path), show(root, "HEAD", path)
        if before_raw is None or after_raw is None:
            continue
        reason = class_r_change(scanner, path, before_raw, after_raw)
        if reason:
            errors.append(f"{path}: {reason}")
    return errors


def uncommitted(root: Path) -> list[str]:
    """Tracked files with staged or unstaged changes, which the ratchet would not see."""
    status = git(root, "status", "--porcelain", "--untracked-files=no").stdout.decode("utf-8")
    return sorted(line[3:] for line in status.splitlines() if line.strip())


def read_baseline(root: Path) -> dict[str, Entry]:
    path = root / BASELINE
    return load_baseline(path.read_text(encoding="utf-8")) if path.is_file() else {}


def main(argv: list[str] | None = None, root: Path = ROOT) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--base", help="commit to apply the ratchet rules against (the PR's base)")
    parser.add_argument("--shrink-baseline", action="store_true",
                        help="lower baseline counts to the current violations and drop untracked files")
    parser.add_argument("--write-baseline", type=Path, metavar="LIST",
                        help="seed the baseline from LIST (`<class> <path>` lines) with APPROVAL")
    parser.add_argument("--approval", default="", help="the approval recorded with --write-baseline")
    args = parser.parse_args(argv)
    try:
        ledger = load_ledger(root / "licensing" / "ledger.toml", root)
    except LedgerError as error:
        print(f"licensing/ledger.toml is invalid:\n{error}", file=sys.stderr)
        return 1
    tracked = tracked_files(root)
    findings = citations.scan_repository(root, tracked, tuple(ledger.scan_exclude))
    violations = provenance_violations(ledger, findings)
    by_file: dict[str, collections.Counter] = collections.defaultdict(collections.Counter)
    for violation in violations:
        by_file[violation.path][violation.key] += 1
    try:
        baseline = read_baseline(root)
    except (ValueError, KeyError, tomllib.TOMLDecodeError) as error:
        print(f"{BASELINE} is invalid: {error}", file=sys.stderr)
        return 1

    if args.write_baseline:
        if not args.approval.strip():
            print("--write-baseline needs --approval", file=sys.stderr)
            return 2
        entries: dict[str, Entry] = {}
        for line in args.write_baseline.read_text(encoding="utf-8").splitlines():
            if not line.strip() or line.startswith("#"):
                continue
            klass, _, path = line.strip().partition(" ")
            if klass not in CLASSES or path not in tracked:
                print(f"not a tracked `<class> <path>` line: {line}", file=sys.stderr)
                return 1
            entries[path] = Entry(path, klass, args.approval.strip(), collections.Counter(by_file.get(path, {})))
        write_baseline(root, entries)
        print(f"wrote {BASELINE} and {BASELINE_TXT}: {len(entries)} files")
        for path in sorted(set(by_file) - set(entries)):
            print(f"not in the baseline: {path}: {sum(by_file[path].values())} violations")
        return 0

    if args.shrink_baseline:
        shrunk = {}
        for path, entry in baseline.items():
            if path not in tracked:
                continue
            counts = collections.Counter({key: min(count, by_file.get(path, {}).get(key, 0))
                                          for key, count in entry.counts.items()})
            shrunk[path] = Entry(path, entry.klass, entry.approval, +counts, entry.owner)
        write_baseline(root, shrunk)
        print(f"shrank {BASELINE}: {len(baseline)} -> {len(shrunk)} files")
        return 0

    errors: list[str] = []
    for violation in violations:
        allowed = baseline[violation.path].counts if violation.path in baseline else collections.Counter()
        if by_file[violation.path][violation.key] > allowed.get(violation.key, 0):
            errors.append(str(violation))
    for path, entry in sorted(baseline.items()):
        if path not in tracked:
            errors.append(f"{path}: in {BASELINE} but not tracked; run --shrink-baseline")
            continue
        for key, count in sorted(entry.counts.items()):
            actual = by_file.get(path, collections.Counter()).get(key, 0)
            if actual < count:
                errors.append(f"{path}: {key}: the baseline lists {count}, the file has {actual}; "
                              f"run --shrink-baseline")
    plain = root / BASELINE_TXT
    if baseline and (not plain.is_file() or plain.read_text(encoding="utf-8") != render_plain(baseline)):
        errors.append(f"{BASELINE_TXT} does not match {BASELINE}; run --shrink-baseline to regenerate it")
    errors += [str(v) for v in copyleft_headers(root, tracked)]
    if args.base:
        dirty = uncommitted(root)
        if dirty:
            shown = ", ".join(dirty[:10]) + (f" and {len(dirty) - 10} more" if len(dirty) > 10 else "")
            errors.append(f"--base checks committed changes only; these tracked files have uncommitted changes: "
                          f"{shown}. Commit them, or run without --base")
        errors += ratchet(root, args.base, baseline, Scanner(root, ledger, tracked))
    for error in sorted(set(errors)):
        print(error, file=sys.stderr)
    cited = sum(1 for f in findings if f.name)
    classes = collections.Counter(entry.klass for entry in baseline.values())
    print(f"provenance: {cited} citations and {len(findings) - cited} port-style claims in "
          f"{len({f.path for f in findings})} files; {len(ledger.sources)} ledger sources; "
          f"baseline {classes.get('R', 0)} R + {classes.get('P', 0)} P files; {len(set(errors))} errors")
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
