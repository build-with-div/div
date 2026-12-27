"""Copyright lines in the source files of a package.

A package's licence file does not always name everyone whose code is in it:
some source files carry a copyright line, or a whole licence, in a comment.
`tools/release/demo_notices.py` compares those comments with the texts it
packs.

What is read: every file of the package that is source code by its suffix,
also a file for another system or an unused feature, since nothing here knows
what the compiler chose. What is not read: tests, examples, benchmarks and
documentation, and files in other packages. A line counts when it names a
year or a holder ("Copyright 2015 The X Authors", "(C) 2001 X"); a file that
only says "see the COPYRIGHT file" has none. Nor has a comment that only names
an origin ("based on X"): nothing here finds those.

Each file is also searched for the wording that places it, or a part of it,
under a copyleft licence.
"""

from __future__ import annotations

import re
import sys
from collections.abc import Collection
from dataclasses import dataclass
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.licensing.common import copyleft_grant  # noqa: E402

# Suffixes of files that are not compiled: texts, data, and scripts that are
# run by hand. Any other text file is read.
NOT_CODE = frozenset({
    "", "bat", "csv", "html", "json", "lock", "markdown", "md", "mkd", "orig", "pl", "ps1", "py", "rst", "sh", "toml",
    "txt", "yaml", "yml"})
# The marks of comments at the start and the end of a line.
MARKS = re.compile(r"^[ \t]*(?://+!?|/\*+!?|\*+/?|--+>?|;+|<!--|#+)[ \t]?|(?<![ \t])[ \t]*\*+/?[ \t]*\r?$", re.M)
# From the LLVM exception to Apache-2.0: what the work may be combined with, not
# what it is under itself.
LLVM_EXCEPTION = re.compile(
    r"combine\s+or\s+link\s+compiled\s+forms\s+of\s+this\s+Software\s+with\s+software\s+that\s+is\s+licensed\s+under\s+the"
    r"\s+GPLv2", re.I)

# A quick look at a file or a line before it is taken apart.
WORD = re.compile("copyright|\\(c\\)|[©\N{REPLACEMENT CHARACTER}]", re.I)

SIGN = r"(?:\([cC]\)|©|\N{REPLACEMENT CHARACTER}|&copy;)"
YEAR = r"(?:19|20)\d\d"
# Words after "copyright" that make it a mention and not a statement.
MENTIONED = (r"(?i:holders?|owners?|notices?|laws?|licen[cs]es?|licen[cs]ed|statements?|interests?|files?|and|or|in|of"
             r"|disclaimer|information|protection|status|term|terms)\b")
STATEMENT = re.compile(
    rf"(?<![\w/:.])(?i:copyright)(?!\w)\s*(?:[:,]?\s*{SIGN}?\s*[:,]?\s*{YEAR}|{SIGN}?\s*(?:(?:by|the)\s+)?(?!{MENTIONED})[A-Z][\w.'-])"
    rf"|\([cC]\)\s*{YEAR}|©\s*(?:{YEAR}|[A-Z]\w)")
# A line that breaks off inside a statement.
BROKEN_OFF = re.compile(rf"(?<![\w/:.])(?:(?i:copyright)\s*{SIGN}?|\([cC]\)|©)\s*$")
# What can follow a statement on its line.
AFTER = re.compile(
    r"[;<>)]|\*/|\.?\s+all rights reserved|[.,]?\s+see\b|[.,]?\s+(?:(?:is )?licen[cs]ed|under the|use of this)\b"
    r"|,\s+(?:bsd|mit|apache|cc by)\b", re.I)

LINE_MARK = re.compile(r"\s*(//[/!]?|--|;+)")
BLOCKS = (("/*", "*/"), ("<!--", "-->"), ("<copyright", "</copyright>"))
OPENS = re.compile(r"^\s*(?://[/!]?|/\*+|\*+(?!\w)|--(?!>)|;+|<!--|<copyright[^>]*>) ?", re.I)
CLOSES = re.compile(r"\s*(?:\*+/|-->|</copyright>)\s*$", re.I)


@dataclass(frozen=True)
class SourceNotice:
    """A comment with copyright lines."""

    file: str
    # Each statement as `statement_in` gives it.
    statements: tuple[str, ...]
    # The whole comment without its marks.
    text: str


def without_marks(line: str) -> str:
    """A line of a comment without the marks of the comment."""
    return OPENS.sub("", CLOSES.sub("", line)).rstrip()


def normal(text: str) -> str:
    """`text` with one spelling for what copyright lines write in several."""
    text = re.sub(r"[–—]", "-", text.replace("’", "'"))
    text = re.sub(rf"{SIGN}", " copyright ", text).lower()
    text = re.sub(r"[\s*#`]+", " ", text)
    return re.sub(r"\bcopyright(?: ?[,:]?)(?: copyright[,:]?)+", "copyright", text).replace("copyright: ", "copyright ")


def statement_in(line: str, following: str = "") -> str | None:
    """The copyright statement that starts on `line`: "copyright", the years
    and the holder, normalised."""
    if not WORD.search(line):
        return None
    line = re.sub(r"SPDX-FileCopyrightText:\s*(?:Copyright\b)?", "Copyright ", line)
    if BROKEN_OFF.search(line):
        line = f"{line.rstrip()} {without_marks(following).strip()}"
    match = STATEMENT.search(line)
    if match is None or in_string(line, match.start()):
        return None
    whole = line[match.start():].strip()
    end = AFTER.search(whole, match.end() - match.start())
    short = whole[:end.start()] if end else whole
    found = normal(short).strip(" .,:/-")
    # A holder that is called like a licence ("2015 MIT") stays.
    return found if re.search(r"[^\W\d_]", found.removeprefix("copyright")) else normal(whole).strip(" .,:/-")


def in_string(line: str, position: int) -> bool:
    """Whether `position` is in a text of the program: no comment starts
    before it and a quotation mark is open."""
    before = line[:position]
    return not re.search(r"//|/\*|<!--|^\s*\*", before) and before.replace('\\"', "").count('"') % 2 == 1


def holds(texts: str, statement: str) -> bool:
    """Whether the normalised `texts` have `statement`. One without a year
    is also there with years."""
    holder = statement.removeprefix("copyright ")
    years = "" if re.match(YEAR, holder) else r"(?:[\d ,-]+ )?"
    return re.search(rf"copyright {years}{re.escape(holder)}(?!\w)", texts) is not None


def notices_in(file: str, text: str) -> list[SourceNotice]:
    """The comments of a source file that have copyright statements."""
    lines, found, done = text.splitlines(), [], 0
    for index in [at for at, line in enumerate(lines) if WORD.search(line)]:
        if index < done or not statement_in(lines[index], *lines[index + 1:index + 2]):
            continue
        start, end = comment_around(lines, index)
        statements = [statement_in(lines[at], *lines[at + 1:at + 2]) for at in range(max(start, done), end)]
        body = [without_marks(line) for line in lines[start:end]]
        indent = min((len(line) - len(line.lstrip()) for line in body if line), default=0)
        found.append(SourceNotice(file, tuple(dict.fromkeys(filter(None, statements))),
                                  "\n".join(line[indent:] for line in body).strip("\n")))
        done = end
    return found


def comment_around(lines: list[str], index: int) -> tuple[int, int]:
    """The first line of the comment that has line `index`, and the one after
    its last. Comments that only blank lines part are one."""

    def mark(line: str) -> str | None:
        match = LINE_MARK.match(line)
        return match[1] if match else None

    def last(step: int) -> int:
        """The last line of the run in one direction. A blank line does not
        end it: a licence can follow its copyright line after one."""
        found = at = index
        while 0 <= (at := at + step) < len(lines) and (not lines[at].strip() or mark(lines[at]) == own):
            if lines[at].strip():
                found = at
        return found

    if own := mark(lines[index]):
        return last(-1), last(1) + 1
    for opening, closing in BLOCKS:
        start = index
        while start >= 0 and opening not in lines[start].lower():
            if start < index and closing in lines[start].lower():
                start = -1
            else:
                start -= 1
        if start >= 0:
            end = next((at for at in range(index, len(lines)) if closing in lines[at].lower()), index)
            return start, end + 1
    return index, index + 1


def source_files(folder: Path, skip: frozenset[str]) -> list[Path]:
    """The source files under `folder`, without folders named in `skip`,
    hidden ones and other packages."""
    found = []
    for path in sorted(folder.iterdir()):
        if path.is_dir():
            if path.name not in skip and not path.name.startswith(".") and not (path / "Cargo.toml").is_file():
                found += source_files(path, skip)
        elif path.suffix.lstrip(".").lower() not in NOT_CODE:
            found.append(path)
    return found


def under_copyleft(text: str) -> bool:
    """Whether `text` places itself, or a part of it, under a copyleft
    licence: by one of the usual sentences, also over several lines of a
    comment, or by an SPDX line. Naming such a licence is not enough."""
    return copyleft_grant(LLVM_EXCEPTION.sub("", MARKS.sub("", text))) is not None


def read_source(path: Path) -> str | None:
    """The text of a source file, None if it is not text."""
    data = path.read_bytes()
    if b"\0" in data:
        return None
    try:
        return data.decode("utf-8-sig")
    except UnicodeDecodeError:
        return data.decode("latin-1")


def look_through(folder: Path, skip: frozenset[str], texts: Collection[Path] = ()) -> tuple[list[SourceNotice], list[str]]:
    """The notices in the source files under `folder`, and the files that
    place something under a copyleft licence: their notices are not kept.
    `texts` are the files that are packed as they are."""
    notices, copyleft = [], []
    for path in source_files(folder, skip):
        text = None if path in texts else read_source(path)
        if text is None:
            continue
        name = path.relative_to(folder).as_posix()
        # No quick look before this one: a file can be under such a licence
        # without a word about copyright.
        if under_copyleft(text):
            copyleft.append(name)
        elif WORD.search(text):
            notices += notices_in(name, text)
    return notices, copyleft


def written_out(notices: list[SourceNotice]) -> str:
    """The comments as one text; one that several files have is there once."""
    files: dict[str, list[str]] = {}
    for notice in notices:
        names = files.setdefault(notice.text, [])
        if notice.file not in names:
            names.append(notice.file)
    return "\n\n".join(f"In {', '.join(names)}:\n\n{text}" for text, names in files.items()) + "\n"
