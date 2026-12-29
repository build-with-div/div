"""Compare IBus selection with no client, a GTK entry and the three Div controls."""

import json
from pathlib import Path
import subprocess
import sys
import time
import traceback

from tools.assistive import runner_only

US = "xkb:us::eng"
ROOT = Path("out/results/ime")
OBSERVED = set()


def command(*args):
    try:
        result = subprocess.run(args, timeout=8, capture_output=True, text=True, errors="replace")
    except (OSError, subprocess.TimeoutExpired) as error:
        print(*args, error, flush=True)
        return ""
    print(*args, "exit", result.returncode, "stdout", repr(result.stdout), "stderr", repr(result.stderr),
          flush=True)
    return result.stdout.strip() if not result.returncode else ""


def inspect(stage):
    current = command("ibus", "engine")
    # Only report the two engine processes. The kernel truncates comm at 15 bytes.
    output = subprocess.check_output(["ps", "-eo", "pid=,args="], text=True)
    running = []
    for line in output.splitlines():
        fields = line.split()
        if len(fields) > 1:
            name = Path(fields[1]).name
            if name in ("ibus-engine-mozc", "ibus-engine-libpinyin"):
                OBSERVED.add(name)
                running.append([fields[0], name])
    print(stage, "current", repr(current), "processes", running, flush=True)
    return current


def attempt(stage, engine):
    print(stage, "request", engine, flush=True)
    command("ibus", "engine", engine)
    time.sleep(0.5)
    # The CLI can fail after asking the bus to switch. Check the bus independently.
    return inspect(stage)


def select(engine, keys, handle, *, probe=False):
    if not probe:
        # Inherit stderr into the job and tee. A direct success still
        # requires confirmation before typing into the demo.
        try:
            subprocess.run(["ibus", "engine", engine], check=True, timeout=10)
            time.sleep(0.6)
            current = subprocess.check_output(["ibus", "engine"], text=True, timeout=10).strip()
            print("Div direct selection", engine, "observed", repr(current), flush=True)
            if current == engine:
                return current
        except subprocess.SubprocessError as error:
            print("Div direct selection", error, flush=True)
    current = attempt("focused", engine)
    if probe or current != engine:
        time.sleep(2)
        current = attempt("focused + 2s", engine)
    if probe or current != engine:
        attempt("before switch key", US)
        for index in range(3):
            if not keys.has_focus(handle):
                raise RuntimeError("lost focus before the IBus switch key")
            keys.press("Ctrl+Space")
            time.sleep(0.8)
            current = inspect(f"Ctrl+Space {index + 1}")
            if current == engine:
                break
        if current != engine:
            current = attempt("restore requested engine", engine)
    if current != engine:
        raise RuntimeError(f"IBus selected {current!r} instead of {engine}")
    return current


def entry():
    import gi
    gi.require_version("Gtk", "3.0")
    from gi.repository import Gtk
    window = Gtk.Window(title="GTK input comparison")
    field = Gtk.Entry()
    window.add(field)

    def report(widget, preedit=None):
        print(json.dumps({"preedit": preedit, "value": widget.get_text()}), flush=True)

    field.connect("preedit-changed", report)
    field.connect("changed", report)
    window.show_all()
    field.grab_focus()
    Gtk.main()


def gtk_trial(language, engine, keys):
    from tools.assistive.read_aloud import end_program
    folder = ROOT / language / "gtk"
    folder.mkdir(parents=True, exist_ok=True)
    path = folder / "entry.jsonl"
    with path.open("w") as stream:
        process = subprocess.Popen([sys.executable, "-m", "tools.assistive.ibus_probe"], stdout=stream)
    try:
        handle = keys.find_window(process.pid, "GTK input comparison", 10)
        keys.activate(handle)
        select(engine, keys, handle, probe=True)
        for stage, chords in [
            ("preview", "nihonn" if language == "ja-JP" else "nihao"),
            ("commit", ["Space", "Enter"] if language == "ja-JP" else ["Space"]),
        ]:
            for chord in chords:
                if not keys.has_focus(handle):
                    raise RuntimeError("GTK entry lost focus")
                keys.press(chord)
                time.sleep(0.12)
            time.sleep(0.6)
            print(language, "GTK", stage, path.read_text(encoding="utf-8"), flush=True)
        events = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
        print(language, "GTK preedit", any(e["preedit"] for e in events),
              "final value", events[-1]["value"] if events else None, flush=True)
    finally:
        end_program(process)


def compare(engines, keys):
    for engine in engines.values():
        attempt("no client", engine)
    for language, engine in engines.items():
        print("GTK", language, flush=True)
        try:
            gtk_trial(language, engine, keys)
        except Exception:
            traceback.print_exc()
    attempt("before Div", US)


def startup():
    # After the keyboard trials only. Don't replace a working engine or
    # let a manually started engine make the automatic trials look successful.
    for name in ("ibus-engine-mozc", "ibus-engine-libpinyin"):
        if name in OBSERVED:
            print(name, "observed running automatically", flush=True)
            continue
        for directory in ("/usr/libexec", "/usr/lib/ibus-mozc", "/usr/lib/ibus"):
            try:
                process = subprocess.Popen([f"{directory}/{name}", "--ibus"])
            except FileNotFoundError:
                continue
            try:
                print(name, "standalone exit", process.wait(2), flush=True)
            except subprocess.TimeoutExpired:
                print(name, "started and still running after 2 s", flush=True)
                process.terminate()
                try:
                    process.wait(2)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()
            break
        else:
            print(name, "no launch at the expected package paths", flush=True)


if __name__ == "__main__":
    runner_only.require()
    entry()
