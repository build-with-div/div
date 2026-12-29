"""Prepare copies of the demo programs for the archive."""

from __future__ import annotations

import subprocess
import tempfile
from pathlib import Path

from tools.native_target import native


class PackageError(RuntimeError):
    """The package cannot be made or is wrong."""


def strip_linux(programs: dict[str, bytes], arch: str = "x86_64") -> None:
    """Replace each checked image with its stripped copy, leaving Cargo's files alone."""
    strip = "strip"
    if arch == "aarch64" and native() != "aarch64":
        strip = "aarch64-linux-gnu-strip"
    with tempfile.TemporaryDirectory(prefix="div-demos-") as folder:
        copy = Path(folder) / "program"
        for name, data in programs.items():
            try:
                copy.write_bytes(data)
                done = subprocess.run([strip, "--strip-all", copy], capture_output=True, text=True, errors="replace")
                if done.returncode:
                    raise PackageError(f"{name}: strip failed (exit {done.returncode}): {done.stderr.strip()}")
                programs[name] = copy.read_bytes()
            except OSError as error:
                raise PackageError(f"{name}: could not strip the Linux program: {error}") from error
