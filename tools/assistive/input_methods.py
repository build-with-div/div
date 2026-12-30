"""Try real keyboard composition in each of the three input-methods controls.

Keep the events, the demo's own drawing and the positions of popup windows.
Underline and popup placement need visual review, even when all event checks pass.
"""

import argparse
import ctypes
import json
import re
import subprocess
import sys
import time
import traceback
from pathlib import Path

from tools.assistive import ime_routes, runner_only
from tools.assistive.ime_progress import Progress
from tools.assistive.read_aloud import end_program
from tools.assistive.readers import write_json

WINDOWS = sys.platform == "win32"
ENGINES = {"ja-JP": "mozc-jp", "zh-CN": "libpinyin"}
CONTROLS = {"name": 0, "notes": 2, "message": 3}


def events(path: Path) -> list[dict]:
    lines = path.read_bytes().split(b"\n")
    return [json.loads(line) for line in lines[:-1] if line.startswith(b'{"control":')]


def select_engine(language, keys, handle) -> str:
    if WINDOWS:
        user = ctypes.windll.user32
        thread = user.GetWindowThreadProcessId(handle, None)
        wanted = {"ja-JP": 0x0411, "zh-CN": 0x0804}[language]
        for _ in range(4):
            layout = user.GetKeyboardLayout(thread) & 0xffff
            if layout == wanted:
                keys.press("ImeOn")
                return f"Windows {layout:04x}"
            keys.press("Win+Space")
            time.sleep(1)
        raise RuntimeError(f"Windows did not select {language}, current layout {layout:04x}")
    from tools.assistive import ibus_probe
    return ibus_probe.select(ENGINES[language], keys, handle)


def assess(control: str, phases: dict[str, list[dict]]) -> list[str]:
    """Event evidence independent of what happened to appear in the pictures."""
    failures = []
    if any(e["event"] == "submit" for batch in phases.values() for e in batch):
        failures.append("the form was sent")

    def own(stage):
        return [e for e in phases[stage] if e["control"] == control]

    for stage in ("preview", "convert", "retype"):
        batch = own(stage)
        if not any(e["event"] == "compositionupdate" and e["data"] for e in batch):
            failures.append(f"{stage} had no composition text")
        if not batch or not batch[-1]["value"]:
            failures.append(f"{stage} left no text in the control")
    if not any(e["event"] == "compositionstart" for e in own("preview")):
        failures.append("composition did not start")
    cancel = own("escape")
    if not cancel or cancel[-1]["value"]:
        failures.append("Escape did not restore the empty control")
    if not any(e["event"] == "compositionend" and not e["data"] for e in cancel):
        failures.append("Escape did not end composition")
    for stage in ("choose", "enter"):
        batch = own(stage)
        value = batch[-1]["value"] if batch else ""
        if not value or "\n" in value or not any(e["event"] == "compositionend" and e["data"] == value
                                                for e in batch):
            failures.append(f"{stage} did not commit one composition cleanly")
        if stage == "choose" and not re.search(r"[\u3040-\u30ff\u3400-\u9fff]", value):
            failures.append(f"no Japanese or Chinese candidate in {value!r}")
    return failures


def trial(language: str, control: str, keys, folder: Path) -> list[str]:
    folder.mkdir(parents=True, exist_ok=True)
    progress = Progress(folder)
    log = folder / "events.jsonl"
    program = Path("out/programs") / ("input-methods.exe" if WINDOWS else "input-methods")
    with log.open("wb") as output, (folder / "errors.txt").open("wb") as errors:
        process = subprocess.Popen([program.resolve(), "--log"], stdout=output, stderr=errors,
                                   env=None if WINDOWS else ime_routes.environment())
    snapshots, phases, failures = {}, {}, []
    try:
        handle = keys.find_window(process.pid, "Input methods")
        keys.activate(handle)
        time.sleep(1)
        if not any(e["event"] == "focus" for e in events(log)):
            keys.press("Tab")
            time.sleep(0.5)
        for _ in range(CONTROLS[control]):
            keys.press("Tab")
            time.sleep(0.3)
        focused = [e["control"] for e in events(log) if e["event"] == "focus"]
        if not focused or focused[-1] != control:
            raise RuntimeError(f"wanted {control}, observed focus on {focused}")
        engine = select_engine(language, keys, handle)
        progress.finish(engine)
        print(language, control, engine, flush=True)
        time.sleep(0.7)
        previous = len(events(log))
        spelling = "nihonn" if language == "ja-JP" else "nihao"
        # Pinyin selects the first candidate with Space. Test Enter separately
        # because it can instead accept the unconverted spelling.
        sequence = {
            "empty": [],
            "preview": list(spelling),
            # The Japanese input method of Windows closes its suggestions
            # with the first Escape and clears the text with the second.
            "escape": ["Escape"] * (2 if WINDOWS and language == "ja-JP" else 1),
            "clear": ["Ctrl+a", "Backspace"],
            "convert": list(spelling),
            "candidates": (["Space", "Space"] if WINDOWS else ["Space"]) if language == "ja-JP" else [],
            "choose": ["Enter" if language == "ja-JP" else "Space"],
            "reset": ["Ctrl+a", "Backspace"],
            "retype": list(spelling),
            "enter": ["Enter"],
        }
        for stage, chords in sequence.items():
            progress.begin(stage)
            before = len(failures)
            for chord in chords:
                if not keys.has_focus(handle):
                    raise RuntimeError(f"lost focus before {stage} {chord}")
                keys.press(chord)
                time.sleep(0.11)
            time.sleep(0.6)
            batch = events(log)
            phases[stage] = batch[previous:]
            previous = len(batch)
            windows = keys.windows()
            own = next(w for w in windows if w["handle"] == handle)
            snapshots[stage] = {"keys": chords, "events_through": previous, "demo": own,
                                "control": next((e["place"] for e in reversed(batch)
                                                 if e["control"] == control), None),
                                "other_windows": [w for w in windows if w != own and not w.get("cloaked")]}
            write_json(folder / "positions.json", snapshots)
            if stage not in ("clear", "reset"):
                try:
                    keys.picture(handle, folder / f"{stage}.png")
                except Exception as error:
                    failures.append(f"{stage} picture failed: {error}")
            progress.finish("\n".join(failures[before:]) or f"Recorded {len(phases[stage])} events")
        return failures + assess(control, phases)
    except Exception as error:
        progress.finish(str(error))
        raise
    finally:
        progress.begin("close")
        end_program(process)
        progress.finish("Closed")


def main() -> int:
    runner_only.require()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--languages", choices=ENGINES, nargs="+", required=True)
    parser.add_argument("--control", choices=CONTROLS)
    args = parser.parse_args()
    if WINDOWS:
        from tools.assistive import keys_windows as keys
    else:
        from tools.assistive import keys_x11 as keys
        from tools.assistive import ibus_probe
        ibus_probe.compare({lang: ENGINES[lang] for lang in args.languages}, keys)

    failed = False
    for language in args.languages:
        for control, case in ime_routes.cases(language, CONTROLS, WINDOWS):
            if args.control and case != args.control:
                continue
            folder = Path("out/results/ime") / language / case
            try:
                problems = trial(language, control, keys, folder)
            except Exception as error:
                traceback.print_exc()
                problems = [str(error)]
            if not WINDOWS:
                problems.extend(ime_routes.record(folder))
            failed |= bool(problems)
            message = "\n".join(problems) or "Event checks passed. Inspect the underline and candidate placement."
            print(language, case, message, flush=True)
            (folder / "result.txt").write_text(message + "\n", encoding="utf-8")
    if not WINDOWS:
        ibus_probe.startup()
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
