"""Rust target names shared by the app and demo checks."""

import platform

ARCHES = ("x86_64", "aarch64")
SYSTEMS = {"windows": "pc-windows-msvc", "linux": "unknown-linux-gnu"}


def native() -> str:
    """Spell the Python host architecture the way Rust does."""
    cpu = platform.machine().lower()
    return {"amd64": "x86_64", "arm64": "aarch64"}.get(cpu, cpu)


def target(system: str, arch: str) -> str:
    """Return the native Rust triple used for releases on this system."""
    return f"{arch}-{SYSTEMS[system.lower()]}"
