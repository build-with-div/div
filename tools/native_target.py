"""Rust target names shared by the app and demo checks."""

import platform

ARCHES = ("x86_64", "aarch64")
SYSTEMS = {"windows": "pc-windows-msvc", "linux": "unknown-linux-gnu", "macos": "apple-darwin"}
# What Div is released for. Of the Macs, only those with Apple silicon.
HOSTS = tuple((system, arch) for system in SYSTEMS for arch in ARCHES if (system, arch) != ("macos", "x86_64"))


def native() -> str:
    """Spell the Python host architecture the way Rust does."""
    cpu = platform.machine().lower()
    return {"amd64": "x86_64", "arm64": "aarch64"}.get(cpu, cpu)


def native_system() -> str:
    """This machine's system, by its name in `SYSTEMS`."""
    system = platform.system().lower()
    return "macos" if system == "darwin" else system


def target(system: str, arch: str) -> str:
    """Return the native Rust triple used for releases on this system."""
    return f"{arch}-{SYSTEMS[system.lower()]}"
