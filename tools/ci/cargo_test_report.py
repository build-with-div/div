#!/usr/bin/env python3
"""List the failed tests in the output of `cargo test`, by test program.

    cargo test --no-fail-fast ... 2>&1 | tee test.log
    python tools/ci/cargo_test_report.py test.log

Prints Markdown. The report only describes the log: whether the tests passed is
the exit code of `cargo test`, and this tool does not repeat or change it. A
test program that stopped without a result line is listed too, because its
remaining tests never ran.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path
import re
import sys

ANSI = re.compile(r"\x1b\[[0-9;]*m")
# `Running tests/a.rs (target/debug/deps/a-0123456789abcdef)`, and on Windows
# with backslashes and `.exe`.
RUNNING = re.compile(r"^\s*Running (?P<source>.+) \((?P<program>[^()]+)\)\s*$")
DOC_TESTS = re.compile(r"^\s*Doc-tests (?P<crate>\S+)\s*$")
# The kind of a test follows its name here, but not in the list of failures.
FAILED = re.compile(
    r"^test (?P<name>.+?)(?: - (?:should panic|compile fail|compile))? \.\.\. FAILED\b"
)
# With several threads the word can stand on a line of its own, but the list
# after the last `failures:` names every failed test.
LISTED = re.compile(r"^    (?P<name>\S.*)$")
RESULT = re.compile(
    r"^test result: (?:ok|FAILED)\. (?P<passed>\d+) passed; (?P<failed>\d+) failed; "
    r"(?P<ignored>\d+) ignored;"
)


@dataclass
class Program:
    """One test program of the run."""

    name: str
    passed: int = 0
    failed: int = 0
    ignored: int = 0
    failures: list[str] = field(default_factory=list)
    finished: bool = False

    def add(self, name: str) -> None:
        if name not in self.failures:
            self.failures.append(name)


def program_name(source: str, program: str) -> str:
    """`div_text: unittests src/lib.rs`, from the two parts of a Running line."""
    stem = re.split(r"[\\/]", program)[-1].removesuffix(".exe")
    return f"{re.sub(r'-[0-9a-f]{16}$', '', stem)}: {source}"


def read(log: str) -> list[Program]:
    """The test programs of `log`, in the order they ran."""
    programs: list[Program] = []
    listing = False
    for line in ANSI.sub("", log).splitlines():
        if match := RUNNING.match(line):
            programs.append(Program(program_name(match["source"], match["program"])))
            listing = False
        elif match := DOC_TESTS.match(line):
            programs.append(Program(f"{match['crate']}: documentation"))
            listing = False
        elif not programs:
            continue
        elif match := FAILED.match(line):
            programs[-1].add(match["name"])
        elif match := RESULT.match(line):
            current = programs[-1]
            # Documentation tests of edition 2024 print one line for the merged
            # tests and one for the others.
            current.passed += int(match["passed"])
            current.failed += int(match["failed"])
            current.ignored += int(match["ignored"])
            current.finished = True
            listing = False
        elif line == "failures:":
            listing = True
        elif listing and (match := LISTED.match(line)):
            programs[-1].add(match["name"])
        elif listing and line:
            # The first `failures:` is followed by the output of each test.
            listing = False
    return programs


def report(programs: list[Program]) -> str:
    """The Markdown report."""
    passed = sum(program.passed for program in programs)
    failed = sum(program.failed for program in programs)
    ignored = sum(program.ignored for program in programs)
    lines = [
        "## Tests",
        "",
        f"{len(programs)} test programs: {passed} passed, {failed} failed, {ignored} ignored.",
    ]
    if not programs:
        lines.append("The log names no test program, so nothing was tested.")
    for program in programs:
        if program.finished and not program.failed:
            continue
        lines += ["", f"### {program.name}", ""]
        if not program.finished:
            lines.append("Stopped without a result; the tests after that did not run.")
        lines += [f"- `{name}`" for name in program.failures]
    return "\n".join(lines) + "\n"


def main(arguments: list[str]) -> int:
    if len(arguments) != 1:
        print(__doc__, file=sys.stderr)
        return 2
    log = Path(arguments[0]).read_text(encoding="utf-8", errors="replace")
    print(report(read(log)), end="")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
