"""Bound servicing, profile selection and each field independently on a hosted runner."""

import argparse
from pathlib import Path
import subprocess
import sys
import time

from tools.assistive import runner_only
from tools.assistive.input_methods import CONTROLS, ENGINES

PHASES = {"before": 15, "install": 165, "after": 15, "profile": 30}
FIELD_SECONDS = 34
BUDGET = 340


def wait_for_field(process, folder, limit):
    deadline = time.monotonic() + limit
    current, due = None, deadline
    while True:
        active = folder / "stage.txt"
        stage = active.read_text(encoding="utf-8").strip() if active.exists() else ""
        now = time.monotonic()
        if stage and stage != current:
            current = stage
            due = min(deadline, now + (13 if stage == "focus" else 6))
        if now >= due:
            if current:
                (folder / "steps" / (current + ".txt")).write_text("Timed out\n", encoding="utf-8")
            raise subprocess.TimeoutExpired(process.args, limit)
        try:
            return process.wait(timeout=min(0.25, due - now))
        except subprocess.TimeoutExpired:
            pass


def bounded(args, limit, field=None):
    process = subprocess.Popen(args)
    try:
        if field is not None:
            return wait_for_field(process, field, limit)
        return process.wait(timeout=limit)
    except subprocess.TimeoutExpired:
        # Include any demo child holding focus. Never wait indefinitely for
        # a servicing command or its process tree to respond to termination.
        try:
            subprocess.run(["taskkill", "/t", "/f", "/pid", str(process.pid)], timeout=3)
        finally:
            if process.poll() is None:
                process.kill()
        raise


def run(language, root):
    deadline = time.monotonic() + BUDGET
    folder = root / "ime" / language
    record = root / (language + ".txt")
    steps = {}
    for phase, seconds in PHASES.items():
        steps[phase] = (["powershell.exe", "-NoProfile", "-NonInteractive", "-File",
                         "tools/assistive/windows-ime.ps1", language, phase], seconds)
    for field in CONTROLS:
        steps[field] = ([sys.executable, "-u", "-m", "tools.assistive.input_methods",
                         "--languages", language, "--control", field], FIELD_SECONDS)
    for name in steps:
        (folder / name).mkdir(parents=True, exist_ok=True)
        (folder / name / "result.txt").write_text("Not run. Awaiting " + name + "\n", encoding="utf-8")
    failed = False
    for name, (command, seconds) in steps.items():
        result = folder / name / "result.txt"
        started = time.monotonic()
        limit = min(seconds, deadline - started)
        print(language, name, "budget", round(limit), flush=True)
        status = "Not run. Language budget exhausted"
        if limit > 0:
            try:
                code = bounded(command, limit, result.parent if name in CONTROLS else None)
                status = f"Exit {code}"
                if name in CONTROLS:
                    detail = result.read_text(encoding="utf-8").strip()
                    if detail.startswith("Not run."):
                        status = "Failed. Field produced no result"
                    else:
                        status += "\n" + detail
            except subprocess.TimeoutExpired:
                status = f"Timed out in {name}"
            except OSError as error:
                status = f"Failed. {error}"
        failed |= status.splitlines()[0] != "Exit 0"
        elapsed = time.monotonic() - started
        result.write_text(f"{status}\nElapsed {elapsed:.1f} seconds\n", encoding="utf-8")
        line = f"{name} {elapsed:.1f}s {status.splitlines()[0]}"
        print(language, line, flush=True)
        with record.open("a", encoding="utf-8") as log:
            print(line, file=log)
    return int(failed)


if __name__ == "__main__":
    runner_only.require()
    parser = argparse.ArgumentParser()
    parser.add_argument("language", choices=ENGINES)
    sys.exit(run(parser.parse_args().language, Path("out/results")))
