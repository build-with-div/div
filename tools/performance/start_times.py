#!/usr/bin/env python3
"""Time how long programs need from their start to their first frame.

    python tools/performance/start_times.py [--runs N] [--json FILE] PROGRAM...

Every PROGRAM is a Div app built with the feature of its system (`linux`,
`macos` or `windows`), such as target/release/hello and
target/release/components-gallery. Each run is a new process with
DIV_RENDER_PNG set: the app mounts its page, draws the first frame, writes it
as a PNG file and ends, without opening a window. So the times hold the start
of the process, the page and one PNG file, and don't hold the window and its
graphics context. The first run is reported alone, because the system may not
have the program in memory yet.

It is a measurement, not a test: the times depend on the machine and on what
else runs there.
"""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path


def windows_usage(process: subprocess.Popen) -> tuple[float, float]:
    """The CPU time in ms and the peak working set in MB of an ended process."""
    from ctypes import wintypes

    class Counters(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD)] + [
            (name, ctypes.c_size_t)
            for name in (
                "PeakWorkingSetSize",
                "WorkingSetSize",
                "QuotaPeakPagedPoolUsage",
                "QuotaPagedPoolUsage",
                "QuotaPeakNonPagedPoolUsage",
                "QuotaNonPagedPoolUsage",
                "PagefileUsage",
                "PeakPagefileUsage",
            )
        ]

    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    handle = wintypes.HANDLE(int(process._handle))
    counters = Counters(cb=ctypes.sizeof(Counters))
    query = kernel32.K32GetProcessMemoryInfo
    query.argtypes = [wintypes.HANDLE, ctypes.POINTER(Counters), wintypes.DWORD]
    if not query(handle, ctypes.byref(counters), counters.cb):
        raise ctypes.WinError(ctypes.get_last_error())
    times = [wintypes.FILETIME() for _ in range(4)]
    query = kernel32.GetProcessTimes
    query.argtypes = [wintypes.HANDLE] + [ctypes.POINTER(wintypes.FILETIME)] * 4
    if not query(handle, *(ctypes.byref(value) for value in times)):
        raise ctypes.WinError(ctypes.get_last_error())
    ticks = sum((value.dwHighDateTime << 32) + value.dwLowDateTime for value in times[2:])
    return ticks / 1e4, counters.PeakWorkingSetSize / 1e6


def run(program: Path, picture: Path) -> dict[str, float]:
    environment = dict(os.environ, DIV_RENDER_PNG=str(picture))
    picture.unlink(missing_ok=True)
    started = time.perf_counter()
    process = subprocess.Popen(
        [str(program)],
        env=environment,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
    )
    if sys.platform == "win32":
        _, errors = process.communicate(timeout=120)
        wall = time.perf_counter() - started
        code = process.returncode
        cpu, peak = windows_usage(process)
    else:
        errors = process.stderr.read()
        _, status, usage = os.wait4(process.pid, 0)
        wall = time.perf_counter() - started
        code = process.returncode = os.waitstatus_to_exitcode(status)
        cpu = (usage.ru_utime + usage.ru_stime) * 1e3
        # macOS counts it in bytes, Linux in units of 1024 of them.
        peak = usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024) / 1e6
    if code != 0 or not picture.exists() or picture.stat().st_size == 0:
        text = errors.decode(errors="replace").strip()
        raise SystemExit(f"{program} drew no first frame (exit code {code}): {text}")
    return {"wall_ms": wall * 1e3, "cpu_ms": cpu, "peak_memory_mb": peak}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("programs", nargs="+", type=Path, metavar="PROGRAM")
    parser.add_argument("--runs", type=int, default=15, help="runs after the first (15)")
    parser.add_argument("--json", type=Path, help="also write the results here")
    arguments = parser.parse_args()
    if arguments.runs < 1:
        parser.error("--runs must be at least 1")
    results = {}
    with tempfile.TemporaryDirectory() as folder:
        picture = Path(folder) / "first-frame.png"
        for program in arguments.programs:
            first = run(program, picture)
            runs = [run(program, picture) for _ in range(arguments.runs)]
            median = {name: statistics.median(one[name] for one in runs) for name in first}
            fastest = min(one["wall_ms"] for one in runs)
            results[program.stem] = {
                "first_wall_ms": round(first["wall_ms"], 2),
                "fastest_wall_ms": round(fastest, 2),
                **{f"median_{name}": round(value, 2) for name, value in median.items()},
                "runs": arguments.runs,
            }
            print(f"{program.stem}: {json.dumps(results[program.stem])}")
    if arguments.json:
        arguments.json.write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
