#!/usr/bin/env python3
"""Let a screen reader read the demos, and the same interfaces in Chrome.

    python tools/assistive/read_aloud.py --reader nvda --reader-program NVDA.EXE \\
        --programs FOLDER --chrome CHROME.EXE --output OUT [--only signup,todo]

Real windows get real key events, step by step (`steps/`); what the reader
would have spoken after each is written to `OUT/<step file>.txt`, for the demo
and for the web page beside each other. `tools/assistive/expected/<reader>` has
the expected files; any difference ends in exit code 1. Runs on GitHub's
runners only; the workflow `assistive.yml` starts it. docs/CI.md says more.
"""

import argparse
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
import traceback
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.assistive import judgement, prepare, recording, runner_only, transcript  # noqa: E402
from tools.assistive import orca_comparison  # noqa: E402
from tools.assistive.readers import READERS, write_json  # noqa: E402
from tools.assistive.steps import Scenario, Step  # noqa: E402

HERE = Path(__file__).resolve().parent
EXPECTED = HERE / "expected"

# After a key: how long the first word may take, and how long a silence ends it.
FIRST, SILENCE = 1.6, 0.55


class Session:
    """One window that is read: a demo or a page."""

    def __init__(self, reader, keys, side: str, window: int):
        self.reader, self.keys, self.side, self.window = reader, keys, side, window
        self.heard = len(reader.said())
        self.lines: list[tuple[str, str | None]] = []
        self.delays: list[tuple[str, float]] = []
        self.presses = []
        self.delay = 0.0

    def listen(self, since: float, first: float = FIRST, silence: float = SILENCE) -> list[str]:
        """What is spoken from now on, until it is quiet."""
        self.reader.after()
        end = since + first
        count, last = self.heard, time.time()
        while True:
            said = self.reader.said()
            if time.time() - since > 45:
                raise TimeoutError("the reader did not fall silent")
            if len(said) > count:
                count, last = len(said), time.time()
            now = time.time()
            if (count > self.heard and now - last > silence) or (count == self.heard and now > end):
                break
            time.sleep(0.05)
        new = self.reader.said()[self.heard:]
        self.heard += len(new)
        if new:
            self.delay = max(0.0, new[0][0] - since)
        phrases = [text for _, text in new]
        if self.side == "chrome" and self.reader.name == "orca":
            return orca_comparison.page_speech(phrases)
        return phrases

    def press(self, chord: str) -> list[str]:
        if not self.keys.has_focus(self.window):
            # So that no key goes astray. The transcript says that it happened.
            self.keys.activate(self.window)
            self.lines.append(("(another window had taken the focus)", transcript.spoken(self.listen(time.time()))))
        since = time.time()
        self.keys.press(chord)
        phrases = self.listen(since)
        self.presses.append({"time": since, "key": chord, "speech": phrases})
        return phrases

    def do(self, step: Step) -> None:
        if step.kind == "heading":
            self.lines.append((step.what, None))
            return
        if step.kind == "quiet":
            self.press(step.what)
            return
        if step.kind == "seek":
            for _ in range(step.times):
                phrases = self.press(step.what)
                if judgement.matches(step.until, phrases):
                    break
            else:
                phrases = [f"(never said in {step.times} presses; last: {transcript.spoken(phrases)})"]
        elif step.kind == "review":
            chord = self.reader.review.get(step.what)
            if chord is None:
                return
            phrases = self.press(chord)
        elif step.kind == "type":
            if not self.keys.has_focus(self.window):
                self.keys.activate(self.window)
            since = time.time()
            self.keys.write(step.what)
            phrases = self.listen(since)
        elif step.kind == "wait":
            phrases = self.listen(time.time(), first=step.times / 1000)
        else:
            phrases = self.press(step.what)
        if phrases and step.kind in ("key", "seek"):
            self.delays.append((step.title(), round(self.delay * 1000)))
        self.lines.append((step.title(), transcript.spoken(phrases)))


def chrome_command(chrome: Path, page: Path, profile: Path) -> list[str]:
    command = [str(chrome), f"--app={page.as_uri()}", f"--user-data-dir={profile}", "--no-first-run",
               "--no-default-browser-check", "--test-type", "--disable-infobars",
               "--disable-background-networking", "--disable-component-update",
               "--disable-sync", "--password-store=basic", "--window-size=1100,900", "--lang=en-US"]
    if sys.platform == "linux":
        command.append("--force-renderer-accessibility")
    return command


def run_side(side: str, scenario: Scenario, options, reader, keys, work: Path) -> Session | None:
    if side == "div":
        suffix = ".exe" if sys.platform == "win32" else ""
        program = next(options.programs.rglob(scenario.program + suffix), None)
        if program is None:
            raise FileNotFoundError(f"no program {scenario.program} in {options.programs}")
        for name in scenario.files:
            shutil.copy(HERE / "files" / name, work / name)
        arguments = [argument.replace("{work}", str(work)) for argument in scenario.arguments]
        command = [str(program), *arguments]
    else:
        command = chrome_command(options.chrome, HERE / "pages" / scenario.page, work / "profile")
    session = None
    with open(work / f"{side}.log", "w") as output:
        process = subprocess.Popen(command, cwd=work, stdout=output, stderr=output)
    try:
        heard = len(reader.said())
        window = keys.find_window(process.pid, scenario.window, 60)
        keys.activate(window)
        session = Session(reader, keys, side, window)
        if reader.name == "orca":
            session.presses.append({"time": time.time(), "pid": process.pid, "key": "opened", "speech": []})
        session.heard = heard
        session.lines.append(("the window opens",
                              transcript.spoken(session.listen(time.time(), first=8, silence=1.5))))
        if reader.name == "orca" and side == "chrome" and scenario.name != "markdown":
            orca_comparison.focus_mode(session)
        for step in scenario.steps:
            if step.reader not in ("", reader.name) or step.side not in ("", side):
                continue
            if process.poll() is not None:
                session.lines.append((step.title(), f"(the program ended with {process.returncode})"))
                break
            session.do(step)
        try:
            keys.picture(window, options.output / f"{scenario.name}-{side}.png")
        except Exception as error:  # a picture is a help, not a result
            print(f"no picture of {scenario.name} ({side}): {error}")
        return session
    finally:
        end_program(process)
        if session:
            write_json(options.output / f"{scenario.name}-{side}-keys.json", session.presses)
        shutil.copy(work / f"{side}.log", options.output / f"{scenario.name}-{side}.log")


def end_program(process: subprocess.Popen) -> None:
    if sys.platform == "win32":
        subprocess.run(["taskkill", "/f", "/t", "/pid", str(process.pid)],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    else:
        process.terminate()
    try:
        process.wait(15)
    except subprocess.TimeoutExpired:
        process.kill()
    time.sleep(1.5)


def summary(name: str, session: Session) -> dict:
    delays = [delay for _, delay in session.delays]
    if not delays:
        return {}
    slowest = max(session.delays, key=lambda pair: pair[1])
    return {"scenario": name, "side": session.side, "answers": len(delays),
            "median_ms": statistics.median(delays), "slowest_ms": slowest[1], "slowest_at": slowest[0]}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--reader", choices=READERS, required=True)
    parser.add_argument("--reader-program", type=Path, required=True)
    parser.add_argument("--programs", type=Path, required=True)
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--only", default="", help="step files, divided by commas; all by default")
    options = parser.parse_args()
    runner_only.require()
    if sys.platform == "win32":
        from tools.assistive import keys_windows as keys
    else:
        from tools.assistive import keys_x11 as keys

    # File addresses and changed working folders need whole paths.
    for name in ("reader_program", "programs", "chrome", "output"):
        setattr(options, name, getattr(options, name).absolute())
    options.output.mkdir(parents=True, exist_ok=True)
    scenarios = prepare.selected(options.only)
    # A timeout or failed start must never put a reader log in an artifact.
    work = Path(tempfile.mkdtemp(prefix="div-reader-"))
    reader = READERS[options.reader](options.reader_program, work)
    failures, times = [], []
    diagnostics, rows = [], {}
    try:
        reader.start()
        about = [f"Read by {reader.version()}. Chrome is Chrome for Testing {prepare.CHROME} with the page",
                 "in tools/assistive/pages."]
        print(about[0], flush=True)
        for scenario in scenarios:
            sessions = {}
            for side in ("div", "chrome"):
                own = work / f"{scenario.name}-{side}"
                own.mkdir(exist_ok=True)
                began = time.monotonic()
                errors_before = len(reader.problems()) if reader.name == "orca" else 0
                try:
                    sessions[side] = run_side(side, scenario, options, reader, keys, own)
                    errors, notes = judgement.classify(sessions[side].lines)
                    failures.extend(f"{scenario.name} ({side}): {issue}" for issue in errors)
                    diagnostics.extend(f"{scenario.name} ({side}): {issue}" for issue in notes)
                except Exception as error:
                    failures.append(f"{scenario.name} ({side}): {error}")
                    traceback.print_exc()
                if reader.name == "orca":
                    diagnostics.extend(f"{scenario.name} ({side}): {issue}"
                                       for issue in reader.problems()[errors_before:])
                print(f"{scenario.name} ({side}): {time.monotonic() - began:.0f} s", flush=True)
            lines = {side: session.lines if session else [] for side, session in sessions.items()}
            entries = transcript.join(lines.get("div", []), lines.get("chrome", []))
            old = EXPECTED / reader.name / f"{scenario.name}.txt"
            recording.review(options.output / "differences.txt", scenario.name, entries, old.exists())
            rows[scenario.name] = entries
            failures.extend(judgement.check(reader.name, scenario.name, entries, HERE))
            text = transcript.write(scenario.program.replace("-", " "), about, entries)
            (options.output / f"{scenario.name}.txt").write_text(text, encoding="utf-8", newline="\n")
            print(text, flush=True)
            if reader.name != "narrator":
                times += [found for session in sessions.values() if session and (found := summary(scenario.name, session))]
            print(scenario.name, "equal, different", judgement.counts(entries), flush=True)
    except Exception as error:
        failures.append(str(error))
        traceback.print_exc()
    finally:
        problems = sorted(set(reader.problems()))
        judgement.report(reader.name, rows, {s.name: s.program for s in scenarios})
        if reader.process is not None and reader.process.poll() is not None:
            failures.append("the reader stopped before the end of the run")
        if reader.process is not None:
            try:
                reader.stop()
            except Exception as error:
                diagnostics.append(f"reader shutdown: {error}")
        write_json(options.output / "times.json", times)
        (options.output / "problems.txt").write_text("\n".join(problems + diagnostics + failures) + "\n", encoding="utf-8")
        shutil.rmtree(work, ignore_errors=True)
    for found in times:
        print("{scenario} ({side}): {answers} answers, median {median_ms:.0f} ms, slowest {slowest_ms} ms "
              "at {slowest_at}".format(**found))
    for line in [f"the reader's log: {problem}" for problem in problems] + diagnostics + failures:
        print(line)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
