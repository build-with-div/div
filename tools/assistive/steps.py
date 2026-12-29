"""The step files in `steps/`: what is pressed, one step per line.

    program signup               the demo
    arguments {work}/notes.md    what it is started with
    file notes.md                a file from `files/` that is copied to {work}
    window Sign up               what its title has in it
    page signup.html             the same interface as a web page

    ## The first fields          a heading of the transcript
    Tab                          press a key or a chord
    Down x3                      press it three times, each a step
    type Ada                     type a text
    seek Tab "Send" 20           press until the reader says "Send" (a regular
                                 expression), at most 20 times; only the last
                                 one is written down
    quiet Tab x3                 press without writing it down
    review next line             the reader's own command for it
    wait 2000                    listen for two seconds
    only nvda: Escape            a step for one reader
    in div: Tab                  a step for one side (div or chrome)
"""

import re
import shlex
from dataclasses import dataclass, field
from pathlib import Path


@dataclass(frozen=True)
class Step:
    kind: str  # heading, key, type, seek, quiet, review, wait
    what: str
    times: int = 1
    until: str = ""
    reader: str = ""
    side: str = ""

    def words(self) -> str:
        """What a seek looks for, without the signs of a regular expression."""
        return re.sub(r"\(\?.*?\)|\\b", "", self.until.partition("(?=")[0])

    def title(self) -> str:
        """How the transcript names it."""
        return {"key": self.what, "type": f"type {self.what}", "seek": f"{self.what} to “{self.words()}”",
                "review": self.what, "wait": f"wait {self.times} ms"}.get(self.kind, self.what)


@dataclass
class Scenario:
    name: str
    program: str = ""
    page: str = ""
    window: str = ""
    arguments: list[str] = field(default_factory=list)
    files: list[str] = field(default_factory=list)
    steps: list[Step] = field(default_factory=list)


def _step(text: str, reader: str, side: str) -> list[Step]:
    if text.startswith("type "):
        return [Step("type", text[5:], reader=reader, side=side)]
    if text.startswith("review "):
        return [Step("review", text[7:], reader=reader, side=side)]
    if text.startswith("wait "):
        return [Step("wait", "wait", times=int(text[5:]), reader=reader, side=side)]
    if text.startswith("seek "):
        match = re.fullmatch(r'seek (\S+) "(.+)" (\d+)', text)
        if not match:
            raise ValueError(f"not a step: {text!r}")
        key, until, most = match.groups()
        return [Step("seek", key, times=int(most), until=until, reader=reader, side=side)]
    kind = "key"
    if text.startswith("quiet "):
        kind, text = "quiet", text[6:]
    match = re.fullmatch(r"(\S+)(?: x(\d+))?", text)
    if not match:
        raise ValueError(f"not a step: {text!r}")
    return [Step(kind, match[1], reader=reader, side=side)] * int(match[2] or 1)


def parse(name: str, text: str) -> Scenario:
    scenario = Scenario(name)
    for number, line in enumerate(text.splitlines(), 1):
        line = line.strip()
        if line.startswith("## "):
            scenario.steps.append(Step("heading", line[3:]))
            continue
        if not line or line.startswith("#"):
            continue
        word, _, rest = line.partition(" ")
        if word in ("program", "page", "window"):
            setattr(scenario, word, rest)
            continue
        if word == "arguments":
            scenario.arguments = shlex.split(rest)
            continue
        if word == "file":
            scenario.files.append(rest)
            continue
        reader = side = ""
        if match := re.match(r"only (\w+): ", line):
            reader, line = match[1], line[match.end():]
        if match := re.match(r"in (div|chrome): ", line):
            side, line = match[1], line[match.end():]
        try:
            scenario.steps += _step(line, reader, side)
        except ValueError as error:
            raise ValueError(f"{name}, line {number}: {error}") from error
    return scenario


def load(path: Path) -> Scenario:
    return parse(path.stem, path.read_text(encoding="utf-8"))
