"""Pinned Chromium 147 viewport frames cropped to elements, on Linux and Windows.

The select-arrow, textarea-resizer and canvas-decoration-layer captures share
this launcher:

- Linux: headless Chrome-for-Testing 147.0.7727.50 with the flags of the
  offset-metrics capture and the census harness's Chromium environment, in a
  network namespace whose only interface is loopback (checked);
- Windows: the pinned chrome.exe, checked by `windows_chrome.verify_chrome`
  (binary hash and the ClearType pin) and launched with the flags of
  `windows_chrome.WindowsChrome`.

At any scale other than 1 the browser runs at real zoom
(`--force-device-scale-factor`, RFC 0010); CDP fixes only the viewport size.
Every browser gets a new profile folder `run-N` under the profile root given
on the command line, and the folder is kept. Pages are written to
`<profile root>/pages`. A frame is a viewport screenshot, repeated until two
consecutive captures are byte-identical, cropped with Pillow to a box in
device pixels. `run_twice` runs a capture twice with new browsers and fails
unless both runs give the same frames and records.
"""

from __future__ import annotations

import base64
import hashlib
import importlib.util
from io import BytesIO
import json
import math
from pathlib import Path
import platform
import socket
import subprocess
import sys
from typing import Callable
import urllib.request

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
HARNESS = ROOT / "tools/accountability/run_all_pixel_comparisons.py"
CHROMIUM_VERSION = "147.0.7727.50"
COMMON_FLAGS = ("--headless", "--disable-gpu", "--no-sandbox", "--no-first-run",
                "--no-default-browser-check")
LINUX_FLAGS = ("--disable-background-networking", "--disable-component-update")

SETTLE = """
const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
const settle = () => frame().then(frame);
"""


def harness():
    spec = importlib.util.spec_from_file_location("run_all_pixel_comparisons", HARNESS)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def host() -> str:
    return "windows" if platform.system() == "Windows" else "linux"


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def only_loopback() -> None:
    names = [name for _, name in socket.if_nameindex()]
    if names != ["lo"]:
        raise SystemExit(f"run this in a network namespace with only loopback, not {names}")


def windows_build() -> str:
    out = subprocess.run(["cmd", "/c", "ver"], capture_output=True, text=True, check=True).stdout
    return out.strip()


class ProfileRoot:
    """A folder for this capture's pages and its browsers' new profile folders."""

    def __init__(self, root: Path):
        self.root = root.resolve()
        self.root.mkdir(parents=True, exist_ok=True)

    def page(self, name: str, html: str) -> Path:
        path = self.root / "pages" / name
        path.parent.mkdir(exist_ok=True)
        if path.exists():
            if path.read_text(encoding="utf-8") != html:
                raise SystemExit(f"{path} exists with other content")
        else:
            path.write_text(html, encoding="utf-8", newline="\n")
        return path

    def profile(self) -> Path:
        runs = [int(p.name[4:]) for p in self.root.glob("run-*") if p.name[4:].isdigit()]
        path = self.root / f"run-{max(runs, default=0) + 1}"
        path.mkdir(exist_ok=False)
        return path


class Browser:
    """One headless browser with a WIDTHxHEIGHT CSS px viewport at `scale`."""

    def __init__(self, chrome: Path, width: int, height: int, scale: float, profile: Path):
        self.chrome, self.width, self.height, self.scale = chrome, width, height, scale
        self.profile = profile
        self.process = None
        self.client = None
        self.h = harness()

    def __enter__(self) -> "Browser":
        h = self.h
        flags, override = h.device_scale_launch(self.width, self.height, self.scale)
        if host() == "windows":
            sys.path.insert(0, str(Path(__file__).resolve().parent))
            import windows_chrome

            chrome = windows_chrome.verify_chrome(self.chrome)
            self.process = subprocess.Popen(
                [str(chrome), *COMMON_FLAGS, "--remote-debugging-port=0",
                 f"--user-data-dir={self.profile}", *flags, "about:blank"],
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                creationflags=subprocess.CREATE_NEW_PROCESS_GROUP,
            )
        else:
            only_loopback()
            self.process = subprocess.Popen(
                [str(self.chrome), *COMMON_FLAGS, *LINUX_FLAGS, "--remote-debugging-port=0",
                 f"--user-data-dir={self.profile}", *flags, "about:blank"],
                env=h.chrome_environment(str(Path(self.chrome).parent)),
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True,
            )
        port = h._wait_for_devtools_endpoint(str(self.profile), self.process, timeout=30)
        self.client = h._CdpWebSocket(h._page_websocket_url(port, timeout=30))
        self.client.command("Page.enable")
        self.client.command("Emulation.setDeviceMetricsOverride", override)
        version = self.client.command("Browser.getVersion")
        if CHROMIUM_VERSION not in version.get("product", ""):
            raise SystemExit(f"unexpected browser version: {version}")
        return self

    def command(self, method: str, params: dict | None = None) -> dict:
        return self.client.command(method, params or {})

    def evaluate(self, expression: str, await_promise: bool = False):
        result = self.command("Runtime.evaluate", {
            "expression": expression, "awaitPromise": await_promise, "returnByValue": True,
        })
        if "exceptionDetails" in result:
            raise RuntimeError(json.dumps(result["exceptionDetails"])[:800])
        return result.get("result", {}).get("value")

    def load(self, page: Path) -> None:
        url = "file:" + urllib.request.pathname2url(str(page.resolve()))
        self.command("Page.navigate", {"url": url})
        self.evaluate(
            "new Promise(resolve => { const done = () => document.fonts.ready.then(() => "
            "requestAnimationFrame(() => requestAnimationFrame(resolve)));"
            "if (document.readyState === 'complete') done();"
            "else addEventListener('load', done, {once: true}); })",
            await_promise=True,
        )
        metrics = self.evaluate("({width: innerWidth, height: innerHeight, dpr: devicePixelRatio})")
        if metrics != {"width": self.width, "height": self.height, "dpr": self.scale}:
            raise RuntimeError(f"viewport emulation failed: {metrics}")

    def screenshot(self) -> bytes:
        """A PNG of the viewport, once two consecutive captures are byte-identical."""
        previous = None
        for _ in range(8):
            data = base64.b64decode(self.command("Page.captureScreenshot", {
                "format": "png", "fromSurface": True, "captureBeyondViewport": False})["data"])
            if data == previous:
                with Image.open(BytesIO(data)) as image:
                    expected = (int(self.width * self.scale + 0.5), int(self.height * self.scale + 0.5))
                    if image.size != expected:
                        raise RuntimeError(f"screenshot is {image.size}, not {expected}")
                return data
            previous = data
        raise RuntimeError("screenshots did not stabilize")

    def __exit__(self, *_exc) -> None:
        if self.client is not None:
            try:
                self.client.command("Browser.close")
            except Exception:
                pass
            self.h._close_chromium_client(self.client)
        if self.process is not None:
            try:
                self.process.wait(timeout=30)
            except subprocess.TimeoutExpired:
                if host() == "windows":
                    subprocess.run(["taskkill", "/F", "/PID", str(self.process.pid)],
                                   capture_output=True)
                else:
                    self.process.kill()
                self.process.wait(timeout=10)


def device_box(left: float, top: float, right: float, bottom: float, scale: float) -> list[int]:
    """The smallest device-pixel box holding a CSS px box at `scale`."""
    def device(value: float) -> float:
        return round(value * scale, 6)
    return [math.floor(device(left)), math.floor(device(top)),
            math.ceil(device(right)), math.ceil(device(bottom))]


def crop(png: bytes, box: list[int]) -> bytes:
    with Image.open(BytesIO(png)) as image:
        if box[0] < 0 or box[1] < 0 or box[2] > image.width or box[3] > image.height:
            raise RuntimeError(f"crop {box} leaves the {image.size} frame")
        out = BytesIO()
        image.crop(tuple(box)).save(out, format="PNG")
    return out.getvalue()


def pixels_sha256(png: bytes) -> str:
    """SHA-256 of the frame's RGBA pixels, row by row, independent of PNG encoding."""
    with Image.open(BytesIO(png)) as image:
        return sha256(image.convert("RGBA").tobytes())


def run_twice(capture: Callable[[], tuple[dict, object]]) -> tuple[dict, object]:
    """Run `capture()` twice, each run with new browsers; fail unless both runs match."""
    first = capture()
    second = capture()
    if first[0] != second[0]:
        differing = sorted(k for k in first[0] if first[0][k] != second[0].get(k))
        raise RuntimeError(f"the two captures' frames differ: {differing[:20]}")
    if first[1] != second[1]:
        raise RuntimeError("the two captures' records differ")
    return first


def write_fixture(directory: Path, platform_name: str, frames: dict[str, bytes],
                  document: dict) -> None:
    """Write frames to chromium-<platform>/ and the record to chromium-<platform>.json."""
    folder = directory / f"chromium-{platform_name}"
    folder.mkdir(parents=True, exist_ok=True)
    for name, data in frames.items():
        (folder / name).write_bytes(data)
    document = dict(document)
    document["files"] = {name: sha256(data) for name, data in sorted(frames.items())}
    (directory / f"chromium-{platform_name}.json").write_text(
        json.dumps(document, indent=1, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")


def common_arguments(parser, default_output: Path) -> None:
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--profile-root", type=Path, required=True,
                        help="a folder for pages and new browser profiles (run-N); kept")
    parser.add_argument("--output", type=Path, default=default_output,
                        help="the fixture folder")


def environment() -> dict:
    """What the record says about the capturing system."""
    if host() == "windows":
        return {"platform": "windows", "windows_build": windows_build()}
    return {"platform": "linux"}
