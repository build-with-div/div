"""Browsers for black-box Chromium 147 captures on Linux and Windows.

`LinuxBrowser` is headless Linux Chrome-for-Testing 147.0.7727.50 over CDP
at a chosen viewport and 1x, started as
`capture_offset_metrics_oracle.LinuxChrome` starts it; run it in a network
namespace whose only interface is loopback (`unshare --user
--map-root-user --net`, then bring `lo` up). `WindowsBrowser` is the pinned
Windows build, started as `windows_chrome.WindowsChrome` starts it but in a
new profile folder that is kept. With `forced_scale` it starts Chrome with
`--force-device-scale-factor` at every scale, 1 included, and the CDP
override fixes only the viewport size.

`capture_twice` runs a capture in two fresh browsers and fails unless both
return the same value. `pixels` reads RGB samples out of a PNG screenshot.
"""

from __future__ import annotations

import base64
import importlib.util
import io
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
from typing import Callable
import urllib.request

sys.path.insert(0, str(Path(__file__).resolve().parent))
import windows_chrome  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
HARNESS = ROOT / "tools/accountability/run_all_pixel_comparisons.py"
CHROMIUM_VERSION = "147.0.7727.50"
LINUX_CHROME = Path.home() / "openui-oracle/chrome/linux-147.0.7727.50/chrome-linux64/chrome"
LINUX_FLAGS = ("--disable-background-networking", "--disable-component-update")
WINDOWS_FLAGS = ("--disable-background-networking", "--disable-component-update", "--disable-sync",
                 "--metrics-recording-only", "--disable-default-apps")
LOAD = ("new Promise(resolve => { const done = () => document.fonts.ready.then(() => "
        "requestAnimationFrame(() => requestAnimationFrame(resolve)));"
        "if (document.readyState === 'complete') done();"
        "else addEventListener('load', done, {once: true}); })")


def _harness():
    spec = importlib.util.spec_from_file_location("run_all_pixel_comparisons", HARNESS)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class _Common:
    width: int
    height: int
    scale: float
    client: object

    def load(self, html: Path) -> None:
        url = "file:" + urllib.request.pathname2url(str(html.resolve()))
        self.client.command("Page.navigate", {"url": url})
        self.evaluate(LOAD, await_promise=True)
        metrics = self.evaluate("({width: innerWidth, height: innerHeight, dpr: devicePixelRatio})")
        if metrics != {"width": self.width, "height": self.height, "dpr": self.scale}:
            raise RuntimeError(f"viewport emulation failed: {metrics}")

    def evaluate(self, expression: str, await_promise: bool = False):
        result = self.client.command("Runtime.evaluate", {
            "expression": expression, "awaitPromise": await_promise, "returnByValue": True,
        })
        if "exceptionDetails" in result:
            raise RuntimeError(json.dumps(result["exceptionDetails"])[:800])
        return result.get("result", {}).get("value")

    def screenshot(self) -> bytes:
        """A stable PNG of the viewport (two identical captures in a row)."""
        previous = None
        for _ in range(8):
            data = base64.b64decode(self.client.command(
                "Page.captureScreenshot", {"format": "png", "fromSurface": True})["data"])
            if data == previous:
                return data
            previous = data
        raise RuntimeError("screenshots did not stabilize")

    def platform_fonts(self, selector: str) -> list:
        self.client.command("DOM.enable")
        self.client.command("CSS.enable")
        root = self.client.command("DOM.getDocument", {"depth": 0})["root"]["nodeId"]
        node = self.client.command("DOM.querySelector", {"nodeId": root, "selector": selector})["nodeId"]
        return self.client.command("CSS.getPlatformFontsForNode", {"nodeId": node})["fonts"]


class LinuxBrowser(_Common):
    """Headless Linux Chrome at a fixed viewport and 1x (CDP viewport, as the Linux oracles)."""

    def __init__(self, chrome: Path, width: int, height: int):
        self.harness = _harness()
        self.chrome = chrome
        self.width, self.height, self.scale = width, height, 1
        self.profile = tempfile.mkdtemp(prefix="div-list-d-oracle-")
        self.process = None
        self.client = None

    def __enter__(self) -> "LinuxBrowser":
        h = self.harness
        flags, override = h.device_scale_launch(self.width, self.height, 1.0)
        self.process = subprocess.Popen(
            [str(self.chrome), "--headless", "--disable-gpu", "--no-sandbox", "--no-first-run",
             "--no-default-browser-check", *LINUX_FLAGS, "--remote-debugging-port=0",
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
        self.version = version
        return self

    def __exit__(self, *_exc) -> None:
        if self.client is not None:
            self.harness._close_chromium_client(self.client)
        if self.process is not None:
            try:
                os.killpg(self.process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            self.process.wait(timeout=10)
        shutil.rmtree(self.profile, ignore_errors=True)


class WindowsBrowser(_Common, windows_chrome.WindowsChrome):
    """The pinned Windows browser in a given new profile folder, which is kept."""

    def __init__(self, chrome: Path, profile: Path, width: int, height: int, scale: float = 1.0,
                 forced_scale: bool = False):
        self._harness = windows_chrome._harness()
        self.chrome = windows_chrome.verify_chrome(chrome)
        self.width, self.height, self.scale = width, height, scale
        self.forced_scale = forced_scale
        self.extra_args = WINDOWS_FLAGS
        self.process = None
        self.client = None
        profile.mkdir(parents=True, exist_ok=False)
        self.profile = str(profile)

    def __enter__(self) -> "WindowsBrowser":
        if not self.forced_scale:
            windows_chrome.WindowsChrome.__enter__(self)
        else:
            flags = [f"--force-device-scale-factor={float(self.scale):g}",
                     f"--window-size={max(self.width, 500) + 16},{max(self.height, 300) + 160}"]
            override = {"width": self.width, "height": self.height, "deviceScaleFactor": 0,
                        "mobile": False, "screenWidth": self.width, "screenHeight": self.height}
            self.process = subprocess.Popen(
                [str(self.chrome), "--headless", "--disable-gpu", "--no-sandbox", "--no-first-run",
                 "--no-default-browser-check", "--remote-debugging-port=0",
                 f"--user-data-dir={self.profile}", *flags, *self.extra_args, "about:blank"],
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                creationflags=subprocess.CREATE_NEW_PROCESS_GROUP,
            )
            h = self._harness
            port = h._wait_for_devtools_endpoint(self.profile, self.process, timeout=30)
            self.client = h._CdpWebSocket(h._page_websocket_url(port, timeout=30))
            self.client.command("Page.enable")
            self.client.command("Emulation.setDeviceMetricsOverride", override)
            version = self.client.command("Browser.getVersion")
            if CHROMIUM_VERSION not in version.get("product", ""):
                raise SystemExit(f"unexpected browser version: {version}")
        self.version = self.client.command("Browser.getVersion")
        return self

    def __exit__(self, *_exc) -> None:
        if self.client is not None:
            try:
                self.client.command("Browser.close")
            except Exception:
                pass
            self._harness._close_chromium_client(self.client)
        if self.process is not None:
            try:
                self.process.wait(timeout=30)
            except subprocess.TimeoutExpired:
                subprocess.run(["taskkill", "/F", "/PID", str(self.process.pid)], capture_output=True)
                self.process.wait(timeout=10)


def windows_build() -> str:
    out = subprocess.run(["cmd", "/c", "ver"], capture_output=True, text=True, check=True).stdout
    return out.strip()


def next_profiles(root: Path, count: int = 2) -> list[Path]:
    """`count` unused run-N folders under `root`, numbered after the last one there."""
    root.mkdir(parents=True, exist_ok=True)
    runs = sorted(int(p.name[4:]) for p in root.glob("run-*") if p.name[4:].isdigit())
    start = (runs[-1] if runs else 0) + 1
    return [root / f"run-{start + i}" for i in range(count)]


def write_page(directory: Path, name: str, html: str) -> Path:
    path = directory / name
    if path.exists() and path.read_text(encoding="utf-8") != html:
        raise SystemExit(f"{path} exists with other content")
    path.write_text(html, encoding="utf-8", newline="\n")
    return path


def capture_twice(run: Callable[[int], object]):
    """Run `run(0)` and `run(1)`, each in its own browser; both must match."""
    first = run(0)
    second = run(1)
    if first != second:
        raise RuntimeError("the two captures differ")
    return first


def pixels(png: bytes, points: list[tuple[int, int]]) -> list[str]:
    """The RGB hex of each (x, y) device pixel in the PNG."""
    from PIL import Image

    image = Image.open(io.BytesIO(png)).convert("RGB")
    return ["%02x%02x%02x" % image.getpixel((x, y)) for x, y in points]


def write_fixture(path: Path, document: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                    encoding="utf-8", newline="\n")


def add_arguments(parser, fixture_name: str, platforms: tuple[str, ...] = ("linux",)) -> None:
    """--platform, --chrome, --profile-root (Windows) and --output."""
    parser.add_argument("--platform", choices=platforms, default=platforms[0])
    parser.add_argument("--chrome", type=Path,
                        help="the pinned Chrome; on Windows chrome.exe of the pinned build")
    parser.add_argument("--profile-root", type=Path,
                        help="Windows: a folder for new browser profiles; each run makes run-N in it")
    parser.add_argument("--output", type=Path,
                        help=f"default tests/fidelity/fixtures/{fixture_name}/chromium-<platform>.json")


def output_path(args, fixture_name: str) -> Path:
    if args.output is not None:
        return args.output
    return ROOT / f"tests/fidelity/fixtures/{fixture_name}/chromium-{args.platform}.json"


def run_twice(args, html: str, width: int, height: int, measure: Callable, **windows_options):
    """Load `html` in two fresh browsers; return {version, data: measure(browser)}, which must match.

    On Windows the page is written to `--profile-root` and each browser gets a
    new run-N profile folder there, which is kept.
    """
    if args.platform == "linux":
        chrome = args.chrome or LINUX_CHROME
        with tempfile.TemporaryDirectory(prefix="div-list-d-page-") as directory:
            page = write_page(Path(directory), "page.html", html)

            def run(_index: int):
                with LinuxBrowser(chrome, width, height) as browser:
                    browser.load(page)
                    return {"version": browser.version, "data": measure(browser)}

            return capture_twice(run)
    if args.profile_root is None:
        raise SystemExit("--profile-root is required on Windows")
    chrome = args.chrome or windows_chrome.DEFAULT_CHROME
    root = args.profile_root.resolve()
    root.mkdir(parents=True, exist_ok=True)
    name = "page-%s.html" % hashlib_sha(html)[:12]
    page = write_page(root, name, html)
    profiles = next_profiles(root)

    def run(index: int):
        with WindowsBrowser(chrome, profiles[index], width, height, **windows_options) as browser:
            browser.load(page)
            return {"version": browser.version, "data": measure(browser)}

    return capture_twice(run)


def hashlib_sha(text: str) -> str:
    import hashlib

    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def platform_fields(args, browser_version: dict) -> dict:
    """The fixture's platform fields: platform, user agent and, on Windows, the build."""
    fields = {"chromium": CHROMIUM_VERSION, "platform": args.platform,
              "user_agent": browser_version.get("userAgent")}
    if args.platform == "windows":
        fields["windows_build"] = windows_build()
    return fields
