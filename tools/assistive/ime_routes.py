"""All Linux demo launches use desktop portal discovery."""

import os
from pathlib import Path

DESKTOP = "name-desktop"


def cases(language, controls, windows):
    for control in controls:
        yield control, control
    if not windows and language == "ja-JP":
        yield "name", DESKTOP


def environment():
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
    if not routes or set(routes) != {"portal"}:
        return ["the demo did not stay on the IBus portal"]
    return []
