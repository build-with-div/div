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

A sentence in Div's source that says what an engine does or keeps, with the
engine's name as its subject, needs the same: a record that lists the file,
or a recording named beside it (`citations.ENGINE_CLAIM`).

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

A class R file's lines are also followed wherever they go. When a class R
entry is recorded, the fingerprints of its substantive lines (truncated
SHA-256, never the text) go into licensing/provenance-origins.txt, which only
grows; the ratchet reads it from the base. In every change, the changed files
together may hold at most 10% of those lines, counted in any order: a move,
a split, a copy, a deletion followed by a re-add, reordering, and padding a
file in one pull request to strip it in the next all count. The file itself
is left out while it changes by additions alone. A class R file without a
recorded origin is measured against its base content.

A class R entry leaves the baseline when its file is deleted or keeps at most
10% of its origin with no violations; otherwise, and for a change from R to
P, the pull request adds a row to licensing/provenance-approvals.toml naming
the file, the change, who approved it, the date and the record. A row with
change = "keep" accepts a rewrite that keeps declarations other code needs.
It gives the reason, the measured shares `forced`, `names` (names and
keywords) and `rest`, in percent, and its interface list,
licensing/interfaces/<path>.txt: declaration lines of the new file (see
rust_items.py) that other code needs, possibly in their old order, holding
only names, keywords and the punctuation of declarations (and the crate's
own Cargo feature names in `cfg` predicates). Listed
lines are left out of both counts; the rest, in any order and in order, is
at most 10% each, and the row's `rest` may not be lower than measured.
`forced` and `names` split the listed share, as the pull requests that
added the first keep rows define it (#219, #225, #226): `forced` is the share
of the origin's lines kept on the list that are attribute, `impl` and derive
lines; `names` is the share kept on the list that are type, variant, field,
constant, method and function declarations. They add up to the listed share.
The check reads them but does not measure them. The `approved_by` of a keep
row records the approval of the general rule of 25 December 2026 for
declarations that other code needs, under which the row is measured. It is
not a review of the single file.
A row with change = "exception" admits one of the files named in
EXCEPTIONS, and no other, although its rest is over 10%. It states the
measured shares (`kept`, `kept_in_order`, `listed`, `rest`,
`rest_in_order`), the `sha256` of the approved content, the `reason` and,
for a Rust file, its interface list and `name_sources`, where the names
beyond the interface come from, with counts. It is approved by the project
owner. A stated share that differs from the measured one at one decimal,
other content, or a missing field refuses it. A keep or exception row
admits a file once, as it enters: the file is a class R entry at the base,
no such row is recorded for it before, and a change adds one row per file. A file without a list (the CSV files) states
listed = 0 and its rest equal to its kept shares.
Approvals are append-only and each one is used by the pull request that
adds it. A file that has left the baseline may change later as long as it
does not hold more of its origin than before.

Every run, with or without --base, also measures each file with a recorded
origin that is no longer in the baseline: unless a keep, exception or remove
row admits it, it may hold at most 10% of its origin, in any order. That
covers files that left under an earlier rule (before 25 December 2026 the
share was measured in order only) or by a route the ratchet did not see.
A file that left before this measure existed (ADMITTED_LATER_BEFORE) and is
over 10% may be admitted later by a keep row, never an exception row, that
adds `admitted_later`, the date the file left the baseline, with its record
(the pull request that replaced it) and its reason. The file has no earlier
row, and its origin record, at the base or added in the same change, must be
the file as it was before the commit that removed its class R line. The keep
measure applies as for any keep row: the rest beyond its interface list is at
most 10%.

--root checks another checkout, so CI can run the base branch's copy of
these rules against a pull request.

Output names files, lines, cited names and classes only, never file content.
"""

from __future__ import annotations

import argparse
import collections
import difflib
import hashlib
import re
import subprocess
import sys
import tomllib
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path, PurePosixPath

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.licensing import citations, rust_items  # noqa: E402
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
ORIGINS = "licensing/provenance-origins.txt"
ORIGINS_GRAMMAR = """\
# The substantive lines each class R file had when it entered the baseline,
# as fingerprints: the first 12 hex digits of the SHA-256 of each stripped
# line, in file order. One file per line: the path, a tab, then
# the fingerprints separated by commas.
# Append-only; generated by tools/licensing/check_provenance.py
# (--write-baseline, --fingerprint). Never edit by hand.
"""
APPROVALS = "licensing/provenance-approvals.toml"
APPROVAL_CHANGES = ("remove", "downgrade", "keep", "exception")
# The files the project owner admitted with a recorded exception although
# their rest is over 10%. The base branch's copy of this list decides; any
# other file needs a change to these rules first.
EXCEPTIONS = frozenset((
    "crates/div-geometry/src/length.rs",
    "crates/div-style/canonical-style-field-ids.csv",
    "crates/div-style/canonical-style-fields.csv",
    "crates/div-style/property-schema.csv",
    "crates/div-style/src/computed.rs",
    "crates/div-style/src/font_types.rs",
    "crates/div-style/src/lib.rs",
    "crates/div-text/src/font/description.rs",
    "crates/div-text/src/font/fallback.rs",
    "crates/div-text/src/font/font.rs",
    "crates/div-text/src/font/metrics.rs",
))
EXCEPTION_APPROVER = "the project owner"
EXCEPTION_SHARES = ("kept", "kept_in_order", "listed", "rest", "rest_in_order")
INTERFACES = "licensing/interfaces/"
KEEP_SHARES = ("forced", "names", "rest")
APPROVAL_RECORD = re.compile(r"(#\d+|https://github\.com/build-with-div/div/(pull|issues)/\d+(#[\w-]+)?)")


@dataclass(frozen=True)
class Violation:
    path: str
    line: int
    key: str
    reason: str

    def __str__(self) -> str:
        return f"{self.path}:{self.line}: {self.key}: {self.reason}"


def provenance_violations(ledger: Ledger, findings: list[citations.Finding]) -> list[Violation]:
    active = [source for source in ledger.sources if not source.retired]
    listed: set[str] = {file for source in active for file in source.uses}
    ported: set[str] = {file for source in active for file in source.ported_to}
    out: list[Violation] = []
    for finding in findings:
        if finding.name is None:
            if finding.path not in listed and not summarises_ports(finding.path, ported):
                reason = ("port-style wording in a file the ledger does not list" if finding.wording == "port" else
                          "an engine's behaviour stated in a file the ledger does not list, with no recording "
                          "named beside it; add a record, name the recording, or reword")
                out.append(Violation(finding.path, finding.line, finding.key(), reason))
            continue
        matches = [s for s in active if s.matches(finding.name)]
        if not matches:
            retired = [s for s in ledger.sources if s.retired and s.matches(finding.name)]
            if retired:
                ids = ", ".join(f"{s.id} was retired in {s.retired_in[:12]}" for s in retired)
                out.append(Violation(finding.path, finding.line, finding.key(),
                                     f"{ids}; a new use needs a new record"))
            else:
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
    """The share of the old file's substantive lines that the new file keeps,
    in any order."""
    before, after = collections.Counter(substantive_lines(old)), collections.Counter(substantive_lines(new))
    total = sum(before.values())
    return sum((before & after).values()) / total if total else 0.0


def fingerprint_list(raw: bytes) -> list[str]:
    """The fingerprints of the substantive lines, in file order."""
    return [hashlib.sha256(line.encode("utf-8")).hexdigest()[:12] for line in substantive_lines(raw)]


def fingerprints(raw: bytes) -> collections.Counter:
    return collections.Counter(fingerprint_list(raw))


def in_order_share(origin: list[str], new: list[str]) -> float:
    """The share of `origin` that `new` keeps in the same order."""
    if not origin:
        return 0.0
    matcher = difflib.SequenceMatcher(None, origin, new, autojunk=False)
    return sum(block.size for block in matcher.get_matching_blocks()) / len(origin)


def parse_origins(text: str) -> dict[str, list[str]]:
    origins: dict[str, list[str]] = {}
    for line in text.splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        path, _, prints = line.partition("\t")
        if path in origins:
            raise ValueError(f"{ORIGINS}: {path} is listed twice")
        if not re.fullmatch(r"([0-9a-f]{12}(,[0-9a-f]{12})*)?", prints):
            raise ValueError(f"{ORIGINS}: {path}: fingerprints must be 12 hex digits separated by commas")
        origins[path] = [p for p in prints.split(",") if p]
    return origins


def render_origins(origins: dict[str, list[str]]) -> str:
    return ORIGINS_GRAMMAR + "".join(f"{path}\t{','.join(origins[path])}\n"
                                     for path in sorted(origins))


def read_origins(root: Path) -> dict[str, list[str]]:
    path = root / ORIGINS
    return parse_origins(path.read_text(encoding="utf-8")) if path.is_file() else {}


def record_origins(root: Path, paths: list[str]) -> int:
    """Add the origin of each path that has none; return how many were added."""
    origins = read_origins(root)
    added = 0
    for path in paths:
        if path not in origins:
            origins[path] = fingerprint_list((root / path).read_bytes())
            added += 1
    (root / ORIGINS).write_text(render_origins(origins), encoding="utf-8", newline="\n")
    return added


@dataclass(frozen=True)
class Approval:
    path: str
    change: str
    approved_by: str
    date: str
    record: str
    reason: str = ""
    forced: str = ""
    names: str = ""
    rest: str = ""
    interfaces: str = ""
    kept: str = ""
    kept_in_order: str = ""
    listed: str = ""
    rest_in_order: str = ""
    sha256: str = ""
    name_sources: str = ""
    note: str = ""
    admitted_later: str = ""


def percent(value: str) -> float | None:
    try:
        number = float(value.strip().rstrip("%"))
    except ValueError:
        return None
    return number if 0 <= number <= 100 else None


def interface_list(path: str) -> str:
    return f"{INTERFACES}{path}.txt"


def parse_approvals(text: str) -> tuple[list[Approval], list[str]]:
    data = tomllib.loads(text) if text.strip() else {}
    if data and data.get("schema") != 1:
        return [], [f"{APPROVALS}: schema must be 1"]
    rows, errors = [], []
    for number, row in enumerate(data.get("approval", []), 1):
        fields = {key: str(row.get(key, "")).strip() for key in ("path", "change", "approved_by", "date", "record")}
        where = f"{APPROVALS}: approval {number}"
        missing = [key for key, value in fields.items() if not value]
        if missing:
            errors.append(f"{where}: {', '.join(missing)} must not be empty")
        if fields["change"] and fields["change"] not in APPROVAL_CHANGES:
            errors.append(f"{where}: change must be one of {', '.join(APPROVAL_CHANGES)}")
        if fields["date"] and not re.fullmatch(r"\d{4}-\d{2}-\d{2}", fields["date"]):
            errors.append(f"{where}: date must be YYYY-MM-DD")
        if fields["record"] and not APPROVAL_RECORD.fullmatch(fields["record"]):
            errors.append(f"{where}: record must be #<number> or a pull request or issue URL of the repository")
        extra = {key: str(row.get(key, "")).strip()
                 for key in ("reason", *KEEP_SHARES, "interfaces", *EXCEPTION_SHARES[:3], "rest_in_order", "sha256",
                             "name_sources", "note", "admitted_later")}
        if fields["change"] == "keep":
            if not extra["reason"]:
                errors.append(f"{where}: a keep row gives its reason")
            for key in KEEP_SHARES:
                if percent(extra[key]) is None:
                    errors.append(f"{where}: a keep row gives {key}, the measured share in percent (0 to 100)")
            rest = percent(extra["rest"])
            if rest is not None and rest > MAX_KEPT_SHARE * 100:
                errors.append(f"{where}: rest is {extra['rest']}; it may be at most {MAX_KEPT_SHARE:.0%}")
            if not extra["interfaces"]:
                errors.append(f"{where}: a keep row names its interface list, "
                              f"interfaces = {_quote(interface_list(fields['path']))}")
            elif extra["interfaces"] != interface_list(fields["path"]):
                errors.append(f"{where}: interfaces must be {interface_list(fields['path'])}")
            if extra["admitted_later"] and not re.fullmatch(r"\d{4}-\d{2}-\d{2}", extra["admitted_later"]):
                errors.append(f"{where}: admitted_later is the date the file left the baseline, YYYY-MM-DD")
        elif extra["admitted_later"]:
            errors.append(f"{where}: only a keep row is admitted later")
        if fields["change"] == "exception":
            errors += exception_row_errors(where, fields, extra)
        elif fields["change"] != "keep" and extra["interfaces"]:
            errors.append(f"{where}: only a keep or exception row names an interface list")
        rows.append(Approval(**fields, **extra))
    return rows, errors


def exception_row_errors(where: str, fields: dict[str, str], extra: dict[str, str]) -> list[str]:
    errors = []
    path = fields["path"]
    if path not in EXCEPTIONS:
        errors.append(f"{where}: {path} is not one of the files in check_provenance.EXCEPTIONS; an exception for "
                      f"another file needs a change to these rules first")
    if fields["approved_by"] and fields["approved_by"] != EXCEPTION_APPROVER:
        errors.append(f"{where}: an exception is approved_by = {_quote(EXCEPTION_APPROVER)}")
    if not extra["reason"]:
        errors.append(f"{where}: an exception row gives its reason")
    for key in EXCEPTION_SHARES:
        if percent(extra[key]) is None:
            errors.append(f"{where}: an exception row gives {key}, the measured share in percent (0 to 100)")
    if not re.fullmatch(r"[0-9a-f]{64}", extra["sha256"]):
        errors.append(f"{where}: an exception row gives sha256, the SHA-256 of the approved content (64 hex digits)")
    if path.endswith(".rs"):
        if extra["interfaces"] != interface_list(path):
            errors.append(f"{where}: an exception row for a Rust file names its interface list, "
                          f"interfaces = {_quote(interface_list(path))}")
        if not re.search(r"\d", extra["name_sources"]):
            errors.append(f"{where}: an exception row for a Rust file gives name_sources, where the names beyond "
                          f"the interface come from, with counts")
    else:
        if extra["interfaces"]:
            errors.append(f"{where}: only a Rust file has an interface list")
        shares = {key: percent(extra[key]) for key in EXCEPTION_SHARES}
        if None not in shares.values() and (shares["listed"] != 0 or shares["rest"] != shares["kept"]
                                            or shares["rest_in_order"] != shares["kept_in_order"]):
            errors.append(f"{where}: a file without an interface list states listed = 0, rest = kept and "
                          f"rest_in_order = kept_in_order")
    return errors


def read_blobs(root: Path, revision: str, paths: list[str]) -> dict[str, bytes]:
    """The contents of `paths` at `revision`, read in one git process per
    thousand paths; absent paths are left out."""
    if len(paths) > 1000:
        blobs: dict[str, bytes] = {}
        for at in range(0, len(paths), 1000):
            blobs.update(read_blobs(root, revision, paths[at:at + 1000]))
        return blobs
    if not paths:
        return {}
    request = "".join(f"{revision}:{path}\n" for path in paths).encode("utf-8")
    output = subprocess.run(["git", "cat-file", "--batch"], cwd=root, input=request, capture_output=True,
                            check=True).stdout
    blobs = {}
    at = 0
    for path in paths:
        end = output.index(b"\n", at)
        header = output[at:end].split()
        at = end + 1
        if header[-1] == b"missing" or len(header) != 3:
            continue
        size = int(header[2])
        if header[1] == b"blob":
            blobs[path] = output[at:at + size]
        at += size + 1
    return blobs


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


def shared_at_base(root: Path, base: str, prints: set[str]) -> dict[str, set[str]]:
    """For each fingerprint in `prints`, the text files at `base` (up to 1 MB) that hold it."""
    listing = git(root, "ls-tree", "-r", "-l", "-z", base).stdout.decode("utf-8", errors="replace")
    paths = []
    for record in listing.split("\0"):
        meta, _, path = record.partition("\t")
        fields = meta.split()
        if len(fields) == 4 and fields[1] == "blob" and fields[3].isdigit() and int(fields[3]) <= 1 << 20:
            paths.append(path)
    holders: dict[str, set[str]] = collections.defaultdict(set)
    for at in range(0, len(paths), 1000):
        for path, raw in read_blobs(root, base, paths[at:at + 1000]).items():
            if b"\0" in raw[:8000]:
                continue
            for fingerprint in fingerprints(raw).keys() & prints:
                holders[fingerprint].add(path)
    return holders


@dataclass
class KeepMeasure:
    kept: float
    kept_in_order: float
    listed: float
    rest: float
    rest_in_order: float
    errors: list[str]

    def __str__(self) -> str:
        return (f"keeps {self.kept:.0%} of its substantive lines in any order ({self.kept_in_order:.0%} in order); "
                f"{self.listed:.0%} are on its interface list; the rest is {self.rest:.0%} in any order "
                f"({self.rest_in_order:.0%} in order)")


def crate_features(root: Path, path: str) -> frozenset[str]:
    """The Cargo features of the crate that holds `path`, at HEAD."""
    parts = PurePosixPath(path).parts
    for end in range(len(parts) - 1, 0, -1):
        manifest = "/".join(parts[:end]) + "/Cargo.toml"
        raw = read_blobs(root, "HEAD", [manifest]).get(manifest)
        if raw is not None:
            try:
                return frozenset(tomllib.loads(raw.decode("utf-8")).get("features", {}))
            except (tomllib.TOMLDecodeError, UnicodeDecodeError):
                return frozenset()
    return frozenset()


def measure_keep(path: str, origin: list[str], new: bytes, listing: bytes | None,
                 features: frozenset[str] = frozenset()) -> KeepMeasure:
    """The shares of `origin` that `new` keeps, with the lines of the interface
    list (declaration lines of `new`) left out of the rest."""
    errors: list[str] = []
    text = new.decode("utf-8", errors="replace")
    lines = text.splitlines()
    exempt: collections.Counter = collections.Counter()
    if listing is not None:
        listed_name = interface_list(path)
        if not path.endswith(".rs"):
            errors.append(f"{listed_name}: interface lists are for Rust files")
        flags = rust_items.declaration_flags(text) if path.endswith(".rs") else [False] * len(lines)
        declared = collections.Counter(line.strip() for line, flag in zip(lines, flags) if flag)
        present = collections.Counter(line.strip() for line in lines)
        wanted: collections.Counter = collections.Counter()
        for number, entry in enumerate(listing.decode("utf-8", errors="replace").splitlines(), 1):
            entry = entry.strip()
            if not entry:
                continue
            if len(re.findall(r"[A-Za-z0-9]", entry)) < SUBSTANTIVE:
                errors.append(f"{listed_name}:{number}: not a substantive line; list only lines the counts see")
                continue
            if not rust_items.interface_only(entry, features):
                errors.append(f"{listed_name}:{number}: holds more than names, keywords and the punctuation of "
                              f"declarations (a number, a string, a character, a comment or an operator)")
                continue
            wanted[entry] += 1
            if wanted[entry] > declared[entry]:
                where = ("occurs only in a body, a comment, a string or another place that is not a declaration"
                         if wanted[entry] <= present[entry] else "does not occur")
                errors.append(f"{listed_name}:{number}: {where} in {path}; the list holds declaration lines of "
                              f"the new file only")
        exempt = wanted & declared
        remaining = collections.Counter(exempt)
        kept_lines = []
        for line, flag in zip(lines, flags):
            stripped = line.strip()
            if len(re.findall(r"[A-Za-z0-9]", line)) < SUBSTANTIVE:
                continue
            if flag and remaining[stripped] > 0:
                remaining[stripped] -= 1
                continue
            kept_lines.append(stripped)
        rest_prints = [hashlib.sha256(line.encode("utf-8")).hexdigest()[:12] for line in kept_lines]
    else:
        rest_prints = fingerprint_list(new)
    all_prints = fingerprint_list(new)
    total = len(origin)
    counted = collections.Counter(origin)
    share = (lambda prints: sum((counted & collections.Counter(prints)).values()) / total) if total else (lambda _: 0.0)
    kept, rest = share(all_prints), share(rest_prints)
    return KeepMeasure(kept, in_order_share(origin, all_prints), kept - rest, rest,
                       in_order_share(origin, rest_prints), errors)


def class_r_change(scanner: Scanner, path: str, old: bytes, new: bytes, keep: bool = False) -> str | None:
    """None when a change to a class R file is allowed, else the reason. With
    `keep`, lines kept out of order are accepted (see ratchet)."""
    old_findings = scanner.findings(path, old)
    new_findings = scanner.findings(path, new)
    old_keys = collections.Counter(f.key() for f in old_findings)
    new_keys = collections.Counter(f.key() for f in new_findings)
    if additions_only(old, new):
        if new_keys - old_keys:
            return "adds an upstream citation to a class R file"
        return None
    share = kept_share(old, new)
    if share > MAX_KEPT_SHARE and not keep:
        order = in_order_share(fingerprint_list(old), fingerprint_list(new))
        return (f"class R files change only by deletion, whole-file replacement or added lines; this change "
                f"removes or changes lines and keeps {share:.0%} of the substantive lines in any order "
                f"({order:.0%} in order). A new row in {APPROVALS} with change = \"keep\" and an interface list "
                f"accepts declarations that other code needs, while the rest stays at most 10%")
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
    try:
        old_origins_raw = show(root, base, ORIGINS)
        old_origins = parse_origins(old_origins_raw.decode("utf-8")) if old_origins_raw is not None else {}
        new_origins = read_origins(root)
    except ValueError as error:
        return [str(error)]
    for path, prints in sorted(old_origins.items()):
        if path not in new_origins:
            errors.append(f"{ORIGINS}: the record of {path} was removed; the file only grows")
        elif new_origins[path] != prints:
            errors.append(f"{ORIGINS}: the record of {path} changed; the file only grows")
    approvals_raw = show(root, base, APPROVALS)
    old_approvals, _ = parse_approvals(approvals_raw.decode("utf-8")) if approvals_raw is not None else ([], [])
    approvals_file = root / APPROVALS
    try:
        approvals, approval_errors = (parse_approvals(approvals_file.read_text(encoding="utf-8"))
                                      if approvals_file.is_file() else ([], []))
    except tomllib.TOMLDecodeError as error:
        approvals, approval_errors = [], [f"{APPROVALS} is invalid: {error}"]
    errors += approval_errors
    if collections.Counter(old_approvals) - collections.Counter(approvals):
        errors.append(f"{APPROVALS}: approvals may only be added; rows of the base were changed or removed")
    granted = {(a.path, a.change) for a in collections.Counter(approvals) - collections.Counter(old_approvals)}

    for path, entry in sorted(baseline.items()):
        before = old.get(path)
        downgraded = before is not None and before.klass == "R" and entry.klass == "P"
        loosened = (before is None or any(count > before.counts.get(key, 0) for key, count in entry.counts.items())
                    or downgraded)
        if loosened and (not entry.approval or (before is not None and entry.approval == before.approval)):
            errors.append(f"{path}: added to or raised in {BASELINE} without a new `approval`; the baseline "
                          f"may only shrink unless an approval is recorded")
        if downgraded and (path, "downgrade") not in granted:
            errors.append(f"{path}: a change from class R to P needs a structured approval: a new row in "
                          f"{APPROVALS} with change = \"downgrade\"")
        if entry.klass == "R" and (before is None or before.klass != "R") and path not in new_origins:
            errors.append(f"{path}: a new class R entry needs its origin recorded in {ORIGINS}; "
                          f"run --fingerprint {path}")

    frozen = {path for path, entry in old.items() if entry.klass == "R"}
    changed: list[str] = []
    fields = git(root, "diff", "--name-status", "--no-renames", "-z", base, "HEAD").stdout.decode("utf-8").split("\0")
    for status, path in zip(fields[0::2], fields[1::2]):
        if not status.startswith("D"):
            changed.append(path)
    head = read_blobs(root, "HEAD", sorted(set(changed) | frozen | set(old_origins) | set(new_origins)))
    based = read_blobs(root, base, sorted(set(changed) | frozen | set(old_origins)))
    additions = {path for path in frozen if path in head and path in based
                 and additions_only(based[path], head[path])}

    # An approved `keep` accepts a class R file's lines kept out of order (a
    # public interface a rewrite must keep) while at most 10% of the lines it
    # had when it entered the baseline stay in their order.
    admitted_origins: dict[str, list[str]] = {}

    def sequence(path: str) -> list[str]:
        return (old_origins.get(path) or admitted_origins.get(path)
                or (fingerprint_list(based[path]) if path in based else []))

    new_rows = collections.Counter(approvals) - collections.Counter(old_approvals)
    # A keep or exception row admits a file once, as it enters: the file must
    # be a class R entry at the base, with no such row recorded before and
    # only one in this change. Later edits need no row; the rule that a file
    # holds no more of its origin than before covers them.
    entry_rows = collections.Counter(a.path for a in new_rows.elements() if a.change in ("keep", "exception"))
    recorded = {a.path for a in old_approvals if a.change in ("keep", "exception")}
    later_rows = {a.path: a for a in new_rows if a.change == "keep" and a.admitted_later}
    refused_entries = set()
    for path, count in sorted(entry_rows.items()):
        if count > 1:
            errors.append(f"{path}: this change adds {count} keep or exception rows for the file; it gets one")
            refused_entries.add(path)
        if path in recorded:
            errors.append(f"{path}: a keep or exception row for the file is already recorded at the base; a file "
                          f"is admitted once, and later changes need no row")
            refused_entries.add(path)
        elif path in later_rows:
            problem = admitted_later_problem(root, base, later_rows[path], old, new_origins,
                                             any(a.path == path for a in old_approvals))
            if problem:
                errors.append(f"{path}: {problem}")
                refused_entries.add(path)
            else:
                admitted_origins[path] = new_origins[path]
        elif path not in frozen:
            errors.append(f"{path}: a keep or exception row admits a class R entry of the base's baseline, which "
                          f"this file is not; its changes need no row")
            refused_entries.add(path)
    keep_rows = {a.path: a for a in new_rows if a.change == "keep"}
    named_lists = {a.interfaces for a in approvals if a.change in ("keep", "exception") and a.interfaces}
    for listed in git(root, "ls-tree", "-r", "--name-only", "HEAD", "--", INTERFACES).stdout.decode().split():
        if listed not in named_lists:
            errors.append(f"{listed}: an interface list needs a keep or exception row in {APPROVALS} that names it")
    kept_by_approval = set()
    for path, row in sorted(keep_rows.items()):
        if path in refused_entries or path not in head:
            continue
        listing = None
        if row.interfaces:
            listing = read_blobs(root, "HEAD", [row.interfaces]).get(row.interfaces)
            if listing is None:
                errors.append(f"{path}: the keep row names {row.interfaces}, which does not exist")
                continue
        measure = measure_keep(path, sequence(path), head[path], listing, crate_features(root, path))
        print(f"{path}: {measure}")
        errors += measure.errors
        # A keep row is accepted only with its interface list (parse_approvals
        # reports a row without one); the rest is everything not listed.
        accepted = listing is not None and max(measure.rest, measure.rest_in_order) <= MAX_KEPT_SHARE
        if listing is not None and not accepted:
            errors.append(f"{path}: the rest beyond its interface list is {measure.rest:.0%} in any order and "
                          f"{measure.rest_in_order:.0%} in order; each may be at most {MAX_KEPT_SHARE:.0%}")
        stated = percent(row.rest)
        measured = max(measure.rest, measure.rest_in_order) * 100
        if stated is not None and stated + 1 < measured:
            errors.append(f"{path}: the keep row states rest = {row.rest}, the measured rest is "
                          f"{measured:.0f}%")
        if accepted and not measure.errors:
            kept_by_approval.add(path)

    # A recorded exception admits one of the named files over the 10% limit,
    # for exactly the approved content and with every measured share stated.
    for row in sorted((a for a in new_rows if a.change == "exception"), key=lambda a: a.path):
        path = row.path
        if path not in EXCEPTIONS or path in refused_entries or path not in head:
            if path in EXCEPTIONS and path not in head:
                errors.append(f"{path}: the exception row names a file that does not exist")
            continue
        listing = None
        if path.endswith(".rs"):
            listing = read_blobs(root, "HEAD", [row.interfaces]).get(row.interfaces) if row.interfaces else None
            if listing is None:
                errors.append(f"{path}: the exception row names {row.interfaces or 'no list'}, which does not exist")
                continue
        measure = measure_keep(path, sequence(path), head[path], listing, crate_features(root, path))
        print(f"{path}: {measure} (recorded exception)")
        errors += measure.errors
        problems = []
        if hashlib.sha256(head[path]).hexdigest() != row.sha256:
            problems.append(f"{path}: the exception row's sha256 is not that of the file's content")
        measured = {"kept": measure.kept, "kept_in_order": measure.kept_in_order, "listed": measure.listed,
                    "rest": measure.rest, "rest_in_order": measure.rest_in_order}
        for key, value in measured.items():
            stated = percent(getattr(row, key))
            if stated is not None and f"{stated:.1f}" != f"{value * 100:.1f}":
                problems.append(f"{path}: the exception row states {key} = {getattr(row, key)}, the measured "
                                f"value is {value * 100:.1f}%; state it exactly, to one decimal")
        errors += problems
        fields = {key: getattr(row, key) for key in ("path", "change", "approved_by", "date", "record")}
        malformed = (exception_row_errors("", fields, vars(row)) or not all(fields.values())
                     or not re.fullmatch(r"\d{4}-\d{2}-\d{2}", row.date) or not APPROVAL_RECORD.fullmatch(row.record))
        if not problems and not measure.errors and not malformed:
            kept_by_approval.add(path)

    for path in sorted(frozen & set(changed)):
        if path not in head or path not in based:
            continue
        reason = class_r_change(scanner, path, based[path], head[path], keep=path in kept_by_approval)
        if reason:
            errors.append(f"{path}: {reason}")

    # Follow each class R file's lines into the changed files. A change is
    # refused when it raises the share those files hold above the limit; the
    # class R file itself counts in full, its base copy not at all, and it is
    # left out while it changes by additions alone. In other files only the
    # file's own lines count: lines no other file held at the base, so that
    # common lines (imports, attributes) are not taken for copies.
    head_prints = {path: fingerprints(raw) for path, raw in head.items() if path in changed}
    base_prints = {path: fingerprints(raw) for path, raw in based.items() if path in changed}
    origins = {path: collections.Counter(sequence(path))
               for path in frozen | set(old_origins) if path in old_origins or path in based}
    holders_at_base = shared_at_base(root, base, set().union(*origins.values())) if origins else {}
    for path, origin in sorted(origins.items()):
        total = sum(origin.values())
        if not total:
            continue
        own = collections.Counter({fp: n for fp, n in origin.items() if holders_at_base.get(fp, set()) <= {path}})
        now: collections.Counter = collections.Counter()
        then: collections.Counter = collections.Counter()
        holders = []
        for other, prints in head_prints.items():
            if path in kept_by_approval and other == interface_list(path):
                continue  # the accepted list: declaration lines of the file itself
            if other == path:
                if path in additions or path in kept_by_approval:
                    continue
                counted = prints & origin
                if path not in frozen:
                    # The file has left the baseline: it may change while it
                    # holds no more of its origin than before.
                    then += base_prints.get(path, collections.Counter()) & origin
            else:
                counted = prints & own
                then += base_prints.get(other, collections.Counter()) & own
            if counted:
                holders.append(other)
            now += counted
        kept, before = sum((now & origin).values()), sum((then & origin).values())
        if kept / total > MAX_KEPT_SHARE and kept > before:
            shown = sorted(holders)
            named = ", ".join(shown[:10]) + (f" and {len(shown) - 10} more" if len(shown) > 10 else "")
            errors.append(f"{path}: {kept / total:.0%} of the substantive lines this class R file had when it "
                          f"entered the baseline are in changed files ({named}); its lines may not move, be "
                          f"split off, be copied or come back")

    errors += ledger_records_kept(root, base)

    # A class R entry leaves only when the rules can see why.
    for path, before in sorted(old.items()):
        if path in baseline or before.klass != "R" or path not in head or (path, "remove") in granted:
            continue
        if path in kept_by_approval and not scanner.violations(path, head[path]):
            continue
        origin = origins.get(path, collections.Counter())
        total = sum(origin.values())
        share = sum((fingerprints(head[path]) & origin).values()) / total if total else 0.0
        if share > MAX_KEPT_SHARE or scanner.violations(path, head[path]):
            errors.append(f"{path}: a class R entry leaves the baseline while the file keeps its lines; that needs "
                          f"a structured approval: a new row in {APPROVALS} with change = \"remove\"")
    return errors


LEDGER_FILE = "licensing/ledger.toml"


def ledger_records_kept(root: Path, base: str) -> list[str]:
    """No ledger record is deleted, and a retired record keeps its text: a
    record that is retired gains only `retired_in`, and one that was retired
    stays as it was."""
    raw = show(root, base, LEDGER_FILE)
    current = root / LEDGER_FILE
    if raw is None or not current.is_file():
        return []
    try:
        before = tomllib.loads(raw.decode("utf-8"))
        after = tomllib.loads(current.read_text(encoding="utf-8"))
    except tomllib.TOMLDecodeError:
        return []
    errors = []
    for table in ("source", "material", "fact"):
        rows = {row.get("id"): row for row in after.get(table, [])}
        for old in before.get(table, []):
            identifier = old.get("id")
            new = rows.get(identifier)
            if new is None:
                errors.append(f"{LEDGER_FILE}: {identifier} was removed; records are never deleted"
                              + (". Set retired_in on it instead" if table == "source" else ""))
                continue
            if table != "source" or not (old.get("retired_in") or new.get("retired_in")):
                continue
            ignored = set() if old.get("retired_in") else {"retired_in"}
            changed = sorted(key for key in set(old) | set(new) - ignored
                             if key not in ignored and old.get(key) != new.get(key))
            if changed:
                errors.append(f"{LEDGER_FILE}: {identifier}: a retired record keeps its text; only retired_in is "
                              f"added ({', '.join(changed)} changed)")
    return errors


def uncommitted(root: Path) -> list[str]:
    """Tracked files with staged or unstaged changes, which the ratchet would not see."""
    status = git(root, "status", "--porcelain", "--untracked-files=no").stdout.decode("utf-8")
    return sorted(line[3:] for line in status.splitlines() if line.strip())


# Files that left the baseline before the every-run measure of files that
# have left existed (licensing/check-left-files, 26 December 2026) may be
# admitted later by a keep row; files that leave from then on may not.
ADMITTED_LATER_BEFORE = "2026-12-26"


def admitted_later_problem(root: Path, base: str, row: Approval, old: dict[str, Entry],
                           origins: dict[str, list[str]], has_row: bool) -> str | None:
    """Why a keep row with `admitted_later` cannot admit its file, or None.

    The file must have left the baseline before ADMITTED_LATER_BEFORE, on the
    date the row states, with no row of any kind recorded for it before. Its
    origin record, at the base or added by the same change, must be the
    fingerprints of the file as it was just before the commit that removed its
    class R line (what --fingerprint-at records). The usual
    keep measure then applies: its rest beyond its interface list is at most
    10% in any order and in order."""
    path = row.path
    if path in old:
        return "admitted_later is for a file that has left the baseline; this one is still in it at the base"
    if has_row:
        return "admitted_later is for a file with no earlier row; one is recorded at the base"
    if not origins.get(path):
        return f"admitted_later needs the file's origin in {ORIGINS} (--fingerprint-at)"
    # The date the file left is read from the history of BASELINE_TXT. A
    # shallow clone lacks it (and its boundary commits look like additions),
    # so such a row fails there; it is never passed or skipped.
    shallow = git(root, "rev-parse", "--is-shallow-repository", check=False)
    if shallow.returncode != 0 or shallow.stdout.decode().strip() != "false":
        return (f"admitted_later: history is missing; this clone is shallow, so the commit that removed the "
                f"file's class R line from {BASELINE_TXT} cannot be found. Fetch the full history "
                f"(git fetch --unshallow) and run the check again")
    found = git(root, "log", "-1", "--format=%H %cI", "-S", f"R {path}", base, "--", BASELINE_TXT, check=False)
    removal, _, stamp = (found.stdout.decode().strip() if found.returncode == 0 else "").partition(" ")
    if not stamp:
        return f"admitted_later: no commit before the base removes the file's class R line from {BASELINE_TXT}"
    before = show(root, f"{removal}^", path)
    if before is None or fingerprint_list(before) != origins[path]:
        return (f"its record in {ORIGINS} is not the file as it was before {removal[:12]}, which removed its "
                f"class R line; record it with --fingerprint-at {removal[:12]}^")
    left = datetime.fromisoformat(stamp).astimezone(timezone.utc).date().isoformat()
    if left >= ADMITTED_LATER_BEFORE:
        return (f"left the baseline on {left}; only files that left before {ADMITTED_LATER_BEFORE} may be admitted "
                f"later, and later ones need their row as they leave")
    if row.admitted_later != left:
        return f"the keep row states admitted_later = {row.admitted_later}; the file left the baseline on {left}"
    return None


def left_files_over_limit(root: Path, baseline: dict[str, Entry], tracked: list[str]) -> list[str]:
    """Files with a recorded origin that have left the baseline without a row
    admitting them, and hold more than 10% of their origin in any order."""
    try:
        origins = read_origins(root)
    except ValueError as error:
        return [str(error)]
    approvals_file = root / APPROVALS
    try:
        approvals = parse_approvals(approvals_file.read_text(encoding="utf-8"))[0] if approvals_file.is_file() else []
    except tomllib.TOMLDecodeError:
        approvals = []  # reported by the ratchet with --base
    admitted = {a.path for a in approvals if a.change in ("keep", "exception", "remove")}
    present = set(tracked)
    errors = []
    for path, origin in sorted(origins.items()):
        if path in baseline or path in admitted or path not in present or not origin or not (root / path).is_file():
            continue
        counted = collections.Counter(origin)
        share = sum((fingerprints((root / path).read_bytes()) & counted).values()) / len(origin)
        if share > MAX_KEPT_SHARE:
            errors.append(f"{path}: has left the baseline but holds {share:.0%} of the substantive lines it had "
                          f"when it entered, in any order; at most {MAX_KEPT_SHARE:.0%} without a keep, exception "
                          f"or remove row in {APPROVALS}")
    return errors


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
    parser.add_argument("--fingerprint", nargs="+", metavar="PATH",
                        help=f"record the origin of these class R files in {ORIGINS} (existing records stay)")
    parser.add_argument("--fingerprint-at", nargs="+", metavar=("REV", "PATH"),
                        help=f"record in {ORIGINS} the origin of files that have left the baseline, as they were "
                             f"at REV, where each must be a class R entry; for files that left before origins "
                             f"were recorded")
    parser.add_argument("--root", type=Path, help="the checkout to check (default: the one holding this tool)")
    args = parser.parse_args(argv)
    if args.root:
        root = args.root.resolve()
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
        added = record_origins(root, sorted(path for path, entry in entries.items() if entry.klass == "R"))
        print(f"wrote {BASELINE} and {BASELINE_TXT}: {len(entries)} files; {added} origins recorded")
        for path in sorted(set(by_file) - set(entries)):
            print(f"not in the baseline: {path}: {sum(by_file[path].values())} violations")
        return 0

    if args.fingerprint:
        listed = {path for path, entry in baseline.items() if entry.klass == "R"}
        wrong = [path for path in args.fingerprint if path not in listed]
        if wrong:
            print(f"not class R entries of {BASELINE}: {', '.join(wrong)}", file=sys.stderr)
            return 1
        added = record_origins(root, sorted(args.fingerprint))
        print(f"{ORIGINS}: {added} origins recorded, {len(args.fingerprint) - added} already there")
        return 0

    if args.fingerprint_at:
        if len(args.fingerprint_at) < 2:
            print("--fingerprint-at needs a revision and at least one path", file=sys.stderr)
            return 2
        revision, paths = args.fingerprint_at[0], args.fingerprint_at[1:]
        then_raw = show(root, revision, BASELINE)
        then = load_baseline(then_raw.decode("utf-8")) if then_raw is not None else {}
        origins = read_origins(root)
        problems = []
        for path in paths:
            if path in origins:
                problems.append(f"{path}: already has an origin record; records only grow")
            elif path in baseline:
                problems.append(f"{path}: still in {BASELINE}; use --fingerprint")
            elif then.get(path) is None or then[path].klass != "R":
                problems.append(f"{path}: not a class R entry of the baseline at {revision}")
            elif show(root, revision, path) is None:
                problems.append(f"{path}: not at {revision}")
        if problems:
            print("\n".join(problems), file=sys.stderr)
            return 1
        for path in paths:
            origins[path] = fingerprint_list(show(root, revision, path))
        (root / ORIGINS).write_text(render_origins(origins), encoding="utf-8", newline="\n")
        print(f"{ORIGINS}: {len(paths)} origins recorded from {revision}")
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
    errors += left_files_over_limit(root, baseline, tracked)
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
    engine = sum(1 for f in findings if f.wording == "engine")
    classes = collections.Counter(entry.klass for entry in baseline.values())
    print(f"provenance: {cited} citations, {len(findings) - cited - engine} port-style claims and {engine} engine "
          f"claims in "
          f"{len({f.path for f in findings})} files; {len(ledger.sources)} ledger sources; "
          f"baseline {classes.get('R', 0)} R + {classes.get('P', 0)} P files; {len(set(errors))} errors")
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
