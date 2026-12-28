"""Shared pieces of Div's licence guard: the allowlist, SPDX expressions,
licence-header classification and the provenance ledger.

The policy these tools enforce is in `LICENSING.md`. Nothing here prints file
content: classifiers return a class and an SPDX identifier, never text.
"""

from __future__ import annotations

import re
import tomllib
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LEDGER = ROOT / "licensing" / "ledger.toml"

# The licences whose code Div may contain, port or depend on (LICENSING.md).
ALLOWLIST = frozenset({
    "MIT", "MIT-0", "BSD-2-Clause", "BSD-3-Clause", "Apache-2.0", "ISC", "Zlib",
    "BSL-1.0", "0BSD", "CC0-1.0", "Unicode-3.0", "Unicode-DFS-2016",
})
# SPDX licence-exception identifiers accepted after `WITH`. None yet: an
# exception needs a ruling, and until then `X WITH Y` passes only through an
# allowlisted `OR` alternative.
ALLOWED_EXCEPTIONS: frozenset[str] = frozenset()
# Identifier prefixes of licences that are never read, ported or depended on.
COPYLEFT_PREFIXES = ("GPL", "LGPL", "AGPL", "MPL", "EPL", "CDDL", "SSPL", "EUPL", "OSL", "CPAL",
                     "CC-BY-SA", "CC-BY-NC")


def is_copyleft_id(identifier: str) -> bool:
    bare = identifier.rstrip("+")
    return any(bare == p or bare.startswith(p + "-") for p in COPYLEFT_PREFIXES)


# --------------------------------------------------------------------------
# SPDX expressions
# --------------------------------------------------------------------------

class SpdxError(ValueError):
    pass


_TOKEN = re.compile(r"\s*(\(|\)|[A-Za-z0-9.+:-]+)")


def _tokens(expression: str) -> list[str]:
    # Cargo still accepts the legacy `MIT/Apache-2.0` form, which means OR.
    text = expression.replace("/", " OR ")
    out, position = [], 0
    while position < len(text):
        if text[position:].strip() == "":
            break
        match = _TOKEN.match(text, position)
        if not match:
            raise SpdxError(f"cannot parse SPDX expression {expression!r}")
        out.append(match.group(1))
        position = match.end()
    return out


def parse_spdx(expression: str):
    """Parse an SPDX expression into nested tuples:
    ("id", name) | ("with", name, exception) | ("and", a, b) | ("or", a, b)."""
    tokens = _tokens(expression)
    position = 0

    def peek() -> str | None:
        return tokens[position] if position < len(tokens) else None

    def take() -> str:
        nonlocal position
        if position >= len(tokens):
            raise SpdxError(f"unexpected end of SPDX expression {expression!r}")
        position += 1
        return tokens[position - 1]

    def primary():
        token = take()
        if token == "(":
            node = disjunction()
            if take() != ")":
                raise SpdxError(f"unbalanced parentheses in {expression!r}")
            return node
        if token.upper() in ("AND", "OR", "WITH", ")"):
            raise SpdxError(f"unexpected {token!r} in {expression!r}")
        if peek() is not None and peek().upper() == "WITH":
            take()
            return ("with", token, take())
        return ("id", token)

    def conjunction():
        node = primary()
        while peek() is not None and peek().upper() == "AND":
            take()
            node = ("and", node, primary())
        return node

    def disjunction():
        node = conjunction()
        while peek() is not None and peek().upper() == "OR":
            take()
            node = ("or", node, conjunction())
        return node

    if not tokens:
        raise SpdxError("empty SPDX expression")
    tree = disjunction()
    if position != len(tokens):
        raise SpdxError(f"trailing tokens in SPDX expression {expression!r}")
    return tree


def spdx_ids(tree) -> set[str]:
    kind = tree[0]
    if kind == "id":
        return {tree[1]}
    if kind == "with":
        return {tree[1]}
    return spdx_ids(tree[1]) | spdx_ids(tree[2])


def spdx_allowed(expression: str, allowlist=ALLOWLIST, exceptions=ALLOWED_EXCEPTIONS) -> bool:
    """True when the expression can be satisfied with allowlisted licences only."""

    def ok(node) -> bool:
        kind = node[0]
        if kind == "id":
            return node[1] in allowlist
        if kind == "with":
            return node[1] in allowlist and node[2] in exceptions
        if kind == "and":
            return ok(node[1]) and ok(node[2])
        return ok(node[1]) or ok(node[2])

    return ok(parse_spdx(expression))


# --------------------------------------------------------------------------
# Licence headers
# --------------------------------------------------------------------------

# Phrases that grant a copyleft or otherwise excluded licence. Written with
# `\s+` so that this file never contains the phrases themselves.
_COPYLEFT_PHRASES = (
    ("LGPL", r"GNU\s+(?:Lesser|Library)\s+General\s+Public\s+Licen[cs]e"),
    ("AGPL", r"GNU\s+Affero\s+General\s+Public\s+Licen[cs]e"),
    ("GPL", r"GNU\s+General\s+Public\s+Licen[cs]e"),
    ("MPL", r"Mozilla\s+Public\s+Licen[cs]e"),
    ("EPL", r"Eclipse\s+Public\s+Licen[cs]e"),
    ("CDDL", r"Common\s+Development\s+and\s+Distribution\s+Licen[cs]e"),
    ("SSPL", r"Server\s+Side\s+Public\s+Licen[cs]e"),
    ("EUPL", r"European\s+Union\s+Public\s+Licen[cs]e"),
)
_COPYLEFT_PHRASE_RES = tuple((kind, re.compile(pattern, re.I)) for kind, pattern in _COPYLEFT_PHRASES)
# Bare abbreviations count only inside a licence header (a leading comment).
_COPYLEFT_ABBREVIATION = re.compile(r"\b(L?GPL|AGPL|MPL)(?:[-\s]?v?\d(?:\.\d)?\+?)?\b")
_SPDX_LINE = re.compile(r"SPDX-License-Identifier:\s*([^\r\n*]+?)\s*(?:\*/|-->)?\s*$", re.M)

_PERMISSIVE_PHRASES = (
    # Chromium, Skia and their many third-party directories: the repository
    # LICENSE is BSD-3-Clause.
    ("BSD-3-Clause", re.compile(r"governed\s+by\s+a\s+BSD-style\s+licen[cs]e", re.I)),
    ("Apache-2.0", re.compile(r"Licensed\s+under\s+the\s+Apache\s+Licen[cs]e,?\s+Version\s+2\.0", re.I)),
    ("MIT", re.compile(r"Permission\s+is\s+hereby\s+granted,\s+free\s+of\s+charge", re.I)),
    ("ISC", re.compile(r"Permission\s+to\s+use,\s+copy,\s+modify,\s+and(?:/or)?\s+distribute\s+this\s+software"
                       r"\s+for\s+any\s+purpose\s+with\s+or\s+without\s+fee", re.I)),
    ("BSL-1.0", re.compile(r"Boost\s+Software\s+Licen[cs]e", re.I)),
    ("Zlib", re.compile(r"This\s+software\s+is\s+provided\s+'as-is',\s+without\s+any\s+express", re.I)),
)
_BSD_REDISTRIBUTION = re.compile(r"Redistribution\s+and\s+use\s+in\s+source\s+and\s+binary\s+forms", re.I)
_BSD_THIRD_CLAUSE = re.compile(r"(?:Neither\s+the\s+name|endorse\s+or\s+promote)", re.I)

HEADER_LINES = 40


def leading_comment(text: str, max_lines: int = HEADER_LINES, plain: bool = False) -> str:
    """The comment block at the top of a source file, within `max_lines`.

    Recognises //, #, ;, --, /* */ and <!-- --> comments. A file that starts
    with code has an empty header. With `plain` (a licence, Markdown or text
    file, where `#` is a heading rather than a comment), the first
    `max_lines` lines are returned whole.
    """
    lines = text.splitlines()[:max_lines]
    if plain:
        return "\n".join(lines)
    kept: list[str] = []
    in_block = None
    saw_comment = False
    for line in lines:
        stripped = line.strip()
        if in_block:
            kept.append(stripped)
            if in_block in stripped:
                in_block = None
            continue
        if not stripped:
            continue
        if stripped.startswith(("#!", "# -*-", "#include", "#ifndef", "#define", "#if ", "#pragma", "#import")):
            if saw_comment and not stripped.startswith(("#!", "# -*-")):
                break
            continue
        if stripped.startswith(("//", "#", ";", "--")) and not stripped.startswith("-->"):
            kept.append(stripped)
            saw_comment = True
            continue
        if stripped.startswith("/*"):
            kept.append(stripped)
            saw_comment = True
            in_block = None if "*/" in stripped[2:] else "*/"
            continue
        if stripped.startswith("<!--"):
            kept.append(stripped)
            saw_comment = True
            in_block = None if "-->" in stripped[4:] else "-->"
            continue
        if stripped.startswith(("<!DOCTYPE", "<!doctype", "<?xml")):
            continue
        break
    return "\n".join(kept)


@dataclass(frozen=True)
class Classification:
    """`kind` is "permissive", "copyleft" or "unknown"; `spdx` names the
    licence (an SPDX identifier, or a copyleft family such as "LGPL").
    `notice` says where a permissive file's notice is: "header" (the file's
    own licence text), "LICENSE file" (a header pointing at the repository
    licence) or "tree" (no header; the tree's licence file covers it)."""

    kind: str
    spdx: str
    notice: str = ""

    def __str__(self) -> str:
        return f"{self.kind}:{self.spdx}"

    def describe(self) -> str:
        return f"{self.spdx} ({self.notice})" if self.notice else self.spdx


def copyleft_marker(text: str) -> str | None:
    """A copyleft family named anywhere in `text` by a licence-grant phrase or
    an SPDX line, else None. Used on whole in-memory files and on headers."""
    for kind, regex in _COPYLEFT_PHRASE_RES:
        if regex.search(text):
            return kind
    for match in _SPDX_LINE.finditer(text):
        try:
            ids = spdx_ids(parse_spdx(match.group(1)))
        except SpdxError:
            return "unparsable SPDX line"
        for identifier in sorted(ids):
            if is_copyleft_id(identifier):
                return identifier
    return None


# A licence grant, as opposed to a mention: the wording a file uses to put
# itself under a licence. Div's own documentation and tools may name copyleft
# licences; only a grant (or an SPDX line) marks a tracked file as copyleft.
_FAMILY = (r"(?:GNU|Mozilla|Eclipse|Common\s+Development|Server\s+Side|European\s+Union|"
           r"(?:L|A)?GPL|MPL|EPL|CDDL|SSPL|EUPL)")
_GRANT_RES = (
    re.compile(r"under\s+the\s+terms\s+of\s+(?:the\s+)?(?:version\s+\S+\s+of\s+)?(?:the\s+)?" + _FAMILY, re.I),
    re.compile(r"free\s+software;\s+you\s+can\s+redistribute\s+it", re.I),
    re.compile(r"(?:licensed|distributed|released|available|dual-licensed)\s+under\s+(?:either\s+)?(?:the\s+)?"
               + _FAMILY, re.I),
    re.compile(r"Source\s+Code\s+Form\s+is\s+subject\s+to\s+the\s+terms", re.I),
)


def copyleft_grant(text: str) -> str | None:
    """A copyleft family that `text` (a header) places itself under, by a
    grant phrase or an SPDX line, else None. Unlike copyleft_marker, merely
    naming a licence is not a grant."""
    for regex in _GRANT_RES:
        match = regex.search(text)
        if match:
            window = text[match.start():match.end() + 300]
            return copyleft_marker(window) or _abbreviation(window) or "copyleft grant"
    for match in _SPDX_LINE.finditer(text):
        try:
            ids = spdx_ids(parse_spdx(match.group(1)))
        except SpdxError:
            return "unparsable SPDX line"
        for identifier in sorted(ids):
            if is_copyleft_id(identifier):
                return identifier
    return None


def _abbreviation(text: str) -> str | None:
    match = _COPYLEFT_ABBREVIATION.search(text)
    return match.group(1) if match else None


def classify_header(text: str, default: str | None = None, plain: bool = False) -> Classification:
    """Classify a file by its leading comment only.

    `default` is the SPDX identifier of a tree whose licence file covers files
    without a header (WPT); without one, a header naming no licence is
    "unknown". A copyleft marker always wins, including in a dual or tri
    licence.
    """
    header = leading_comment(text, plain=plain)
    marker = copyleft_marker(header)
    if marker:
        return Classification("copyleft", marker)
    abbreviation = _COPYLEFT_ABBREVIATION.search(header)
    if abbreviation:
        return Classification("copyleft", abbreviation.group(1))
    spdx = _SPDX_LINE.search(header)
    if spdx:
        expression = spdx.group(1)
        try:
            allowed = spdx_allowed(expression)
        except SpdxError:
            return Classification("unknown", "unparsable SPDX line")
        return Classification("permissive" if allowed else "unknown", expression, "SPDX line")
    if _BSD_REDISTRIBUTION.search(header):
        return Classification("permissive", "BSD-3-Clause" if _BSD_THIRD_CLAUSE.search(header) else "BSD-2-Clause",
                              "header")
    for identifier, regex in _PERMISSIVE_PHRASES:
        if regex.search(header):
            return Classification("permissive", identifier,
                                   "LICENSE file" if identifier == "BSD-3-Clause" else "header")
    if default is not None and not re.search(r"licen[cs]e|copyright", header, re.I):
        return Classification("permissive", default, "tree")
    return Classification("unknown", "no recognised licence")


def is_plain_text_name(name: str) -> bool:
    """Licence, notice and prose files, whose whole start is their header."""
    return bool(re.match(r"^(?:LICEN[CS]E|COPYING|NOTICE|README|AUTHORS)(?:[-_.].*)?$", name, re.I)) or \
        name.lower().endswith((".md", ".txt"))


def classify_file(text: str, default: str | None = None, plain: bool = False) -> Classification:
    """Header classification, refused if copyleft text appears anywhere."""
    result = classify_header(text, default, plain)
    if result.kind != "permissive":
        return result
    marker = copyleft_marker(text)
    if marker:
        return Classification("copyleft", marker + " (in body)")
    return result


# --------------------------------------------------------------------------
# Ledger
# --------------------------------------------------------------------------

class LedgerError(ValueError):
    pass


@dataclass
class Notice:
    id: str
    spdx: str
    file: str
    description: str


@dataclass
class Source:
    id: str
    upstream: str
    path: str
    revision: str
    spdx: str
    notice: str
    licence_evidence: str
    ported_to: list[str] = field(default_factory=list)
    referenced_by: list[str] = field(default_factory=list)
    cited_as: list[str] = field(default_factory=list)
    copyright: str = ""
    note: str = ""
    # The commit that replaced the Div files with Div's own code. A retired
    # record keeps its text; its files are history, not current uses.
    retired_in: str = ""

    @property
    def retired(self) -> bool:
        return bool(self.retired_in)

    @property
    def uses(self) -> list[str]:
        return sorted(set(self.ported_to) | set(self.referenced_by))

    def matches(self, cited: str) -> bool:
        """Whether a citation (a bare name or a partial path) names this file."""
        cited = cited.strip("/")
        if self.path == cited or self.path.endswith("/" + cited):
            return True
        return any(alias == cited or alias.endswith("/" + cited) for alias in self.cited_as)


@dataclass
class Material:
    id: str
    name: str
    version: str
    spdx: str
    notice: str
    where: str
    use: str
    licence_display: str = ""
    crates: list[str] = field(default_factory=list)
    kind: str = "material"


@dataclass
class Fact:
    """Facts Div relies on: the names and values of a public interface
    (`interface`), a program's recorded configuration (`configuration`), or
    results captured by running a program (`observed`). A fact entry has no
    notice and is not reproduced in the generated notices."""

    id: str
    kind: str
    subject: str
    facts: list[str]
    basis: str
    used_by: list[str]
    note: str = ""


@dataclass
class CrateNotes:
    path: str
    title: str = ""
    intro: str = ""
    outro: str = ""


@dataclass
class Ledger:
    upstreams: dict[str, dict]
    notices: dict[str, Notice]
    sources: list[Source]
    materials: list[Material]
    scan_exclude: list[str]
    crates: dict[str, CrateNotes] = field(default_factory=dict)
    facts: list[Fact] = field(default_factory=list)

    def source(self, identifier: str) -> Source:
        for source in self.sources:
            if source.id == identifier:
                return source
        raise KeyError(identifier)


SOURCE_ID = re.compile(r"^L\d{4}$")
MATERIAL_ID = re.compile(r"^M\d{4}$")
FACT_ID = re.compile(r"^F\d{4}$")
FACT_KINDS = ("interface", "configuration", "observed")


def load_ledger(path: Path = LEDGER, root: Path = ROOT) -> Ledger:
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        raise LedgerError(f"{path}: {error}") from error
    if data.get("schema") != 1:
        raise LedgerError("ledger schema must be 1")
    upstreams = data.get("upstream", {})
    notices = {}
    for row in data.get("notice", []):
        notice = Notice(**row)
        if notice.id in notices:
            raise LedgerError(f"duplicate notice {notice.id}")
        notices[notice.id] = notice
    sources = [Source(**row) for row in data.get("source", [])]
    materials = [Material(**row) for row in data.get("material", [])]
    crates = {}
    for row in data.get("crate", []):
        notes = CrateNotes(**row)
        if notes.path in crates:
            raise LedgerError(f"duplicate crate notes for {notes.path}")
        crates[notes.path] = notes
    facts = [Fact(**row) for row in data.get("fact", [])]
    ledger = Ledger(upstreams, notices, sources, materials, data.get("scan", {}).get("exclude", []), crates, facts)
    errors = validate_ledger(ledger, root)
    if errors:
        raise LedgerError("\n".join(errors))
    return ledger


def validate_ledger(ledger: Ledger, root: Path = ROOT) -> list[str]:
    errors: list[str] = []
    for key, upstream in ledger.upstreams.items():
        for required in ("name", "url", "revisions"):
            if required not in upstream:
                errors.append(f"upstream {key}: missing {required}")
    for notice in ledger.notices.values():
        if not spdx_allowed(notice.spdx):
            errors.append(f"notice {notice.id}: {notice.spdx} is not on the allowlist")
        if not (root / notice.file).is_file():
            errors.append(f"notice {notice.id}: {notice.file} does not exist")
    seen: set[str] = set()
    previous = ""
    keys: set[tuple[str, str, str]] = set()
    for source in ledger.sources:
        where = f"source {source.id}"
        if not SOURCE_ID.match(source.id):
            errors.append(f"{where}: id must look like L0001")
        if source.id in seen:
            errors.append(f"{where}: duplicate id")
        if source.id <= previous:
            errors.append(f"{where}: ids must be in increasing order")
        previous = source.id
        seen.add(source.id)
        upstream = ledger.upstreams.get(source.upstream)
        if upstream is None:
            errors.append(f"{where}: unknown upstream {source.upstream}")
        elif source.revision not in upstream["revisions"]:
            errors.append(f"{where}: revision {source.revision} is not pinned for {source.upstream}")
        # A retired record is history: a new use of its file needs a new
        # record, so only two records in use may not share a file.
        key = (source.upstream, source.revision, source.path)
        if key in keys and not source.retired:
            errors.append(f"{where}: {source.path} is listed twice")
        if not source.retired:
            keys.add(key)
        try:
            allowed = spdx_allowed(source.spdx)
        except SpdxError as error:
            errors.append(f"{where}: {error}")
            allowed = False
        if not allowed:
            errors.append(f"{where}: {source.spdx} is not on the allowlist")
        notice = ledger.notices.get(source.notice) if source.notice else None
        if source.notice and notice is None:
            errors.append(f"{where}: unknown notice {source.notice}")
        if source.ported_to and notice is None:
            errors.append(f"{where}: a ported source needs a notice")
        if notice is not None and notice.spdx != source.spdx:
            errors.append(f"{where}: notice {notice.id} is {notice.spdx}, source is {source.spdx}")
        for alias in source.cited_as:
            if alias == source.path:
                errors.append(f"{where}: cited_as repeats the path")
        if not source.licence_evidence:
            errors.append(f"{where}: licence_evidence is required")
        if source.retired_in and not re.fullmatch(r"[0-9a-f]{7,40}", source.retired_in):
            errors.append(f"{where}: retired_in must be the commit that replaced the file (7 to 40 hex digits)")
        if not source.uses:
            errors.append(f"{where}: lists no Div file")
        for name, files in (("ported_to", source.ported_to), ("referenced_by", source.referenced_by)):
            if files != sorted(set(files)):
                errors.append(f"{where}: {name} must be sorted and unique")
            for file in files:
                if not source.retired and not (root / file).is_file():
                    errors.append(f"{where}: {file} does not exist")
        overlap = set(source.ported_to) & set(source.referenced_by)
        if overlap:
            errors.append(f"{where}: {sorted(overlap)} in both ported_to and referenced_by")
    for material in ledger.materials:
        where = f"material {material.id}"
        if not MATERIAL_ID.match(material.id):
            errors.append(f"{where}: id must look like M0001")
        if material.id in seen:
            errors.append(f"{where}: duplicate id")
        seen.add(material.id)
        if material.kind not in ("material", "font", "data"):
            errors.append(f"{where}: kind must be material, font or data")
        if material.kind == "material" and not spdx_allowed(material.spdx):
            errors.append(f"{where}: {material.spdx} is not on the allowlist")
        if material.notice and material.notice not in ledger.notices and not (root / material.notice).is_file():
            errors.append(f"{where}: notice {material.notice} is neither a ledger notice nor a file")
        for crate in material.crates:
            if not (root / crate / "Cargo.toml").is_file():
                errors.append(f"{where}: {crate} is not a crate")
    for crate in ledger.crates:
        if not (root / crate / "Cargo.toml").is_file():
            errors.append(f"crate {crate}: not a crate")
    previous = ""
    for fact in ledger.facts:
        where = f"fact {fact.id}"
        if not FACT_ID.match(fact.id):
            errors.append(f"{where}: id must look like F0001")
        if fact.id in seen:
            errors.append(f"{where}: duplicate id")
        if fact.id <= previous:
            errors.append(f"{where}: ids must be in increasing order")
        previous = fact.id
        seen.add(fact.id)
        if fact.kind not in FACT_KINDS:
            errors.append(f"{where}: kind must be {' or '.join(FACT_KINDS)}")
        if not fact.subject:
            errors.append(f"{where}: subject is required")
        if not fact.facts or not all(isinstance(item, str) and item for item in fact.facts):
            errors.append(f"{where}: facts must list at least one fact")
        if not fact.basis:
            errors.append(f"{where}: basis is required")
        if not fact.used_by:
            errors.append(f"{where}: lists no Div file")
        if fact.used_by != sorted(set(fact.used_by)):
            errors.append(f"{where}: used_by must be sorted and unique")
        for path in fact.used_by:
            if not (root / path).exists():
                errors.append(f"{where}: {path} does not exist")
    return errors


def tracked_files(root: Path = ROOT) -> list[str]:
    import subprocess

    output = subprocess.run(["git", "ls-files", "-z"], cwd=root, check=True, capture_output=True).stdout
    return sorted(name for name in output.decode("utf-8").split("\0") if name)
