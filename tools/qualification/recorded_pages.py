"""Run one script in one page of pinned Chromium 147 and write what it returns.

Shared by `capture_named_colors_oracle.py`, `capture_color_values_oracle.py`,
`capture_transform_origin_oracle.py` and `capture_default_features_oracle.py`.
A page has a 400x300 viewport at 1x. Every capture runs in two browsers with
their own temporary profiles and must return the same twice.

Windows uses the pinned Chrome-for-Testing of `windows_chrome.py`. Linux needs
`--chrome` and a network namespace that has only loopback, as
`capture_offset_metrics_oracle.py`, whose browser launcher it uses, describes.
macOS needs `--chrome` too; `mac_chrome.py` has what else differs there.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fidelity/fixtures"
CHROMIUM_VERSION = "147.0.7727.50"


def parser(description: str) -> argparse.ArgumentParser:
    result = argparse.ArgumentParser(description=description)
    result.add_argument("--platform", choices=["linux", "macos", "windows"], required=True)
    result.add_argument("--chrome", type=Path)
    result.add_argument("--output", type=Path, help="default: the fixture's own file")
    return result


def _browser(args: argparse.Namespace, flags: tuple[str, ...]):
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    if args.platform == "windows":
        import windows_chrome

        chrome = args.chrome or windows_chrome.DEFAULT_CHROME
        return windows_chrome.WindowsChrome(chrome, 400, 300, 1.0, flags)
    import capture_offset_metrics_oracle

    if args.chrome is None:
        raise SystemExit("--chrome is required on Linux and macOS")
    if flags:
        raise SystemExit("extra browser flags are supported on Windows only")
    return capture_offset_metrics_oracle.LinuxChrome(args.chrome)


def run(args: argparse.Namespace, html: str, script: str, flags: tuple[str, ...] = ()):
    """What `script` returns in the page `html`, the same in two browsers."""
    runs = []
    with tempfile.TemporaryDirectory(prefix="div-recorded-page-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(html, encoding="utf-8")
        for _ in range(2):
            with _browser(args, flags) as browser:
                browser.load(page)
                runs.append(json.loads(browser.evaluate(script, await_promise=True)))
    if json.dumps(runs[0]) != json.dumps(runs[1]):
        raise SystemExit("the two captures differ")
    return runs[0]


def write(args: argparse.Namespace, fixture: str, header: dict, key: str, rows: list) -> None:
    """Write `header` and one line for each of `rows` under `key`."""
    header = {"chromium": CHROMIUM_VERSION, "platform": args.platform, **header}
    lines = ",\n".join("  " + json.dumps(row) for row in rows)
    text = json.dumps(header, indent=1)[:-2] + f',\n "{key}": [\n{lines}\n ]\n}}\n'
    json.loads(text)
    output = args.output or FIXTURES / fixture / f"chromium-{args.platform}.json"
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(text, encoding="utf-8", newline="\n")
    print(f"{output.name}: {len(rows)} {key}")
