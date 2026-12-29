"""Real key events, windows and pictures of one's own window on an X server.

`xdotool`, `xwininfo` and `xwd` are tools of the test machine.
"""

import re
import struct
import subprocess
import time
from pathlib import Path

from tools.assistive.png import png

NAMES = {
    "Enter": "Return", "Space": "space", "Backspace": "BackSpace",
    "PageUp": "Prior", "PageDown": "Next", "Ctrl": "ctrl", "Shift": "shift", "Alt": "alt",
    "Win": "super", "CapsLock": "Caps_Lock", "Period": "period",
}


def _run(*command: str) -> str:
    return subprocess.run(command, check=True, capture_output=True, text=True).stdout


def keysym(chord: str) -> str:
    """A chord such as `Ctrl+Shift+Left` as xdotool writes it."""
    return "+".join(NAMES.get(name, name) for name in chord.split("+"))


def press(chord: str) -> None:
    parts = chord.split("+")
    if parts[0] == "Insert" and len(parts) > 1:
        # The screen reader's own key: it is held while the others are pressed.
        _run("xdotool", "keydown", "Insert")
        time.sleep(0.03)
        try:
            _run("xdotool", "key", "--delay", "20", keysym("+".join(parts[1:])))
        finally:
            _run("xdotool", "keyup", "Insert")
        return
    _run("xdotool", "key", "--delay", "20", keysym(chord))


def write(text: str) -> None:
    _run("xdotool", "type", "--delay", "60", text)


def windows() -> list[dict]:
    """Every mapped window that is a child of the root, or of its frame."""
    found = []
    tree = _run("xwininfo", "-root", "-tree")
    line = re.compile(r'^\s+(0x[0-9a-f]+) (?:"(.*)"|\(has no name\)): \((.*?)\)\s+(\d+)x(\d+)\S*\s+\+(-?\d+)\+(-?\d+)')
    for text in tree.splitlines():
        match = line.match(text)
        if not match:
            continue
        handle, title, name, width, height, x, y = match.groups()
        if int(width) < 8 or int(height) < 8:
            continue
        try:
            mapped = "IsViewable" in _run("xwininfo", "-id", handle)
        except subprocess.CalledProcessError:
            continue
        if mapped:
            found.append({"handle": int(handle, 16), "title": title or "", "class": name,
                          "place": [int(x), int(y), int(width), int(height)]})
    return found


def _process(handle: int) -> int | None:
    text = subprocess.run(["xprop", "-id", str(handle), "_NET_WM_PID"], capture_output=True, text=True).stdout
    match = re.search(r"= (\d+)", text)
    return int(match[1]) if match else None


def _family(process: int) -> set[int]:
    parents = {}
    for stat in Path("/proc").glob("[0-9]*/stat"):
        try:
            text = stat.read_text()
        except OSError:
            continue
        parents[int(stat.parent.name)] = int(text.rsplit(")", 1)[1].split()[1])
    family = {process}
    while more := {pid for pid, parent in parents.items() if parent in family} - family:
        family |= more
    return family


def find_window(process: int, title: str, seconds: float = 30) -> int:
    """The window of `process` whose title has `title` in it."""
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        family = _family(process)
        for window in windows():
            if title in window["title"] and _process(window["handle"]) in family:
                return window["handle"]
        time.sleep(0.2)
    raise TimeoutError(f"no window called {title!r}; there are {windows()}")


def has_focus(handle: int) -> bool:
    text = subprocess.run(["xdotool", "getactivewindow"], capture_output=True, text=True).stdout.strip()
    return text == str(handle)


def activate(handle: int, seconds: float = 10) -> None:
    """Make it the window that gets the keys. Needs a window manager."""
    end = time.monotonic() + seconds
    while not has_focus(handle):
        if time.monotonic() > end:
            raise TimeoutError(f"window {handle} does not come to the front: {windows()}")
        subprocess.run(["xdotool", "windowactivate", "--sync", str(handle)], timeout=10)
        time.sleep(0.2)


def close(handle: int) -> None:
    subprocess.run(["xdotool", "windowclose", str(handle)])


def picture(handle: int, path: Path) -> None:
    """The window's own pixels, as a PNG."""
    data = subprocess.run(["xwd", "-silent", "-id", str(handle)], check=True, capture_output=True).stdout
    header = struct.unpack(">25I", data[:100])
    size, width, height, bits, stride, colors = (header[0], header[4], header[5], header[11],
                                                 header[12], header[19])
    if bits != 32:
        raise ValueError(f"the X server draws with {bits} bits for a pixel, not 32")
    pixels = data[size + colors * 12:]
    rows = b"".join(pixels[y * stride:y * stride + width * 4] for y in range(height))
    path.write_bytes(png(width, height, rows))


def clipboard() -> str:
    return subprocess.run(["xclip", "-selection", "clipboard", "-o"], capture_output=True, text=True).stdout
