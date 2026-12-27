"""One pinned Chromium 147 page at a chosen viewport and device scale, over CDP.

The geometry captures of list D (fragmented transform quads, scroll extents,
ResizeObserver content boxes, snap geometry, scrollIntoView and accessibility
scroll offsets) share this launcher:

- Linux: headless Chrome-for-Testing 147.0.7727.50, launched as the
  offset-metrics capture launches it, in a network namespace whose only
  interface is loopback (the capture checks);
- Windows: `windows_chrome.WindowsChrome`, which checks the pinned binary.

At any scale other than 1 the browser runs at real zoom
(`--force-device-scale-factor`, RFC 0010); CDP fixes only the viewport size.
`run_twice` runs a capture twice, each with its own browser, and fails unless
both runs match. `write_fixture` writes the JSON the way the other captures
do.
"""

from __future__ import annotations

import hashlib
import importlib.util
import json
import os
from pathlib import Path
import platform
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
from typing import Callable
import urllib.request

ROOT = Path(__file__).resolve().parents[2]
HARNESS = ROOT / "tools/accountability/run_all_pixel_comparisons.py"
CHROMIUM_VERSION = "147.0.7727.50"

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


def sha256(path: Path) -> str:
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def only_loopback() -> None:
    names = [name for _, name in socket.if_nameindex()]
    if names != ["lo"]:
        raise SystemExit(f"run this in a network namespace with only loopback, not {names}")


class Browser:
    """One headless browser with a WIDTHxHEIGHT viewport at `scale`."""

    def __init__(self, chrome: Path, width: int, height: int, scale: float):
        self.chrome, self.width, self.height, self.scale = chrome, width, height, scale
        self.windows = None
        self.process = None
        self.client = None
        self.profile = None

    def __enter__(self) -> "Browser":
        if host() == "windows":
            sys.path.insert(0, str(Path(__file__).resolve().parent))
            import windows_chrome

            self.windows = windows_chrome.WindowsChrome(
                self.chrome, self.width, self.height, self.scale).__enter__()
            self.client = self.windows.client
            return self
        only_loopback()
        h = harness()
        self._h = h
        self.profile = tempfile.mkdtemp(prefix="div-scaled-capture-")
        flags, override = h.device_scale_launch(self.width, self.height, self.scale)
        self.process = subprocess.Popen(
            [str(self.chrome), "--headless", "--disable-gpu", "--no-sandbox", "--no-first-run",
             "--no-default-browser-check", "--disable-background-networking",
             "--disable-component-update", "--remote-debugging-port=0",
             f"--user-data-dir={self.profile}", *flags, "about:blank"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True,
        )
        port = h._wait_for_devtools_endpoint(self.profile, self.process, timeout=30)
        self.client = h._CdpWebSocket(h._page_websocket_url(port, timeout=30))
        self.client.command("Page.enable")
        self.client.command("Emulation.setDeviceMetricsOverride", override)
        version = self.client.command("Browser.getVersion")
        if CHROMIUM_VERSION not in version.get("product", ""):
            raise SystemExit(f"unexpected browser version: {version}")
        return self

    def command(self, method: str, params: dict | None = None) -> dict:
        return self.client.command(method, params or {})

    def load(self, page: Path) -> None:
        if self.windows is not None:
            self.windows.load(page)
            return
        url = "file:" + urllib.request.pathname2url(str(page.resolve()))
        self.command("Page.navigate", {"url": url})
        self.evaluate(
            "new Promise(resolve => { const done = () => requestAnimationFrame(() => "
            "requestAnimationFrame(resolve));"
            "if (document.readyState === 'complete') done();"
            "else addEventListener('load', done, {once: true}); })")
        metrics = self.evaluate("({width: innerWidth, height: innerHeight, dpr: devicePixelRatio})")
        if metrics != {"width": self.width, "height": self.height, "dpr": self.scale}:
            raise RuntimeError(f"viewport emulation failed: {metrics}")

    def evaluate(self, expression: str, await_promise: bool = True):
        result = self.command("Runtime.evaluate", {
            "expression": expression, "awaitPromise": await_promise, "returnByValue": True,
        })
        if "exceptionDetails" in result:
            raise RuntimeError(json.dumps(result["exceptionDetails"])[:800])
        return result.get("result", {}).get("value")

    def __exit__(self, *exc) -> None:
        if self.windows is not None:
            self.windows.__exit__(*exc)
            return
        if self.client is not None:
            self._h._close_chromium_client(self.client)
        if self.process is not None:
            try:
                os.killpg(self.process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            self.process.wait(timeout=10)
        if self.profile is not None:
            shutil.rmtree(self.profile, ignore_errors=True)


def run_twice(capture: Callable[[Path], object]):
    """Run `capture(directory)` twice, each run with fresh browsers; fail unless they match."""
    runs = []
    for _ in range(2):
        with tempfile.TemporaryDirectory(prefix="div-scaled-capture-pages-") as directory:
            runs.append(capture(Path(directory)))
    if runs[0] != runs[1]:
        raise RuntimeError("the two captures differ")
    return runs[0]


def write_fixture(output: Path, document: dict) -> None:
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                      encoding="utf-8", newline="\n")
