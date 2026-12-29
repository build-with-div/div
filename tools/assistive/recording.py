"""Checks that distinguish a recording from a failed attempt to get one."""

import re
from pathlib import Path

from tools.assistive import transcript


def review(path: Path, scenario: str, entries: list[transcript.Entry], reference: bool) -> None:
    """Index exact differences by heading and step, without grading their severity."""
    heading = ""
    with path.open("a", encoding="utf-8") as stream:
        mode = "compared with expected speech" if reference else "first recording, needs review"
        print(f"\n# {scenario} ({mode})", file=stream)
        for number, entry in enumerate(entries, 1):
            if entry.heading:
                heading = entry.title
            elif entry.div != entry.chrome and None not in (entry.div, entry.chrome):
                print(f"\n{number}. {heading} / {entry.title}\n  Div     {entry.div}\n  Chrome  {entry.chrome}",
                      file=stream)


def failures(lines: list[tuple[str, str | None]]) -> list[str]:
    problems = []
    answered = False
    for title, line in lines:
        if line is None:
            continue
        if line.startswith(("(never said in ", "(the program ended with ")):
            problems.append(f"{title}: {line}")
        elif title != "the window opens" and line != transcript.NOTHING:
            answered = True
    if not answered:
        problems.append("no speech after any step")
    return problems


def reader_error(text: str) -> str:
    """Retain exception messages only. Tracebacks can include source lines."""
    last = (text.strip().splitlines() or [""])[-1]
    if re.fullmatch(r"[\w.]+(?:Error|Exception)(?:: .*)?", last):
        return last
    return "(no exception message)"


class SpeechLog:
    """Read only newly completed lines. A poll may catch a write in progress."""

    def __init__(self, path: Path):
        self.path = path
        self.offset = 0
        self.time = None
        self.found = []

    def poll(self, header, texts):
        import datetime

        if not self.path.exists():
            return self.found
        with self.path.open("rb") as stream:
            stream.seek(self.offset)
            for raw in stream:
                if not raw.endswith(b"\n"):
                    break
                line = raw.decode("utf-8-sig", "replace").rstrip("\r\n")
                if match := header.match(line):
                    now = datetime.datetime.now()
                    clock = datetime.time.fromisoformat(match[3])
                    moment = datetime.datetime.combine(now.date(), clock)
                    if moment - now > datetime.timedelta(hours=12):
                        moment -= datetime.timedelta(days=1)
                    self.time = moment.timestamp()
                elif self.time is not None and line.startswith("Speaking ["):
                    if words := texts(line):
                        self.found.append((self.time, ", ".join(words)))
                self.offset = stream.tell()
        return self.found
