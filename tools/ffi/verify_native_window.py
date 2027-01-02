#!/usr/bin/env python3
"""Build and run native C/C++ consumers through the shared desktop application loop.

Each consumer prints one line with what its window did, and the report repeats
it. With --require-active-window the system must also give each window its
focus, which on X11 takes a window manager
(tools/platform/x11_window_manager.sh).
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

from verify_abi import DEFAULT_LIBRARY, INCLUDE, MACOS, ROOT, RUNTIME_NAME, WINDOWS, compilers


# What each consumer prints last, whole. A changed line is a missing one.
RESULT_LINES = {
    "c": re.compile(
        r"native C: backend=(?P<backend>\d+) frames=(?P<frames>\d+) resized=(?P<resized>[01]) "
        r"input=(?P<input>\d+) focus=(?P<focus>\d+) blur=(?P<blur>\d+) "
        r"window_focus=(?P<window_focus>[01])", re.ASCII),
    "cc": re.compile(
        r"native C\+\+: backend=(?P<backend>\d+) frames=(?P<frames>\d+) "
        r"input=(?P<input>\d+) focus=(?P<focus>\d+) blur=(?P<blur>\d+) "
        r"window_focus=(?P<window_focus>[01])", re.ASCII),
}
BACKENDS = {"opengl": 1, "software": 2}
# The input events of each consumer's own steps.
INPUT_EVENTS = {"c": 5, "cc": 3}
# The events of the same steps in a window that has the system's focus, as in
# Chromium (tests/fidelity/fixtures/app-services-v1/window-open-linux.json).
ACTIVE_WINDOW = {"window_focus": 1, "focus": 4, "blur": 3}


def parse_result(suffix: str, stdout: str) -> dict[str, int] | None:
    """What a consumer says its window did, or None without exactly one such line."""
    matches = [match for line in stdout.splitlines() if (match := RESULT_LINES[suffix].fullmatch(line))]
    if len(matches) != 1:
        return None
    return {name: int(value) for name, value in matches[0].groupdict().items()}


def consumer_failures(suffix: str, consumer: dict, backend: str, require_active: bool) -> list[str]:
    """Why a consumer's run is not a pass; empty for a pass."""
    failures = []
    if consumer["timed_out"]:
        failures.append("it did not exit in time")
        if "waiting for the system's focus" in consumer["stdout"]:
            failures.append("its window appeared and never got the system's focus")
    elif consumer["returncode"] != 0:
        failures.append(f"exit code {consumer['returncode']}")
    result = consumer["result"]
    if result is None:
        return [*failures, "no single result line of the expected form"]
    expected = {"backend": BACKENDS[backend], "input": INPUT_EVENTS[suffix]}
    if require_active:
        expected |= ACTIVE_WINDOW
    failures += [f"{name}={result[name]}, not {value}"
                 for name, value in expected.items() if result[name] != value]
    if result["frames"] < 2:
        failures.append(f"frames={result['frames']}, not 2 or more")
    return failures


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def partial_output(output: str | bytes | None) -> str:
    """What a killed process had printed: bytes on Linux, text on Windows."""
    return output.decode(errors="replace") if isinstance(output, bytes) else output or ""


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--library", type=Path, default=DEFAULT_LIBRARY)
    parser.add_argument("--backend", choices=("software", "opengl"), default="software")
    parser.add_argument("--protocol", choices=("x11", "xwayland", "win32", "cocoa"), required=True)
    parser.add_argument("--report", type=Path, help="write a source-bound functional smoke report")
    parser.add_argument("--require-active-window", action="store_true",
                        help="wait for the system's focus, and fail when a window does not get it")
    parser.add_argument("--time-limit", type=float, default=45, metavar="SECONDS",
                        help="how long each consumer may run (default: %(default)s)")
    args = parser.parse_args()
    cc, cxx, c_flags, cxx_flags, link_flags = compilers()
    if not cc or not cxx:
        raise SystemExit("a C/C++ compiler is required")
    environment = dict(os.environ)
    if (args.protocol == "win32") != WINDOWS or (args.protocol == "cocoa") != MACOS:
        raise SystemExit("the win32 protocol runs on Windows, cocoa on macOS; x11 and xwayland on Linux")
    if MACOS and args.backend == "opengl":
        raise SystemExit("Div draws with Metal or in software on macOS, and the C ABI names neither Metal nor Vulkan")
    if args.protocol == "x11":
        if not environment.get("DISPLAY"):
            raise SystemExit("X11 smoke requires DISPLAY")
        environment.pop("WAYLAND_DISPLAY", None)
        environment.pop("WAYLAND_SOCKET", None)
    elif args.protocol == "xwayland":
        # A Wayland session's environment, as a user's app gets it.
        if not all(environment.get(name) for name in ("DISPLAY", "WAYLAND_DISPLAY", "XDG_RUNTIME_DIR")):
            raise SystemExit("XWayland smoke requires DISPLAY, WAYLAND_DISPLAY and XDG_RUNTIME_DIR")
    revision = subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, check=True,
                              capture_output=True, text=True).stdout.strip()
    dirty = subprocess.run(["git", "status", "--porcelain", "--untracked-files=all"],
                           cwd=ROOT, check=True, capture_output=True, text=True).stdout.splitlines()
    report = {
        "schema_version": 2,
        "release_qualification": False,
        "kind": "native_c_cpp_window_functional_smoke",
        "source_commit": revision,
        "source_clean": not dirty,
        "source_changes": dirty,
        "protocol": args.protocol,
        "backend": args.backend,
        "requires_active_window": args.require_active_window,
        "library_sha256": digest(args.library.resolve()),
        "header_sha256": digest(INCLUDE / "divui.h"),
        "tool_sha256": digest(Path(__file__).resolve()),
        "consumers": [],
        "passed": False,
    }
    with tempfile.TemporaryDirectory(prefix="divui-native-consumers-") as directory:
        temporary = Path(directory)
        if WINDOWS:
            # The loader finds the DLL beside each consumer executable.
            library = temporary / args.library.name
            shutil.copy2(args.library.resolve(), library)
            import_library = args.library.resolve().with_name(args.library.name + ".lib")
            link_inputs = [str(import_library)]
        else:
            library = temporary / RUNTIME_NAME
            shutil.copy2(args.library.resolve(), library)
            link_inputs = [str(library), f"-Wl,-rpath,{temporary}"]
        for suffix, compiler, flags, standard in (
            ("c", cc, c_flags, "c11"), ("cc", cxx, cxx_flags, "c++17")
        ):
            source = ROOT / "examples/c/native" / f"window.{suffix}"
            object_file = temporary / f"window-{suffix}.o"
            binary = temporary / f"window-{suffix}{'.exe' if WINDOWS else ''}"
            subprocess.run([compiler, f"-std={standard}", "-Wall", "-Wextra", "-Werror",
                            *flags, f"-I{INCLUDE}", str(source), "-c", "-o", str(object_file)],
                           check=True)
            if WINDOWS:
                link = [cxx, *cxx_flags, *link_flags, str(object_file), *link_inputs]
            else:
                linker = [] if MACOS else ["-fuse-ld=lld"]
                link = [cxx, *cxx_flags, *link_flags, *linker, str(object_file), *link_inputs]
            subprocess.run([*link, "-o", str(binary)], check=True)
            consumer = {
                "source": str(source.relative_to(ROOT)),
                "source_sha256": digest(source),
                "binary_sha256": digest(binary),
                "compiler": str(compiler),
                "returncode": None,
                "timed_out": False,
                "stdout": "",
                "stderr": "",
            }
            command = [str(binary), str(BACKENDS[args.backend])]
            if args.require_active_window:
                command.append("active")
            try:
                result = subprocess.run(
                    command, env=environment, capture_output=True, text=True,
                    timeout=args.time_limit,
                )
                consumer.update(returncode=result.returncode, stdout=result.stdout, stderr=result.stderr)
            except subprocess.TimeoutExpired as error:
                consumer["timed_out"] = True
                consumer["stdout"] = partial_output(error.stdout)
                consumer["stderr"] = partial_output(error.stderr)
            consumer["result"] = parse_result(suffix, consumer["stdout"])
            consumer["failures"] = consumer_failures(
                suffix, consumer, args.backend, args.require_active_window)
            report["consumers"].append(consumer)
            print(consumer["stdout"], end="")
            print(consumer["stderr"], end="")
            for failure in consumer["failures"]:
                print(f"{consumer['source']}: {failure}")
    report["passed"] = not any(consumer["failures"] for consumer in report["consumers"])
    if args.report:
        args.report.parent.mkdir(parents=True, exist_ok=True)
        args.report.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    if not report["passed"]:
        raise SystemExit("native C/C++ window consumers failed")
    active = " active window" if args.require_active_window else ""
    print(f"native C/C++ window consumers passed: protocol={args.protocol} backend={args.backend}{active}")


if __name__ == "__main__":
    main()
