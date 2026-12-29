"""What was spoken, as a text that a person can read, and how two compare.

    ## The first fields

    Tab
      Div     Name, edit, required
      Chrome  Name, edit, required

A step at which one side said nothing has `(nothing)`. Several phrases at one
step are divided by ` | `. A line that starts with `  !` is a note: why the two
differ. Notes are written by hand in the expected files and kept.
"""

import re
from dataclasses import dataclass, field

NOTHING = "(nothing)"


@dataclass
class Entry:
    title: str
    heading: bool = False
    div: str | None = None
    chrome: str | None = None
    notes: list[str] = field(default_factory=list)


def spoken(phrases: list[str]) -> str:
    return " | ".join(phrases) if phrases else NOTHING


def join(div: list[tuple[str, str | None]], chrome: list[tuple[str, str | None]]) -> list[Entry]:
    """The two runs of one step file, side by side. Each run is (step, text);
    a heading has no text. A step for one side only is missing in the other."""
    entries, other = [], 0
    for title, text in div:
        entry = Entry(title, heading=text is None, div=text)
        found = next((at for at in range(other, len(chrome)) if chrome[at][0] == title
                      and (chrome[at][1] is None) == (text is None)), None)
        # Look only as far as the next heading, so a step for one side does
        # not pull the rest out of place.
        if found is not None and (text is None or all(t is not None for _, t in chrome[other:found])):
            entries += [Entry(t, heading=x is None, chrome=x) for t, x in chrome[other:found]]
            entry.chrome = chrome[found][1]
            other = found + 1
        entries.append(entry)
    entries += [Entry(t, heading=x is None, chrome=x) for t, x in chrome[other:]]
    return entries


def write(title: str, about: list[str], entries: list[Entry]) -> str:
    lines = [f"# {title}", ""] + about + [""]
    for entry in entries:
        if entry.heading:
            lines += [f"## {entry.title}", ""]
            continue
        lines.append(entry.title)
        if entry.div is not None:
            lines.append(f"  Div     {entry.div}")
        if entry.chrome is not None:
            lines.append(f"  Chrome  {entry.chrome}")
        lines += [f"  ! {note}" for note in entry.notes] + [""]
    return "\n".join(lines).rstrip() + "\n"


def read(text: str) -> list[Entry]:
    """The entries of a written transcript."""
    entries: list[Entry] = []
    lines = text.splitlines()
    # The title and what the file is about, each with an empty line after it.
    for _ in range(2 if text.startswith("# ") else 0):
        lines = lines[lines.index("") + 1:]
    for line in lines:
        if line.startswith("## "):
            entries.append(Entry(line[3:], heading=True))
        elif match := re.match(r"  (Div    |Chrome |!) ?(.*)$", line):
            side, rest = match[1].strip(), match[2]
            if side == "!":
                entries[-1].notes.append(rest)
            else:
                setattr(entries[-1], side.lower(), rest)
        elif line.strip():
            entries.append(Entry(line))
    return entries


def compare(expected: list[Entry], actual: list[Entry]) -> list[str]:
    """How a run differs from the expected file, one line each; none if it is
    the same. Notes do not count."""
    found = []
    if [(e.heading, e.title) for e in expected] != [(a.heading, a.title) for a in actual]:
        found.append("the steps are not the expected ones: write the file again")
        return found
    heading = ""
    for want, got in zip(expected, actual):
        if want.heading:
            heading = want.title
        for side in ("div", "chrome"):
            if getattr(want, side) != getattr(got, side):
                found.append(f"{heading} / {want.title}: {side.title()} said {getattr(got, side)!r}, "
                             f"expected {getattr(want, side)!r}")
    return found


def differences(entries: list[Entry]) -> list[Entry]:
    """The steps at which the two sides were not told the same."""
    return [entry for entry in entries
            if not entry.heading and None not in (entry.div, entry.chrome) and entry.div != entry.chrome]


def keep_notes(old: list[Entry], new: list[Entry]) -> None:
    """Put the notes of the expected file on the same steps of a new run, as
    long as both sides still say what they said."""
    notes = {}
    heading = ""
    for entry in old:
        heading = entry.title if entry.heading else heading
        if entry.notes:
            notes.setdefault((heading, entry.title, entry.div, entry.chrome), entry.notes)
    for entry in new:
        heading = entry.title if entry.heading else heading
        entry.notes = notes.get((heading, entry.title, entry.div, entry.chrome), entry.notes)
