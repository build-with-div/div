"""Record how pinned Windows Chromium 147 names native keys, for
`div-platform`'s key tests: `KeyboardEvent.key`, `code`, `keyCode`,
`location` and the modifier flags for each virtual key and scan code.

DevTools key input carries `key` and `code` from its caller, so it proves
nothing about them. This script posts `WM_KEYDOWN` and `WM_KEYUP` to the
browser's own window instead, with the keyboard state of the browser's thread
set through its input queue. The browser is headless and runs on a desktop
object of its own (`CreateDesktopW`): no window appears on the screen, the
focus stays where it is, and no real key is pressed.

Run it on Windows; it starts itself again on the private desktop.
"""

from __future__ import annotations

import argparse
import ctypes
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time

if sys.platform != "win32":
    raise SystemExit("this capture needs Windows")
from ctypes import wintypes

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests/fidelity/fixtures/native-keys-v1/chromium-windows.json"
DESKTOP = "div-key-capture"
VIEWPORT = (800, 600)

PAGE = """<!DOCTYPE html><html><body><script>
window.log = [];
for (const type of ['keydown', 'keyup']) {
  window.addEventListener(type, e => {
    log.push({type, key: e.key, code: e.code, keyCode: e.keyCode,
              location: e.location, shift: e.shiftKey, ctrl: e.ctrlKey, alt: e.altKey,
              meta: e.metaKey, repeat: e.repeat});
    e.preventDefault();
  }, true);
}
</script></body></html>
"""

# Virtual keys of a US layout by set 1 scan code; `0xE0..` marks an extended key.
KEYS = [
    (0x1B, 0x01), (0x31, 0x02), (0x32, 0x03), (0x33, 0x04), (0x34, 0x05), (0x35, 0x06),
    (0x36, 0x07), (0x37, 0x08), (0x38, 0x09), (0x39, 0x0A), (0x30, 0x0B), (0xBD, 0x0C),
    (0xBB, 0x0D), (0x08, 0x0E), (0x09, 0x0F),
    (0x51, 0x10), (0x57, 0x11), (0x45, 0x12), (0x52, 0x13), (0x54, 0x14), (0x59, 0x15),
    (0x55, 0x16), (0x49, 0x17), (0x4F, 0x18), (0x50, 0x19), (0xDB, 0x1A), (0xDD, 0x1B),
    (0x0D, 0x1C), (0x11, 0x1D),
    (0x41, 0x1E), (0x53, 0x1F), (0x44, 0x20), (0x46, 0x21), (0x47, 0x22), (0x48, 0x23),
    (0x4A, 0x24), (0x4B, 0x25), (0x4C, 0x26), (0xBA, 0x27), (0xDE, 0x28), (0xC0, 0x29),
    (0x10, 0x2A), (0xDC, 0x2B),
    (0x5A, 0x2C), (0x58, 0x2D), (0x43, 0x2E), (0x56, 0x2F), (0x42, 0x30), (0x4E, 0x31),
    (0x4D, 0x32), (0xBC, 0x33), (0xBE, 0x34), (0xBF, 0x35), (0x10, 0x36), (0x6A, 0x37),
    (0x12, 0x38), (0x20, 0x39), (0x14, 0x3A),
    (0x70, 0x3B), (0x71, 0x3C), (0x72, 0x3D), (0x73, 0x3E), (0x74, 0x3F), (0x75, 0x40),
    (0x76, 0x41), (0x77, 0x42), (0x78, 0x43), (0x79, 0x44), (0x13, 0x45), (0x91, 0x46),
    (0x6D, 0x4A), (0x6B, 0x4E), (0xE2, 0x56), (0x7A, 0x57), (0x7B, 0x58),
    (0x7C, 0x64), (0x7D, 0x65), (0x7E, 0x66), (0x7F, 0x67), (0x80, 0x68), (0x81, 0x69),
    (0x82, 0x6A), (0x83, 0x6B), (0x84, 0x6C), (0x85, 0x6D), (0x86, 0x6E), (0x87, 0x76),
    # Extended keys.
    (0x0D, 0xE01C), (0x11, 0xE01D), (0x6F, 0xE035), (0x2C, 0xE037), (0x12, 0xE038),
    (0x90, 0xE045), (0x24, 0xE047), (0x26, 0xE048), (0x21, 0xE049), (0x25, 0xE04B),
    (0x27, 0xE04D), (0x23, 0xE04F), (0x28, 0xE050), (0x22, 0xE051), (0x2D, 0xE052),
    (0x2E, 0xE053), (0x5B, 0xE05B), (0x5C, 0xE05C), (0x5D, 0xE05D),
    (0xB1, 0xE010), (0xB0, 0xE019), (0xAD, 0xE020), (0xB3, 0xE022), (0xB2, 0xE024),
    (0xAE, 0xE02E), (0xAF, 0xE030),
    (0xAC, 0xE032), (0xAA, 0xE065), (0xAB, 0xE066), (0xA8, 0xE067), (0xA9, 0xE068),
    (0xA7, 0xE069), (0xA6, 0xE06A), (0xB6, 0xE06B), (0xB4, 0xE06C), (0xB5, 0xE06D),
    (0xB7, 0xE021),
]
# The keypad's digits: scan code, key with Num Lock, key without it.
KEYPAD = [
    (0x52, 0x60, 0x2D), (0x4F, 0x61, 0x23), (0x50, 0x62, 0x28), (0x51, 0x63, 0x22),
    (0x4B, 0x64, 0x25), (0x4C, 0x65, 0x0C), (0x4D, 0x66, 0x27), (0x47, 0x67, 0x24),
    (0x48, 0x68, 0x26), (0x49, 0x69, 0x21), (0x53, 0x6E, 0x2E),
]
PRINTABLE = [(vk, scan) for vk, scan in KEYS
             if 0x30 <= vk <= 0x5A or vk == 0x20 or 0xBA <= vk <= 0xC0 or 0xDB <= vk <= 0xE2]
VK_SHIFT, VK_CONTROL, VK_MENU, VK_CAPITAL, VK_NUMLOCK = 0x10, 0x11, 0x12, 0x14, 0x90
LEFT = {VK_SHIFT: 0xA0, VK_CONTROL: 0xA2, VK_MENU: 0xA4}
WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP = 0x100, 0x101, 0x104, 0x105
WM_ACTIVATE, WM_SETFOCUS, WM_NULL = 0x6, 0x7, 0x0

user32 = ctypes.WinDLL("user32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
user32.CreateDesktopW.restype = wintypes.HANDLE
user32.CreateDesktopW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR, ctypes.c_void_p,
                                  wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p]
user32.GetThreadDesktop.restype = wintypes.HANDLE
user32.GetUserObjectInformationW.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p,
                                             wintypes.DWORD, ctypes.c_void_p]
user32.GetKeyboardLayout.restype = wintypes.HANDLE
EnumProc = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)


class StartupInfo(ctypes.Structure):
    _fields_ = [("cb", wintypes.DWORD), ("lpReserved", wintypes.LPWSTR),
                ("lpDesktop", wintypes.LPWSTR), ("lpTitle", wintypes.LPWSTR),
                ("dwX", wintypes.DWORD), ("dwY", wintypes.DWORD), ("dwXSize", wintypes.DWORD),
                ("dwYSize", wintypes.DWORD), ("dwXCountChars", wintypes.DWORD),
                ("dwYCountChars", wintypes.DWORD), ("dwFillAttribute", wintypes.DWORD),
                ("dwFlags", wintypes.DWORD), ("wShowWindow", wintypes.WORD),
                ("cbReserved2", wintypes.WORD), ("lpReserved2", ctypes.c_void_p),
                ("hStdInput", wintypes.HANDLE), ("hStdOutput", wintypes.HANDLE),
                ("hStdError", wintypes.HANDLE)]


class ProcessInformation(ctypes.Structure):
    _fields_ = [("hProcess", wintypes.HANDLE), ("hThread", wintypes.HANDLE),
                ("dwProcessId", wintypes.DWORD), ("dwThreadId", wintypes.DWORD)]


def desktop_name() -> str:
    """The desktop this thread's windows and messages belong to."""
    buffer = ctypes.create_unicode_buffer(256)
    user32.GetUserObjectInformationW(user32.GetThreadDesktop(kernel32.GetCurrentThreadId()), 2,
                                     buffer, ctypes.sizeof(buffer), None)
    return buffer.value


def run_on_private_desktop(arguments: list[str], script: str | Path = __file__) -> int:
    """Run the script again, with the browser it starts, on its own desktop."""
    desktop = user32.CreateDesktopW(DESKTOP, None, None, 0, 0x10000000, None)
    if not desktop:
        raise ctypes.WinError(ctypes.get_last_error())
    log = Path(tempfile.mkdtemp(prefix="div-key-capture-")) / "log.txt"
    startup = StartupInfo(cb=ctypes.sizeof(StartupInfo), lpDesktop="winsta0\\" + DESKTOP)
    process = ProcessInformation()
    command = ctypes.create_unicode_buffer(subprocess.list2cmdline(
        [sys.executable, str(Path(script).resolve()), "--log", str(log), *arguments]))
    if not kernel32.CreateProcessW(None, command, None, None, False, 0x08000000, None, None,
                                   ctypes.byref(startup), ctypes.byref(process)):
        raise ctypes.WinError(ctypes.get_last_error())
    kernel32.WaitForSingleObject(wintypes.HANDLE(process.hProcess), 600_000)
    code = wintypes.DWORD()
    kernel32.GetExitCodeProcess(wintypes.HANDLE(process.hProcess), ctypes.byref(code))
    print(log.read_text(encoding="utf-8") if log.is_file() else f"no log at {log}")
    return code.value


class Keyboard:
    """Posts keys to a browser's window and sets its thread's key state."""

    def __init__(self, browser):
        if desktop_name() != DESKTOP:
            raise SystemExit("refusing to post keys: this is not the private desktop")
        self.browser = browser
        windows: list[int] = []

        def visit(window, _):
            process = wintypes.DWORD()
            user32.GetWindowThreadProcessId(window, ctypes.byref(process))
            name = ctypes.create_unicode_buffer(64)
            user32.GetClassNameW(window, name, 64)
            if process.value == browser.process.pid and name.value == "Chrome_WidgetWin_1":
                windows.append(window)
            return True

        user32.EnumWindows(EnumProc(visit), 0)
        if len(windows) != 1:
            raise SystemExit(f"expected one browser window, found {len(windows)}")
        self.window = windows[0]
        self.thread = user32.GetWindowThreadProcessId(self.window, None)
        self.layout = (user32.GetKeyboardLayout(self.thread) or 0) & 0xFFFFFFFF
        if not user32.AttachThreadInput(kernel32.GetCurrentThreadId(), self.thread, True):
            raise ctypes.WinError(ctypes.get_last_error())

    def state(self, pressed=(), toggled=()) -> None:
        keys = (ctypes.c_ubyte * 256)()
        for key in pressed:
            keys[key] |= 0x80
            keys[LEFT.get(key, key)] |= 0x80
        for key in toggled:
            keys[key] |= 1
        if not user32.SetKeyboardState(keys):
            raise ctypes.WinError(ctypes.get_last_error())

    def post(self, vk: int, scan: int, down: bool, *, alt=False, repeat=False) -> None:
        lparam = 1 | (scan & 0xFF) << 16 | (scan >> 8 == 0xE0) << 24 | alt << 29
        if not down:
            lparam |= 3 << 30
        elif repeat:
            lparam |= 1 << 30
        message = (WM_SYSKEYDOWN if down else WM_SYSKEYUP) if alt else (
            WM_KEYDOWN if down else WM_KEYUP)
        if not user32.PostMessageW(self.window, message, vk, lparam):
            raise ctypes.WinError(ctypes.get_last_error())

    def events(self, count: int) -> list[dict]:
        """The events the page saw, once `count` keyups arrived and settled."""
        deadline = time.monotonic() + 2
        while time.monotonic() < deadline:
            seen = self.browser.evaluate("log.filter(e => e.type === 'keyup').length")
            if seen >= count:
                break
            time.sleep(0.005)
        return self.browser.evaluate("(() => { const out = log; log = []; return out; })()")


def compact(events: list[dict]) -> list[list]:
    """`[type, key, code, keyCode, location, modifiers, repeat]`."""
    return [[e["type"], e["key"], e["code"], e["keyCode"], e["location"],
             "".join(letter for name, letter in
                     (("shift", "S"), ("ctrl", "C"), ("alt", "A"), ("meta", "M")) if e[name]),
             e["repeat"]] for e in events]


def capture(chrome: Path) -> dict:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import windows_chrome

    page = Path(tempfile.mkdtemp(prefix="div-key-page-")) / "keys.html"
    page.write_text(PAGE, encoding="utf-8")
    groups: dict[str, list] = {}
    with windows_chrome.WindowsChrome(chrome, *VIEWPORT, 1.0) as browser:
        browser.load(page)
        browser.client.command("Page.bringToFront")
        keyboard = Keyboard(browser)
        time.sleep(0.3)

        def group(name, keys, *, pressed=(), toggled=(), alt=False, repeat=False):
            browser.evaluate("log = []")
            rows = []
            for vk, scan in keys:
                # The key itself is down while its message is handled.
                own = vk in LEFT or vk in (0x5B, 0x5C)
                keyboard.state((*pressed, vk) if own else pressed, toggled)
                keyboard.post(vk, scan, True, alt=alt)
                if repeat:
                    keyboard.post(vk, scan, True, alt=alt, repeat=True)
                time.sleep(0.03)
                keyboard.state(pressed, toggled)
                keyboard.post(vk, scan, False, alt=alt)
                rows.append({"vk": vk, "scan": scan, "events": compact(keyboard.events(1))})
            keyboard.state()
            groups[name] = rows

        group("plain", KEYS)
        group("shift", PRINTABLE, pressed=(VK_SHIFT,))
        group("caps_lock", PRINTABLE, toggled=(VK_CAPITAL,))
        group("control", [(0x41, 0x1E), (0xBE, 0x34), (0x2D, 0xE052)], pressed=(VK_CONTROL,))
        group("alt", [(0x41, 0x1E), (0xBE, 0x34), (0x2D, 0xE052)], pressed=(VK_MENU,), alt=True)
        group("num_lock_on", [(on, scan) for scan, on, _ in KEYPAD], toggled=(VK_NUMLOCK,))
        group("num_lock_off", [(off, scan) for scan, _, off in KEYPAD])
        group("held", [(0x41, 0x1E), (0x10, 0x2A), (0x2D, 0xE052)], repeat=True)
        layout = f"{keyboard.layout:08x}"
    return {
        "schema": "native-keys-v1",
        "chromium": windows_chrome.CHROMIUM_VERSION,
        "chrome_sha256": windows_chrome.CHROME_SHA256,
        "script_sha256": hashlib.sha256(
            Path(__file__).read_bytes().replace(b"\r\n", b"\n")).hexdigest(),
        "keyboard_layout": layout,
        "event_fields": ["type", "key", "code", "keyCode", "location", "modifiers",
                         "repeat"],
        "groups": groups,
    }


def write(path: Path, data: dict) -> None:
    lines = ["{"]
    lines += [f"  {json.dumps(name)}: {json.dumps(value)}," for name, value in data.items()
              if name != "groups"]
    lines.append('  "groups": {')
    names = list(data["groups"])
    for name in names:
        lines.append(f"    {json.dumps(name)}: [")
        rows = data["groups"][name]
        lines += [f"      {json.dumps(row)}{',' if row is not rows[-1] else ''}" for row in rows]
        lines.append("    ]" + ("," if name != names[-1] else ""))
    lines += ["  }", "}"]
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(("\n".join(lines) + "\n").encode())


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    parser.add_argument("--log", type=Path, help=argparse.SUPPRESS)
    arguments = parser.parse_args()
    if desktop_name() != DESKTOP:
        return run_on_private_desktop(sys.argv[1:])
    with arguments.log.open("w", encoding="utf-8") as log:
        sys.stdout = sys.stderr = log
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        import windows_chrome

        chrome = arguments.chrome or windows_chrome.DEFAULT_CHROME
        first, second = capture(chrome), capture(chrome)
        if first != second:
            print("the two runs differ")
            for name, rows in first["groups"].items():
                for one, two in zip(rows, second["groups"][name]):
                    if one != two:
                        print(name, one, two)
            return 1
        write(arguments.output, first)
        print(f"wrote {arguments.output}: "
              f"{sum(len(rows) for rows in first['groups'].values())} keys, two equal runs")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
