#!/usr/bin/env python3
"""Fail when a `debug_assert!` argument does work the program needs.

Release builds do not evaluate the arguments of `debug_assert!`,
`debug_assert_eq!` and `debug_assert_ne!`. An argument that changes something
changes it in debug builds only, so the two builds behave differently. Do the
work first and assert its result:

    let released = self.release(node);
    debug_assert!(released);

The check reads source text, not types. It reports an argument that

- calls a method that some scanned file declares with `&mut self`, or a
  mutating method of the standard library;
- borrows something with `&mut`; or
- assigns to something.

It cannot see a change made behind a shared reference by a function of our
own. A method that only shares its name with a changing one is reported too;
call it before the assertion.
"""

from __future__ import annotations

import argparse
from pathlib import Path
import re
import sys


ROOT = Path(__file__).resolve().parents[2]
SKIPPED_PARTS = {"vendor", "target", "out", ".git"}

# Mutating standard library methods whose names no reading method shares.
STANDARD_MUTATORS = frozenset(
    """
    append borrow_mut clear dedup drain extend fetch_add fetch_and fetch_max
    fetch_min fetch_or fetch_sub fetch_update fetch_xor flush
    get_or_insert get_or_insert_with insert pop pop_back pop_first pop_front
    pop_last push push_back push_front push_str read_exact read_line recv
    remove reserve resize retain send set sort sort_by sort_by_key
    sort_unstable sort_unstable_by sort_unstable_by_key split_off store swap
    swap_remove truncate try_recv write_all write_fmt write_str
    """.split()
)

ASSERTION = re.compile(r"\bdebug_assert(?:_eq|_ne)?!\s*([(\[{])")
MUTATING_METHOD = re.compile(
    r"\bfn\s+(\w+)\b[^{;]*?\(\s*(?:&\s*(?:'\w+\s+)?mut\s+self\b"
    r"|(?:mut\s+)?self\s*:\s*&\s*(?:'\w+\s+)?mut\b)"
)
METHOD_CALL = re.compile(r"(?:\.|::)\s*(\w+)\s*(?:::\s*<[^()]*>\s*)?\(")
# `Option::take()` has no argument; `Iterator::take(count)` only reads.
TAKE = re.compile(r"\.\s*take\s*\(\s*\)")
MUTABLE_BORROW = re.compile(r"&\s*mut\b")
LOCAL_BINDING = re.compile(r"\blet\b[^=;]*=(?!=)")
FORMAT_ARGUMENT = re.compile(r"^\s*\w+\s*=(?![=>])")
ASSIGNMENT = re.compile(r"(?:<<|>>|[+\-*/%^&|])=(?!=)|(?<![=!<>.+\-*/%^&|])=(?![=>])")

LITERAL_OR_COMMENT = re.compile(
    r"""
    //[^\n]*
    | (?P<block>/\*)
    | \b(?:br|cr|r)(?P<hashes>\#*)"(?:.|\n)*?"(?P=hashes)
    | \b[bc]?"(?:[^"\\]|\\(?:.|\n))*"
    | "(?:[^"\\]|\\(?:.|\n))*"
    | b?'(?:[^'\\\n]|\\(?:x[0-9a-fA-F]{2}|u\{[^}]*\}|.))'
    """,
    re.VERBOSE,
)
OPENING = {"(": ")", "[": "]", "{": "}"}


def mask(text: str) -> str:
    """Blank out comments and literals, keeping every offset and newline."""
    pieces = []
    position = 0
    while match := LITERAL_OR_COMMENT.search(text, position):
        end = match.end()
        if match.group("block"):
            # Block comments nest.
            depth = 1
            while depth and (edge := re.compile(r"/\*|\*/").search(text, end)):
                depth += 1 if edge.group() == "/*" else -1
                end = edge.end()
            if depth:
                end = len(text)
        pieces.append(text[position:match.start()])
        pieces.append(re.sub(r"[^\n]", " ", text[match.start():end]))
        position = end
    pieces.append(text[position:])
    return "".join(pieces)


def arguments(masked: str, start: int) -> list[str]:
    """The comma-separated macro arguments that begin after `start`."""
    result = []
    begin = start
    closers = [OPENING[masked[start - 1]]]
    for position in range(start, len(masked)):
        character = masked[position]
        if character in OPENING:
            closers.append(OPENING[character])
        elif character == closers[-1]:
            closers.pop()
            if not closers:
                result.append(masked[begin:position])
                return result
        elif character == "," and len(closers) == 1:
            result.append(masked[begin:position])
            begin = position + 1
    raise ValueError("unterminated macro call")


def mutating_methods(masked_files: dict[str, str]) -> frozenset[str]:
    names = set(STANDARD_MUTATORS)
    for text in masked_files.values():
        names.update(MUTATING_METHOD.findall(text))
    return frozenset(names)


def side_effects(argument: str, mutators: frozenset[str]) -> list[str]:
    """What in one macro argument may change something."""
    found = [
        f"calls `{name}`, which can change its receiver"
        for name in METHOD_CALL.findall(argument)
        if name in mutators
    ]
    if TAKE.search(argument) and "take" not in mutators:
        found.append("calls `take`, which can change its receiver")
    if MUTABLE_BORROW.search(argument):
        found.append("borrows with `&mut`")
    if ASSIGNMENT.search(LOCAL_BINDING.sub("", argument)):
        found.append("assigns a value")
    return found


def check(files: dict[str, str]) -> tuple[int, list[str]]:
    """The number of assertions in `files` (path to text) and the findings."""
    masked_files = {path: mask(text) for path, text in files.items()}
    mutators = mutating_methods(masked_files)
    count = 0
    errors = []
    for path, masked in sorted(masked_files.items()):
        for assertion in ASSERTION.finditer(masked):
            count += 1
            line = masked.count("\n", 0, assertion.start()) + 1
            try:
                values = arguments(masked, assertion.end())
            except ValueError as error:
                errors.append(f"{path}:{line}: {error}")
                continue
            for index, value in enumerate(values):
                if index:
                    # `name = value` names a format argument.
                    value = FORMAT_ARGUMENT.sub("", value)
                for reason in side_effects(value, mutators):
                    errors.append(f"{path}:{line}: a debug_assert argument {reason}")
    return count, errors


def sources(root: Path) -> list[Path]:
    return [
        path
        for path in sorted(root.rglob("*.rs"))
        if not SKIPPED_PARTS.intersection(path.relative_to(root).parts)
    ]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument(
        "files", nargs="*", type=Path, help="files to check (default: every Rust source)"
    )
    options = parser.parse_args(argv)
    paths = [path.resolve() for path in options.files] or sources(ROOT)
    files = {
        path.relative_to(ROOT).as_posix(): path.read_text(encoding="utf-8") for path in paths
    }
    count, errors = check(files)
    if not count:
        # Finding none at all means the scan is broken, not the code clean.
        errors.append(f"no debug_assert found in {len(files)} files")
    for error in errors:
        print(error, file=sys.stderr)
    if errors:
        print(
            "release builds skip debug_assert arguments: do the work first, "
            "then assert its result",
            file=sys.stderr,
        )
        return 1
    print(f"{count} debug_assert calls in {len(files)} files have no visible side effects")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
