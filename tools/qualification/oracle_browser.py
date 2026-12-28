"""Headless pinned Chromium 147 for the text-control and replaced-element captures.

`capture_text_control_natural_size_oracle.py` and
`capture_replaced_and_textarea_computed_oracle.py` share this launcher:

- Linux: headless Chrome-for-Testing 147.0.7727.50 with the census
  harness's Chromium environment (`run_all_pixel_comparisons.chrome_environment`),
  in a network namespace whose only interface is loopback (checked);
- Windows: the pinned chrome.exe, checked by `windows_chrome.verify_chrome`
  (binary hash and the text raster pin).

At any scale other than 1 the browser runs at real zoom
(`--force-device-scale-factor`, RFC 0010); CDP fixes only the viewport size
(`run_all_pixel_comparisons.device_scale_launch`). Every browser gets a new
profile folder `run-N` under the profile root, which is kept; pages are
written to `<profile root>/pages`. `run_twice` runs a capture twice with new
browsers and fails unless both runs give the same records.
"""

from __future__ import annotations

import base64
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import platform
import socket
import subprocess
import sys
from typing import Callable
import urllib.request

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


def environment() -> dict:
    """What the record says about the recording system."""
    if host() != "windows":
        return {"platform": "linux"}
    out = {"platform": "windows",
           "windows_build": subprocess.run(["cmd", "/c", "ver"], capture_output=True, text=True,
                                           check=True).stdout.strip()}
    if os.environ.get("ImageOS"):
        out["image"] = f"{os.environ['ImageOS']} {os.environ.get('ImageVersion', '')}".strip()
    if os.environ.get("RUNNER_ARCH"):
        out["runner_arch"] = os.environ["RUNNER_ARCH"]
    return out


class ProfileRoot:
    """A folder for a capture's pages and its browsers' new profile folders."""

    def __init__(self, root: Path):
        self.root = root.resolve()
        self.root.mkdir(parents=True, exist_ok=True)

    def page(self, name: str, content: str | bytes) -> Path:
        path = self.root / "pages" / name
        path.parent.mkdir(exist_ok=True)
        data = content.encode("utf-8") if isinstance(content, str) else content
        if path.exists():
            if path.read_bytes() != data:
                raise SystemExit(f"{path} exists with other content")
        else:
            path.write_bytes(data)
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
        flags, override = self.h.device_scale_launch(self.width, self.height, self.scale)
        args = [*COMMON_FLAGS, "--remote-debugging-port=0", f"--user-data-dir={self.profile}",
                *flags, "about:blank"]
        if host() == "windows":
            sys.path.insert(0, str(Path(__file__).resolve().parent))
            import windows_chrome

            chrome = windows_chrome.verify_chrome(self.chrome)
            self.process = subprocess.Popen(
                [str(chrome), *args], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                creationflags=subprocess.CREATE_NEW_PROCESS_GROUP)
        else:
            names = [name for _, name in socket.if_nameindex()]
            if names != ["lo"]:
                raise SystemExit(f"run this in a network namespace with only loopback, not {names}")
            self.process = subprocess.Popen(
                [str(self.chrome), *LINUX_FLAGS, *args],
                env=self.h.chrome_environment(str(Path(self.chrome).parent)),
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
        port = self.h._wait_for_devtools_endpoint(str(self.profile), self.process, timeout=60)
        self.client = self.h._CdpWebSocket(self.h._page_websocket_url(port, timeout=60))
        self.command("Page.enable")
        self.command("Emulation.setDeviceMetricsOverride", override)
        version = self.command("Browser.getVersion")
        if CHROMIUM_VERSION not in version.get("product", ""):
            raise SystemExit(f"unexpected browser version: {version}")
        return self

    def command(self, method: str, params: dict | None = None) -> dict:
        return self.client.command(method, params or {})

    def evaluate(self, expression: str, await_promise: bool = False):
        result = self.command("Runtime.evaluate", {
            "expression": expression, "awaitPromise": await_promise, "returnByValue": True})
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
            "else addEventListener('load', done, {once: true}); })", await_promise=True)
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
                return data
            previous = data
        raise RuntimeError("screenshots did not stabilize")

    def __exit__(self, *_exc) -> None:
        if self.client is not None:
            try:
                self.command("Browser.close")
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


def run_twice(capture: Callable[[], object]) -> object:
    """Run `capture()` twice, each run with new browsers; fail unless both runs match."""
    first = capture()
    if capture() != first:
        raise RuntimeError("the two captures' records differ")
    return first


def dumps(value, indent: str = "") -> str:
    """JSON with one member or item per line, except that a list or an object holding no
    list or object is written on one line."""
    inner = indent + " "
    nested = (lambda items: any(isinstance(v, (list, dict)) for v in items))
    if isinstance(value, dict) and value and nested(value.values()):
        items = [f"{inner}{json.dumps(k, ensure_ascii=False)}: {dumps(v, inner)}"
                 for k, v in value.items()]
        return "{\n" + ",\n".join(items) + "\n" + indent + "}"
    if isinstance(value, list) and nested(value):
        return "[\n" + ",\n".join(inner + dumps(v, inner) for v in value) + "\n" + indent + "]"
    return json.dumps(value, ensure_ascii=False)


def write_json(path: Path, document) -> int:
    path.parent.mkdir(parents=True, exist_ok=True)
    text = dumps(document) + "\n"
    path.write_text(text, encoding="utf-8", newline="\n")
    return len(text.encode("utf-8"))


def round_trip(document):
    """The document as it reads back from its JSON file."""
    return json.loads(dumps(document))


def common_arguments(parser, default_output: Path) -> None:
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--profile-root", type=Path, required=True,
                        help="a folder for pages and new browser profiles (run-N); kept")
    parser.add_argument("--output", type=Path, default=default_output,
                        help="the fixture folder; the compact record is written here")
    parser.add_argument("--full-output", type=Path, required=True,
                        help="a folder outside the tree for the full record")
