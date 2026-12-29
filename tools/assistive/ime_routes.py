"""Keep the normal engine probes intact. Only the extra demo loses its address."""

import os
from pathlib import Path

DESKTOP = "name-desktop"


def cases(language, controls, windows):
    for control in controls:
        yield control, control
    if not windows and language == "ja-JP":
        yield "name", DESKTOP


def environment(case):
    if case != DESKTOP:
        return None
    child = os.environ.copy()
    child.pop("IBUS_ADDRESS", None)
    child["DIV_TRACE_IME"] = "1"
    return child


def record(folder: Path) -> list[str]:
    """Record route names only, even when a context disconnects mid-trial."""
    errors = folder / "errors.txt"
    lines = errors.read_text(encoding="utf-8", errors="replace").splitlines() if errors.exists() else []
    names = {"environment", "display-file", "portal", "winit"}
    routes = [line.removeprefix("Div input context: ") for line in lines
              if line.startswith("Div input context: ") and line.removeprefix("Div input context: ") in names]
    report = " -> ".join(routes) or "unobserved"
    (folder / "route.txt").write_text(report + "\n", encoding="utf-8")
    print(folder.parent.name, folder.name, "input route", report, flush=True)
    if folder.name == DESKTOP and (not routes or not set(routes) <= {"display-file", "portal"}):
        return ["desktop launch did not demonstrate IBus discovery"]
    return []
