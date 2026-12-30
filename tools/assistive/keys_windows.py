"""Real key events, windows and pictures of one's own window on Windows."""

import ctypes
import ctypes.wintypes as w
import struct
import time
from pathlib import Path

from tools.assistive.png import png

user32 = ctypes.WinDLL("user32", use_last_error=True)
gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

VK = {
    "Tab": 0x09, "Enter": 0x0D, "Escape": 0x1B, "Space": 0x20, "Backspace": 0x08,
    "PageUp": 0x21, "PageDown": 0x22, "End": 0x23, "Home": 0x24,
    "Left": 0x25, "Up": 0x26, "Right": 0x27, "Down": 0x28,
    "Insert": 0x2D, "Delete": 0x2E, "CapsLock": 0x14,
    "Shift": 0x10, "Ctrl": 0x11, "Alt": 0x12, "Win": 0x5B,
    "ImeOn": 0x16, "ImeOff": 0x1A, "Period": 0xBE,
    **{f"F{n}": 0x6F + n for n in range(1, 13)},
}
# Keys that the scan code alone would take for one of the number pad.
EXTENDED = {0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x2D, 0x2E, 0x5B}

KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP = 0x1, 0x2


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [("wVk", w.WORD), ("wScan", w.WORD), ("dwFlags", w.DWORD),
                ("time", w.DWORD), ("dwExtraInfo", ctypes.c_size_t)]


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [("dx", w.LONG), ("dy", w.LONG), ("mouseData", w.DWORD), ("dwFlags", w.DWORD),
                ("time", w.DWORD), ("dwExtraInfo", ctypes.c_size_t)]


class _Input(ctypes.Union):
    _fields_ = [("ki", KEYBDINPUT), ("mi", MOUSEINPUT)]


class INPUT(ctypes.Structure):
    _anonymous_ = ("u",)
    _fields_ = [("type", w.DWORD), ("u", _Input)]


def _send(code: int, up: bool) -> None:
    flags = (KEYEVENTF_KEYUP if up else 0) | (KEYEVENTF_EXTENDEDKEY if code in EXTENDED else 0)
    event = INPUT(type=1)
    event.ki = KEYBDINPUT(code, user32.MapVirtualKeyW(code, 0), flags, 0, 0)
    if user32.SendInput(1, ctypes.byref(event), ctypes.sizeof(INPUT)) != 1:
        raise OSError(ctypes.get_last_error(), "SendInput was refused")


def codes(chord: str) -> list[int]:
    """The key codes of a chord such as `Ctrl+Shift+Left`."""
    names = chord.split("+") if chord != "+" else [chord]
    found = []
    for name in names:
        if name in VK:
            found.append(VK[name])
            continue
        if len(name) != 1:
            raise ValueError(f"no key is called {name!r}")
        code = user32.VkKeyScanW(ord(name))
        if code == -1:
            raise ValueError(f"the keyboard has no key for {name!r}")
        if code & 0x100 and VK["Shift"] not in found:
            found.append(VK["Shift"])
        found.append(code & 0xFF)
    return found


def press(chord: str) -> None:
    down = codes(chord)
    for code in down:
        _send(code, False)
        time.sleep(0.012)
    for code in reversed(down):
        _send(code, True)
        time.sleep(0.012)


def write(text: str) -> None:
    """Type `text` with the keys that a person would use."""
    for character in text:
        press("Space" if character == " " else character)
        time.sleep(0.04)


_EnumProc = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)


def windows() -> list[dict]:
    """Every visible window: its handle, process, class, title and place."""
    found = []

    def one(handle, _):
        if not user32.IsWindowVisible(handle):
            return True
        process = w.DWORD()
        user32.GetWindowThreadProcessId(handle, ctypes.byref(process))
        name, title = ctypes.create_unicode_buffer(256), ctypes.create_unicode_buffer(512)
        user32.GetClassNameW(handle, name, 256)
        user32.GetWindowTextW(handle, title, 512)
        rect = w.RECT()
        user32.GetWindowRect(handle, ctypes.byref(rect))
        cloaked = w.DWORD()
        ctypes.windll.dwmapi.DwmGetWindowAttribute(
            w.HWND(handle), 14, ctypes.byref(cloaked), ctypes.sizeof(cloaked))
        found.append({"handle": handle, "process": process.value, "class": name.value,
                      "title": title.value, "cloaked": bool(cloaked.value),
                      "place": [rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top]})
        return True

    user32.EnumWindows(_EnumProc(one), 0)
    return found


def _family(process: int) -> set[int]:
    """The process and the ones it started: a browser's window can belong to one."""
    class Entry(ctypes.Structure):
        _fields_ = [("dwSize", w.DWORD), ("cntUsage", w.DWORD), ("pid", w.DWORD),
                    ("heap", ctypes.c_size_t), ("module", w.DWORD), ("threads", w.DWORD),
                    ("parent", w.DWORD), ("base", w.LONG), ("flags", w.DWORD),
                    ("name", w.WCHAR * 260)]
    kernel32.CreateToolhelp32Snapshot.restype = w.HANDLE
    shot = kernel32.CreateToolhelp32Snapshot(2, 0)
    entry, parents = Entry(dwSize=ctypes.sizeof(Entry)), {}
    more = kernel32.Process32FirstW(w.HANDLE(shot), ctypes.byref(entry))
    while more:
        parents[entry.pid] = entry.parent
        more = kernel32.Process32NextW(w.HANDLE(shot), ctypes.byref(entry))
    kernel32.CloseHandle(w.HANDLE(shot))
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
            if window["process"] in family and title in window["title"] and window["place"][2] > 100:
                return window["handle"]
        time.sleep(0.1)
    raise TimeoutError(f"no window called {title!r}; there are {windows()}")


def has_focus(handle: int) -> bool:
    return user32.GetForegroundWindow() == handle


def activate(handle: int, seconds: float = 10) -> None:
    """Make it the window that gets the keys."""
    user32.SystemParametersInfoW(0x2001, 0, None, 0)  # no waiting time for a change of window
    end = time.monotonic() + seconds
    while not has_focus(handle):
        if time.monotonic() > end:
            raise TimeoutError(f"window {handle} does not come to the front; "
                               f"{user32.GetForegroundWindow()} is there: {windows()}")
        user32.ShowWindow(handle, 9)
        user32.SetForegroundWindow(handle)
        time.sleep(0.3)
        if not has_focus(handle):
            # A process that pressed the last key may change the window.
            press("Alt")
            time.sleep(0.1)


def close(handle: int) -> None:
    user32.PostMessageW(handle, 0x0010, 0, 0)


def picture(handle: int, path: Path) -> None:
    """The window as its own process draws it, as a PNG."""
    rect = w.RECT()
    user32.GetWindowRect(handle, ctypes.byref(rect))
    width, height = rect.right - rect.left, rect.bottom - rect.top
    for function in (gdi32.CreateCompatibleDC, gdi32.CreateDIBSection, gdi32.SelectObject):
        function.restype = ctypes.c_void_p
    context = ctypes.c_void_p(gdi32.CreateCompatibleDC(None))
    header = struct.pack("<IiiHHIIiiII", 40, width, -height, 1, 32, 0, 0, 0, 0, 0, 0)
    bits = ctypes.c_void_p()
    bitmap = ctypes.c_void_p(gdi32.CreateDIBSection(context, header, 0, ctypes.byref(bits), None, 0))
    try:
        if not bits or not gdi32.SelectObject(context, bitmap):
            raise OSError("could not allocate the window image")
        if not user32.PrintWindow(handle, context, 2):
            raise OSError("PrintWindow failed")
        data = ctypes.string_at(bits, width * height * 4)
    finally:
        gdi32.DeleteDC(context)
        gdi32.DeleteObject(bitmap)
    path.write_bytes(png(width, height, data))


def clipboard() -> str:
    """The text on the clipboard, or nothing."""
    user32.GetClipboardData.restype = ctypes.c_void_p
    kernel32.GlobalLock.restype = ctypes.c_void_p
    for _ in range(20):
        if user32.OpenClipboard(None):
            break
        time.sleep(0.05)
    else:
        return ""
    try:
        data = user32.GetClipboardData(13)
        if not data:
            return ""
        text = ctypes.wstring_at(kernel32.GlobalLock(ctypes.c_void_p(data)))
        kernel32.GlobalUnlock(ctypes.c_void_p(data))
        return text
    finally:
        user32.CloseClipboard()
