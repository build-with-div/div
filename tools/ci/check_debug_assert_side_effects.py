#!/usr/bin/env python3
"""Fail when a `debug_assert!` argument does work the program needs.

Release builds do not evaluate the arguments of `debug_assert!`,
`debug_assert_eq!` and `debug_assert_ne!`. An argument that changes something
changes it in debug builds only, so the two builds behave differently. Do the
work first and assert its result:

    let released = self.release(node);
    debug_assert!(released);

The check reads source text, not types. It reports an argument that

- calls a function or method that some scanned file declares with `&mut self`
  or another `&mut` parameter;
- calls a mutating method of the standard library, or advances an iterator
  held in a variable or field;
- calls a binding that the same file declares `mut`, such as an `FnMut`;
- borrows something with `&mut`; or
- assigns to something.

It misses a change made

- behind a shared reference (`Cell`, `RefCell`, a lock) by one of our own
  functions;
- by a method of ours that shares its name with a reading method of the
  standard library (`STANDARD_READERS`), unless it is called on `self` in the
  file that declares it;
- by a standard library function that is in neither list below, for example
  `any` or `find` on an iterator held in a variable; and
- inside a macro or a function that takes no `&mut` and changes something
  outside the program.

One of our reading methods that shares its name with one of our changing ones
is reported too. Call it before the assertion.

The names come from the scanned files, so one run has to see all of them.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass, field
from pathlib import Path
import re
import sys


ROOT = Path(__file__).resolve().parents[2]
SKIPPED_PARTS = {"vendor", "target", "out", ".git"}

# Mutating standard library methods whose names no reading method shares.
STANDARD_MUTATORS = frozenset(
    """
    append borrow_mut clear clone_from compare_exchange compare_exchange_weak
    copy_from_slice dedup dedup_by dedup_by_key drain extend
    extend_from_slice fetch_add fetch_and fetch_max fetch_min fetch_or
    fetch_sub fetch_update fetch_xor flush get_or_insert
    get_or_insert_default get_or_insert_with insert insert_str
    make_ascii_lowercase make_ascii_uppercase or_default or_insert
    or_insert_with pop pop_back pop_first pop_front pop_if pop_last push
    push_back push_front push_str read_exact read_line read_to_end recv
    remove replace_range reserve resize resize_with retain retain_mut send set
    set_len sort sort_by sort_by_cached_key sort_by_key sort_unstable
    sort_unstable_by sort_unstable_by_key split_off store swap swap_remove
    take_if truncate try_recv write_all write_fmt write_str
    """.split()
)

# Reading standard library methods. A method of ours with one of these names
# says nothing about a call to it on an `Option`, a slice or a map.
STANDARD_READERS = frozenset(
    """
    abs all and and_then any as_bytes as_deref as_ptr as_ref as_slice as_str
    binary_search borrow bytes ceil chars chunks clamp clone cloned cmp
    collect concat contains contains_key copied count difference enumerate eq
    err filter filter_map find find_map first flat_map flatten floor fold get
    get_key_value into_iter intersection is_empty is_err is_none is_none_or
    is_ok is_ok_and is_some is_some_and iter join keys last len lines load map
    map_or map_or_else max max_by max_by_key min min_by min_by_key ok ok_or
    ok_or_else or or_else parse partial_cmp partition_point position product
    range rev round rposition skip skip_while split split_at split_first
    split_last starts_with ends_with step_by strip_prefix strip_suffix sum
    take_while to_owned to_string to_vec trim try_from try_into union unwrap
    unwrap_or unwrap_or_default unwrap_or_else values windows zip
    """.split()
)

ASSERTION = re.compile(r"\bdebug_assert(?:_eq|_ne)?!\s*([(\[{])")
FUNCTION = re.compile(r"\bfn\s+(\w+)\s*")
SPACE = re.compile(r"\s*")
SELF_PARAMETER = re.compile(r"\s*(?:&\s*(?:'\w+\s+)?)?(?:mut\s+)?self\b")
# `&mut self`, `self: &mut Self`, `node: &'a mut Node`, `node: Option<&mut
# Node>`; not the `&mut` inside `visit: impl Fn(&mut Node)`.
MUTABLE_PARAMETER = re.compile(
    r"^\s*&\s*(?:'\w+\s+)?mut\s+self\b|^[^:(]*:[^(]*?&\s*(?:'\w+\s+)?mut\b"
)
MUTABLE_BINDING = re.compile(r"\bmut\s+(\w+)\b|\b(\w+)\s*:\s*&\s*(?:'\w+\s+)?mut\b")
CALL = re.compile(
    r"(?P<owner>\bself\s*\.\s*|\bSelf\s*::\s*|\.\s*|::\s*)?"
    r"(?<!\w)(?P<name>[a-z_]\w*)\s*(?:::\s*<[^()]*>\s*)?\("
)
# `Option::take()` has no argument; `Iterator::take(count)` only reads.
TAKE = re.compile(r"\.\s*take\s*\(\s*\)")
REPLACE = re.compile(r"\.\s*replace\s*\(")
MEMORY = re.compile(r"\b(?:mem|ptr)\s*::\s*(replace|swap|take|write)\s*\(")
# Advancing a new iterator, as in `items.iter().next()`, changes nothing else.
ADVANCE = re.compile(r"[\w\]]\s*\.\s*(next|next_back|next_if|next_if_eq|nth|nth_back)\s*\(")
ADVANCING = frozenset("next next_back next_if next_if_eq nth nth_back".split())
KEYWORDS = frozenset("if in let match move mut ref return while".split())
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
    """The comma-separated arguments or parameters that begin after `start`."""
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
    raise ValueError("unterminated argument list")


def after_generics(masked: str, position: int) -> int:
    """The offset after the generic parameters that may start at `position`."""
    if not masked.startswith("<", position):
        return position
    depth = 0
    for index in range(position, len(masked)):
        if masked[index] == "<":
            depth += 1
        elif masked[index] == ">" and masked[index - 1] not in "-=":
            depth -= 1
            if not depth:
                return index + 1
    return len(masked)


@dataclass
class Mutators:
    """The names of functions that change something through an argument."""

    methods: set[str] = field(default_factory=set)
    functions: set[str] = field(default_factory=set)

    def collect(self, masked: str) -> None:
        for declaration in FUNCTION.finditer(masked):
            opening = after_generics(masked, declaration.end())
            opening = SPACE.match(masked, opening).end()
            if not masked.startswith("(", opening):
                # A macro pattern such as `fn $name`, not a declaration.
                continue
            try:
                parameters = arguments(masked, opening + 1)
            except ValueError:
                continue
            if any(MUTABLE_PARAMETER.search(parameter) for parameter in parameters):
                is_method = SELF_PARAMETER.match(parameters[0])
                (self.methods if is_method else self.functions).add(declaration.group(1))


def called_mutators(argument: str, all_files: Mutators, this_file: Mutators) -> list[str]:
    """The called names in one macro argument that may change something."""
    names = []
    for call in CALL.finditer(argument):
        owner = "".join((call.group("owner") or "").split())
        name = call.group("name")
        if name in ADVANCING or name in KEYWORDS:
            continue
        declared = this_file if name in STANDARD_READERS else all_files
        if owner == ".":
            found = name in STANDARD_MUTATORS or (
                name in all_files.methods and name not in STANDARD_READERS
            )
        elif owner == "self.":
            found = name in STANDARD_MUTATORS or name in declared.methods
        elif owner:
            found = (
                name in STANDARD_MUTATORS
                or name in declared.methods
                or name in declared.functions
            )
        else:
            found = name in all_files.functions
        if found:
            names.append(name)
    names.extend(MEMORY.findall(argument))
    names.extend(ADVANCE.findall(argument))
    if TAKE.search(argument):
        names.append("take")
    for call in REPLACE.finditer(argument):
        # `str::replace` reads and has two arguments; `Option`, `Cell` and
        # `RefCell` replace their value with the only one.
        values = arguments(argument, call.end())
        if len([value for value in values if value.strip()]) == 1:
            names.append("replace")
    return list(dict.fromkeys(names))


def side_effects(
    argument: str, all_files: Mutators, this_file: Mutators, bindings: set[str]
) -> list[str]:
    """What in one macro argument may change something."""
    found = [
        f"calls `{name}`, which can change what it is called with"
        for name in called_mutators(argument, all_files, this_file)
    ]
    for call in CALL.finditer(argument):
        name = call.group("name")
        if not call.group("owner") and name in bindings and name not in all_files.functions:
            found.append(f"calls the mutable binding `{name}`")
    if MUTABLE_BORROW.search(argument):
        found.append("borrows with `&mut`")
    if ASSIGNMENT.search(LOCAL_BINDING.sub("", argument)):
        found.append("assigns a value")
    return found


def check(files: dict[str, str]) -> tuple[int, list[str]]:
    """The number of assertions in `files` (path to text) and the findings."""
    masked_files = {path: mask(text) for path, text in files.items()}
    all_files = Mutators()
    for masked in masked_files.values():
        all_files.collect(masked)
    count = 0
    errors = []
    for path, masked in sorted(masked_files.items()):
        assertions = list(ASSERTION.finditer(masked))
        if not assertions:
            continue
        this_file = Mutators()
        this_file.collect(masked)
        bindings = {name for pair in MUTABLE_BINDING.findall(masked) for name in pair if name}
        for assertion in assertions:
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
                for reason in side_effects(value, all_files, this_file, bindings):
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
        "--files-from",
        metavar="FILE",
        help="read the paths to check from FILE, one a line, or from standard input "
        "with `-` (default: every Rust source)",
    )
    options = parser.parse_args(argv)
    if options.files_from is None:
        paths = sources(ROOT)
    else:
        listing = (
            sys.stdin.read()
            if options.files_from == "-"
            else Path(options.files_from).read_text(encoding="utf-8")
        )
        paths = [(ROOT / line).resolve() for line in listing.splitlines() if line]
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
