"""Launch pinned Mac Chrome-for-Testing for the recorders written for Linux.

A Mac with a trackpad shows scrollbars only while it scrolls, and Chrome then
leaves no room for them. The recordings keep the scrollbars that a mouse gets,
on every Mac: the setting is an argument for this one process and no
preference is written.
"""

from __future__ import annotations

import sys


# chrome-mac-arm64.zip of storage.googleapis.com/chrome-for-testing-public/147.0.7727.50/mac-arm64
PLATFORM = "macos" if sys.platform == "darwin" else "linux"
BLANK = "about:blank"


def launch_command(command: list[str], platform: str = PLATFORM) -> list[str]:
    """`command` itself, or on macOS with the arguments a recording needs."""
    if platform != "macos":
        return command
    if command[-1] != BLANK:
        raise ValueError(f"the last argument is not {BLANK}")
    # Chrome reads the setting's value as the address of its first page too,
    # and headless Chrome opens one only. It loads the page to record later.
    return [command[0], "--use-mock-keychain", "--host-resolver-rules=MAP * ~NOTFOUND",
            *command[1:-1], "-AppleShowScrollBars", "Always"]
