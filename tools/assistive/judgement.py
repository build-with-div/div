"""Separate run failures from observations to review in the paired transcripts."""

import os
from pathlib import Path
import re

from tools.assistive import recording, transcript


def classify(lines):
    # A missed search isn't evidence of speech, even when the error string
    # itself is nonempty. Keep it as a diagnostic in the artifact.
    diagnostics = []
    delivered = []
    for title, text in lines:
        if text and text.startswith("(never said in "):
            diagnostics.append(f"{title}: {text}")
        else:
            delivered.append((title, text))
    return recording.failures(delivered), diagnostics


def check(reader, name, entries, root):
    failures = []
    for folder in [root / "expected", root.parents[1] / "tests/assistive/spoken"]:
        path = folder / reader / f"{name}.txt"
        if path.is_file():
            before = transcript.read(path.read_text(encoding="utf-8"))
            transcript.keep_notes(before, entries)
            failures += [f"{name}: {line}" for line in transcript.compare(before, entries)]
    return failures


def counts(entries):
    paired = [e for e in entries if not e.heading and None not in (e.div, e.chrome)]
    different = len(transcript.differences(paired))
    return len(paired) - different, different


def report(reader, rows, programs=None):
    demos = {}
    for name, entries in rows.items():
        demos.setdefault((programs or {}).get(name, name), []).extend(entries)
    table = [f"### {reader} compared with Chrome"]
    groups = [("Demo", demos)]
    if len(demos) != len(rows):
        groups.append(("Scenario", rows))
    for label, group in groups:
        table += ["", f"| {label} | Equal | Different |", "| --- | ---: | ---: |"]
        for name, entries in group.items():
            same, different = counts(entries)
            table.append(f"| {name} | {same} | {different} |")
    table += ["", "Only paired steps count. See differences.txt and problems.txt in the results.", ""]
    summary = "\n".join(table)
    print(summary)
    if path := os.environ.get("GITHUB_STEP_SUMMARY"):
        with Path(path).open("a", encoding="utf-8") as stream:
            print(summary, file=stream)


def matches(pattern, phrases):
    # A reader can give the name and role in separate phrases on the same key.
    return re.search(pattern, " ".join(phrases)) is not None
