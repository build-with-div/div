#!/usr/bin/env python3
"""Edit the CSS file of an app under `div dev` and see the running app change.

    python tools/framework/check_live_css.py [--work DIR] [--report FILE]

The app is what `div new` makes, with one more program: the app's own view and
state in a window that is a picture in memory, so nothing opens on the screen.
It clicks the button once, prints a line for every picture that is new, and
ends when `div dev` closes its standard input. `div dev` builds, watches and
talks to it as to any other app. The checks:

1. A changed colour is in the next picture of the same process, which still
   has its state: for a file that is written in place, one that is replaced by
   a rename, and, on Windows, one that its editor keeps locked for a moment.
2. A mistake is printed with the words of a build, and the picture stays.
3. A save of CSS and Rust files together is one build and nothing else.
4. A change during a build, or before the first window is there, is not lost
   and needs no second build.
5. The program `div dev` built has the code for this. The one from a plain
   `cargo build` has neither its name nor the path of the CSS file.

The report has the times from the save to the new picture.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
EXE = ".exe" if os.name == "nt" else ""
MARKER = b"DIV_LIVE_CSS"
TIMEOUT = 900
SAVES = 12
PROGRAM = """//! The app of Div's `check_live_css.py`: its window is a picture in memory.

use std::io::Write;
use std::time::Duration;

use div::prelude::*;
use div::testing::TestApp;
use div::StylePreset;
use ::CRATE::{app, State};

fn main() {
    if std::path::Path::new("slow-start").exists() {
        std::thread::sleep(Duration::from_millis(1500));
    }
    let state = State::new();
    let mut ui = TestApp::new(LogicalSize::new(720.0, 480.0))
        .style_preset(StylePreset::BROWSER)
        .mount(move || app::root(state));
    let button = ui.by_text("Count");
    ui.click(&button);
    ui.pointer_move(Point::new(1.0, 1.0), Modifiers::NONE);
    // The app ends with `div dev`, as one with a window does.
    std::thread::spawn(|| {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
        std::process::exit(0);
    });
    let mut last = Vec::new();
    loop {
        ui.run_ready_tasks();
        let picture = ui.document().render_to_bitmap().expect("a picture");
        if picture.pixels() != last {
            last = picture.pixels().to_vec();
            let area = button.bounding_rect().unwrap().expect("the button is there");
            let (x, y) = (area.x as usize + 4, (area.y + area.height / 2.0) as usize);
            let at = y * picture.stride() + x * 4;
            let [red, green, blue] = [last[at], last[at + 1], last[at + 2]];
            let count = state.count.get();
            println!("picture {} {red} {green} {blue} {count}", std::process::id());
            std::io::stdout().flush().unwrap();
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}
"""


class Failure(Exception):
    """Something `div dev` did or left out."""


class Session:
    """A running `div dev`, with what it and the app print."""

    def __init__(self, cli: str, app: Path, env: dict[str, str]):
        self.events: list[tuple[str, float, str]] = []
        self.news = threading.Condition()
        self.process = subprocess.Popen(
            [cli, "dev", "--bin", "live"],
            cwd=app,
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        for name in ("stdout", "stderr"):
            threading.Thread(target=self._read, args=(name,), daemon=True).start()

    def _read(self, name: str) -> None:
        for line in getattr(self.process, name):
            with self.news:
                self.events.append((name, time.perf_counter(), line.rstrip()))
                self.news.notify_all()

    def mark(self) -> int:
        with self.news:
            return len(self.events)

    def lines(self, start: int, text: str) -> list[str]:
        with self.news:
            return [line for _, _, line in self.events[start:] if text in line]

    def wait(self, start: int, what: str, found, timeout: float = TIMEOUT):
        """The first event since `start` that `found` accepts, with its time."""
        deadline = time.monotonic() + timeout
        with self.news:
            while True:
                for _, at, line in self.events[start:]:
                    result = found(line)
                    if result:
                        return result, at
                left = deadline - time.monotonic()
                if left <= 0 or self.process.poll() is not None:
                    raise Failure(f"no {what}")
                self.news.wait(min(left, 1.0))

    def end(self) -> None:
        self.process.kill()
        self.process.wait()


def picture(red: int | None = None, pid: int | None = None):
    """Accept a line of the app about a picture with this red and process."""

    def found(line: str):
        match = re.fullmatch(r"picture (\d+) (\d+) (\d+) (\d+) (\d+)", line)
        if not match:
            return None
        values = tuple(map(int, match.groups()))
        if red is not None and values[1:4] != (red, 0, 0):
            return None
        return values if pid in (None, values[0]) else None

    return found


def log_of(session: Session) -> str:
    return "\n".join(f"{at:.3f} {line}" for _, at, line in session.events)


def says(text: str):
    return lambda line: line if text in line else None


def in_place(path: Path, text: str) -> None:
    path.write_text(text, encoding="utf-8", newline="\n")


def by_rename(path: Path, text: str) -> None:
    other = path.with_name(f".{path.name}.save")
    in_place(other, text)
    for _ in range(200):
        try:
            return os.replace(other, path)
        except PermissionError:
            # Windows refuses while a program reads the old file.
            time.sleep(0.005)
    os.replace(other, path)


def while_locked(path: Path, text: str) -> None:
    """Write as an editor that lets nobody else open the file for 0.6 s."""
    import ctypes
    from ctypes import wintypes

    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.CreateFileW.restype = wintypes.HANDLE
    kernel.CreateFileW.argtypes = [
        wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p,
        wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE,
    ]
    kernel.WriteFile.argtypes = [
        wintypes.HANDLE, ctypes.c_char_p, wintypes.DWORD, ctypes.c_void_p, ctypes.c_void_p,
    ]
    kernel.FlushFileBuffers.argtypes = [wintypes.HANDLE]
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    generic_write, create_always = 0x4000_0000, 2
    handle = kernel.CreateFileW(str(path), generic_write, 0, None, create_always, 0, None)
    if handle in (None, wintypes.HANDLE(-1).value):
        raise ctypes.WinError(ctypes.get_last_error())
    data = text.encode()
    written = wintypes.DWORD()
    done = kernel.WriteFile(handle, data, len(data), ctypes.byref(written), None)
    kernel.FlushFileBuffers(handle)
    time.sleep(0.6)
    kernel.CloseHandle(handle)
    if not done or written.value != len(data):
        raise OSError(f"cannot write {path}")


def prepare(app: Path) -> None:
    """Add the program without a window to an app of the `default` template."""
    manifest = app / "Cargo.toml"
    text = manifest.read_text(encoding="utf-8")
    crate = re.search(r'^name = "([^"]+)"', text, re.M).group(1).replace("-", "_")
    changed = text.replace('features = ["desktop",', 'features = ["testing", "desktop",', 1)
    if changed == text:
        raise Failure("the template's Cargo.toml has no `desktop` feature")
    manifest.write_text(changed, encoding="utf-8", newline="\n")
    (app / "src" / "bin").mkdir(exist_ok=True)
    in_place(app / "src" / "bin" / "live.rs", PROGRAM.replace("CRATE", crate))


def check(cli: str, app: Path, env: dict[str, str]) -> dict:
    """Run every check on an app that `prepare` has changed."""
    # The words of a build are compared, which colours would break up.
    env = dict(env, CARGO_TERM_COLOR="never")
    css = app / "src" / "app.css"
    rust = app / "src" / "bin" / "live.rs"
    original = css.read_text(encoding="utf-8")
    source = rust.read_text(encoding="utf-8")

    def sheet(red: int) -> str:
        return f"{original}\n.primary {{ background-color: rgb({red}, 0, 0) }}\n"

    in_place(css, sheet(10))
    slow = app / "slow-start"
    slow.unlink(missing_ok=True)
    session = Session(cli, app, env)
    try:
        (pid, *_, count), _ = session.wait(0, "first picture", picture(10))
        if count != 1:
            raise Failure(f"the button was clicked once, but the count is {count}")

        # 1. Every way to save, in the same process and with its state.
        ways = {"in place": in_place, "by rename": by_rename}
        if os.name == "nt":
            ways["locked for 0.6 s"] = while_locked
        times: dict[str, list[float]] = {}
        red = 20
        for way, save in ways.items():
            for _ in range(SAVES if save is not while_locked else 2):
                red += 1
                # Not in step with the watcher's own rhythm.
                time.sleep(0.3 + (red * 37 % 250) / 1000)
                start, before = session.mark(), time.perf_counter()
                save(css, sheet(red))
                (*_, count), at = session.wait(start, f"change saved {way}", picture(red, pid), 20)
                if count != 1:
                    raise Failure("the app lost its state")
                times.setdefault(way, []).append(at - before)
                session.wait(start, "word about it", says("app.css changed; the running app"), 20)
        if len(session.lines(0, "div: built in")) != 1:
            raise Failure("a CSS file caused a build")

        # 2. A mistake, in the words of a build. Replace each sheet in one
        # step. A watcher can see an empty file between truncate and write
        # and report that save before it reports the repair.
        start = session.mark()
        by_rename(css, sheet(60) + ".primary { colr: red }\n")
        mistake, _ = session.wait(start, "mistake", says("error: src/app.css, line "), 20)
        session.wait(start, "word about it", says("keeps the old style"), 20)
        built = subprocess.run(
            ["cargo", "build", "--bin", "live", "--features", "divui/live-css"],
            cwd=app, env=env, capture_output=True, text=True, encoding="utf-8",
        )
        if built.returncode == 0 or mistake not in built.stderr:
            raise Failure(f"a build does not say {mistake!r}:\n{built.stderr}")
        if any(picture()(line) for line in session.lines(start, "picture ")):
            raise Failure("a sheet with a mistake changed the picture")
        start = session.mark()
        by_rename(css, sheet(61))
        session.wait(start, "picture after the repair", picture(61, pid), 20)
        session.wait(start, "word about the repair", says("the running app shows it"), 20)

        # 3. CSS and Rust together: one build, and the app starts once.
        start = session.mark()
        in_place(css, sheet(70))
        in_place(rust, source + "// changed\n")
        (second, *_), _ = session.wait(start, "restart", picture(70))
        if second == pid:
            raise Failure("a Rust file changed without a restart")
        time.sleep(2)
        builds = len(session.lines(start, "div: built in"))
        if builds != 1:
            raise Failure(f"CSS and Rust saved together caused {builds} builds, expected one")
        if session.lines(start, "app.css changed"):
            raise Failure("CSS and Rust saved together also caused a live CSS update")

        # 4. A change during the build, then one while the app starts.
        slow.touch()
        start = session.mark()
        in_place(rust, source)
        session.wait(start, "build", says("change detected, rebuilding"), 20)
        in_place(css, sheet(80))
        session.wait(start, "picture of the change during the build", picture(80))
        time.sleep(1)
        if len(session.lines(start, "div: built in")) != 1:
            raise Failure("a change during the build caused another build")
        start = session.mark()
        in_place(rust, source + "// once more\n")
        executable, _ = session.wait(
            start, "start", lambda line: line.partition(", starting ")[2]
        )
        in_place(css, sheet(90))
        session.wait(start, "picture of the change during the start", picture(90))
        time.sleep(2)
        if len(session.lines(start, "div: built in")) != 1:
            raise Failure("a change while the app starts caused a build")
    except Failure as failure:
        raise Failure(f"{failure}\n{log_of(session)}") from None
    finally:
        session.end()
        slow.unlink(missing_ok=True)
        in_place(css, original)
        in_place(rust, source)

    # 5. What is in the two programs.
    path = str(css).replace("\\", "/").encode()

    def holds(program: Path) -> dict[str, bool]:
        data = program.read_bytes()
        return {"marker": MARKER in data, "path": path in data.replace(b"\\", b"/")}

    live = holds(Path(executable))
    live_size = Path(executable).stat().st_size
    subprocess.run(["cargo", "build", "--bin", "live"], cwd=app, env=env, check=True)
    target = Path(env.get("CARGO_TARGET_DIR") or app / "target")
    plain_program = target / "debug" / f"live{EXE}"
    plain = holds(plain_program)
    if live != {"marker": True, "path": True}:
        raise Failure(f"the program of `div dev` lacks what is searched for: {live}")
    if any(plain.values()):
        raise Failure(f"a plain build has the code of `div dev`: {plain}")

    everyday = [value * 1000 for way in ("in place", "by rename") for value in times[way]]
    return {
        "save_to_picture_ms": {
            "saves": len(everyday),
            "median": round(statistics.median(everyday)),
            "min": round(min(everyday)),
            "max": round(max(everyday)),
        },
        "locked_file_ms": [round(value * 1000) for value in times.get("locked for 0.6 s", [])],
        "mistake": mistake,
        "div_dev_program_bytes": live_size,
        "plain_program_bytes": plain_program.stat().st_size,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--work", type=Path, help="scratch directory (default: a temporary one)")
    parser.add_argument("--report", type=Path, help="write a JSON report here")
    args = parser.parse_args()

    work = args.work or Path(tempfile.mkdtemp(prefix="div-live-css-"))
    work.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ)
    target = Path(env.setdefault("CARGO_TARGET_DIR", str(work / "target")))
    subprocess.run(
        ["cargo", "build", "--locked", "--package", "div-cli"], cwd=REPO, env=env, check=True
    )
    cli = str(target / "debug" / f"div{EXE}")
    app = work / "live-demo"
    if not app.exists():
        subprocess.run(
            [cli, "new", "live-demo", "--template", "default"]
            + ["--framework-path", str(REPO), "--path", str(app)],
            cwd=work, env=env, check=True,
        )
        prepare(app)
        if "FORCE_SKIA_BINARIES_DOWNLOAD" in env:
            # The environment names a finished Skia, which the app's own
            # settings would compile again.
            (app / ".cargo" / "config.toml").unlink()
    try:
        report = check(cli, app, env)
    except Failure as failure:
        print(f"check_live_css: {failure}", file=sys.stderr)
        return 1
    print(json.dumps(report, indent=2))
    if args.report:
        args.report.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
