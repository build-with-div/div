"""The screen readers: how each is started, and what it would have spoken.

NVDA and Orca are programs of their own, run as they are published. NVDA's text
comes from the log that it writes on request, Orca's from the speech service in
`speech_socket.py`, Narrator's from its command that copies the last phrase.
"""

import ast
import datetime
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

HEADER = re.compile(r"^([A-Z]+) - (\S+) \((\d\d:\d\d:\d\d\.\d{3})\) - (.*)$")


def texts(sequence: str) -> list[str]:
    """The texts in a spoken sequence of NVDA's log, without its commands:
    `Speaking [LangChangeCommand ('en_US'), 'Name', 'edit']` has two."""
    found, depth, at = [], 0, sequence.index("[") + 1
    while at < len(sequence):
        character = sequence[at]
        if character in "'\"":
            end = at + 1
            while sequence[end] != character:
                end += 2 if sequence[end] == "\\" else 1
            if depth == 0:
                found.append(ast.literal_eval(sequence[at:end + 1]))
            at = end
        elif character in "([<{":
            depth += 1
        elif character in ")]>}":
            if depth == 0:
                break
            depth -= 1
        at += 1
    return [" ".join(text.split()) for text in found if text.strip()]


def log_entries(log: str) -> list[tuple[str, str, str, str]]:
    """Level, place, time of day and text of each entry of NVDA's log."""
    entries = []
    for line in log.splitlines():
        if match := HEADER.match(line):
            entries.append([match[1], match[2], match[3], ""])
        elif entries:
            entries[-1][3] += line + "\n"
    return [tuple(entry) for entry in entries]


class Nvda:
    """A portable copy with the silent synthesizer."""

    name = "nvda"
    review = {
        "line": "Insert+Shift+Period", "previous line": "Insert+Up", "next line": "Insert+Down",
        "word": "Insert+Ctrl+Period", "previous word": "Insert+Ctrl+Left",
        "next word": "Insert+Ctrl+Right", "focus": "Insert+Tab", "title": "Insert+t",
        "read on": "Insert+a", "caret line": "Insert+l",
        "object": "Insert+Shift+o", "inside": "Insert+Shift+Down", "outside": "Insert+Shift+Up",
        "next object": "Insert+Shift+Right", "previous object": "Insert+Shift+Left",
        "window": "Insert+b",
    }
    SETTINGS = """schemaVersion = 2
[general]
	showWelcomeDialogAtStartup = False
	saveConfigurationOnExit = False
	askToExit = False
	playStartAndExitSounds = False
[update]
	autoCheck = False
	startupNotification = False
	askedAllowUsageStats = True
	allowUsageStats = False
[speech]
	synth = silence
[braille]
	display = noBraille
[keyboard]
	keyboardLayout = laptop
	useNumpadInsertAsNVDAModifierKey = True
	useExtendedInsertAsNVDAModifierKey = True
"""

    def __init__(self, program: Path, work: Path):
        self.program, self.log = program, work / "nvda.log"
        self.process = None

    def start(self) -> None:
        settings = self.program.parent / "userConfig" / "nvda.ini"
        settings.parent.mkdir(exist_ok=True)
        settings.write_text(self.SETTINGS, encoding="utf-8")
        self.process = subprocess.Popen(
            [self.program, "--minimal", "--disable-addons", "--log-level=12", f"--log-file={self.log}"])
        end = time.monotonic() + 90
        while "NVDA initialized" not in self._text():
            if time.monotonic() > end:
                raise TimeoutError("NVDA does not start; its log has these entries: "
                                   + "\n".join(self.problems()[-20:]))
            time.sleep(0.3)
        time.sleep(1)

    def _text(self) -> str:
        return self.log.read_text(encoding="utf-8", errors="replace") if self.log.exists() else ""

    def said(self) -> list[tuple[float, str]]:
        """What it would have spoken so far, with the time of each."""
        today = datetime.date.today().isoformat()
        found = []
        for _, _, clock, text in log_entries(self._text()):
            if text.startswith("Speaking ["):
                if words := texts(text):
                    moment = datetime.datetime.fromisoformat(f"{today}T{clock}").timestamp()
                    found.append((moment, ", ".join(words)))
        return found

    def problems(self) -> list[str]:
        """The errors in its log: where, and the last line of each."""
        return [f"{level} {place}: {(text.strip().splitlines() or [''])[-1]}"
                for level, place, _, text in log_entries(self._text())
                if level in ("ERROR", "CRITICAL")]

    def version(self) -> str:
        found = re.search(r"NVDA version (\S+)|Starting NVDA version (\S+)", self._text())
        return f"NVDA {next(filter(None, found.groups()))}" if found else "NVDA"

    def after(self) -> None:
        """Nothing to do after a key."""

    def stop(self) -> None:
        subprocess.run([self.program, "--quit"], timeout=30)


class Narrator:
    """Windows' own. It has no log: after each key it is asked for its last phrase."""

    name = "narrator"
    review = {
        "line": "CapsLock+i", "previous line": "CapsLock+u", "next line": "CapsLock+o",
        "word": "CapsLock+k", "previous word": "CapsLock+j", "next word": "CapsLock+l",
        "focus": "CapsLock+Tab", "title": "CapsLock+t", "read on": "CapsLock+r",
        "caret line": "CapsLock+i", "object": "CapsLock+Tab", "window": "CapsLock+w",
        "next object": "CapsLock+Right", "previous object": "CapsLock+Left",
    }

    def __init__(self, program: Path, work: Path):
        self.program, self.phrases, self.last = program, [], ""
        self.process = None

    def start(self) -> None:
        for key, name, value in [("NarratorHome", "AutoStart", "0"), ("NarratorHome", "MinimizeType", "1"),
                                 ("NoRoam", "WinEnterLaunchEnabled", "0"), ("NoRoam", "EchoChars", "0"),
                                 ("NoRoam", "OnlineServicesEnabled", "0")]:
            subprocess.run(["reg", "add", rf"HKCU\Software\Microsoft\Narrator\{key}", "/v", name,
                            "/t", "REG_DWORD", "/d", value, "/f"], check=True, stdout=subprocess.DEVNULL)
        self.process = subprocess.Popen([self.program])
        time.sleep(12)
        if self.process.poll() is not None:
            raise RuntimeError(f"Narrator ended with {self.process.returncode}")

    def after(self) -> None:
        from tools.assistive import keys_windows

        time.sleep(1.2)
        keys_windows.press("CapsLock+Ctrl+x")
        time.sleep(0.4)
        phrase = " ".join(keys_windows.clipboard().split())
        if phrase and phrase != self.last:
            self.phrases.append((time.time(), phrase))
        self.last = phrase

    def said(self) -> list[tuple[float, str]]:
        return list(self.phrases)

    def problems(self) -> list[str]:
        return []

    def version(self) -> str:
        return f"Narrator of Windows {sys.getwindowsversion().build}"

    def stop(self) -> None:
        subprocess.run(["taskkill", "/f", "/im", "Narrator.exe"], stdout=subprocess.DEVNULL)


class Orca:
    """Ubuntu's package, with the speech service that writes down."""

    name = "orca"
    # The number pad without Num Lock, as on a desktop keyboard.
    review = {
        "previous line": "KP_Home", "line": "KP_Up", "next line": "KP_Prior",
        "previous word": "KP_Left", "word": "KP_Begin", "next word": "KP_Right",
        "focus": "Insert+KP_Enter", "title": "Insert+KP_Enter", "read on": "KP_Add",
        "caret line": "Insert+KP_Up", "object": "KP_Begin", "window": "Insert+KP_Enter",
        "next object": "KP_Next", "previous object": "KP_End",
    }

    def __init__(self, program: Path, work: Path):
        from tools.assistive.speech_socket import SpeechSocket

        self.program, self.debug = program, work / "orca-debug.txt"
        path = Path(os.environ["XDG_RUNTIME_DIR"]) / "speech-dispatcher" / "speechd.sock"
        self.service = SpeechSocket(path)
        self.environment = dict(os.environ, SPEECHD_ADDRESS=f"unix_socket:{path}")
        self.process = None

    def start(self) -> None:
        self.process = subprocess.Popen([self.program, "--replace", f"--debug-file={self.debug}"],
                                        env=self.environment)
        end = time.monotonic() + 60
        while not self.service.said:
            if time.monotonic() > end or self.process.poll() is not None:
                raise TimeoutError(f"Orca says nothing (ended: {self.process.poll()}); it asked the speech "
                                   f"service for {self.service.talk[-20:]}")
            time.sleep(0.3)
        time.sleep(2)

    def said(self) -> list[tuple[float, str]]:
        return list(self.service.said)

    def problems(self) -> list[str]:
        text = self.debug.read_text(errors="replace") if self.debug.exists() else ""
        return [line.strip() for line in text.splitlines() if re.match(r"^\w*(Error|Exception)\b", line)]

    def version(self) -> str:
        shown = subprocess.run([self.program, "--version"], capture_output=True, text=True).stdout.strip()
        return f"Orca {shown.splitlines()[-1].removeprefix('orca').strip()}" if shown else "Orca"

    def after(self) -> None:
        """Nothing to do after a key."""

    def stop(self) -> None:
        self.process.terminate()
        try:
            self.process.wait(10)
        except subprocess.TimeoutExpired:
            self.process.kill()
        self.service.close()


READERS = {reader.name: reader for reader in (Nvda, Narrator, Orca)}


def write_json(path: Path, value) -> None:
    path.write_text(json.dumps(value, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
