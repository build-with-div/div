#!/usr/bin/env python3
"""Capture widths in `ch`, `ex` and `lh` in pinned Chromium 147 at real scale factors.

For Ahem at two font sizes, with a line height in each unit, the widths of
boxes as `getBoundingClientRect` gives them. On Linux a zero of Ahem is a
little narrower than its em at most sizes above 16 device pixels, so some
widths lie one 64th of a device pixel under the whole number. `crates/divui/tests/font_relative_units.rs`
and `examples/c/font_units.c` expect these widths.

Run it on Linux, where the pinned Chrome has no network (`unshare --user
--map-root-user --net`, then bring `lo` up), and on Windows, where the browser
gets a desktop object of its own, so that nothing appears on the screen. Each
capture runs twice and must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import shutil
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
PLATFORM = "windows" if sys.platform == "win32" else "linux"
FIXTURE = ROOT / f"tests/fidelity/fixtures/font-relative-units-v1/chromium-{PLATFORM}.json"
VIEWPORT = (800, 600)
SCALES = [1, 1.25, 1.5, 2, 3]
SIZES = ["16px", "32px"]
HEIGHTS = ["1.5", "2ch", "2.5ex", "2lh"]
WIDTHS = ["1ch", "2ch", "10ch", "100ch", "1ex", "2.5ex", "100ex", "1lh", "2.5lh", "100lh"]
MEASURE = """new Promise((resolve, reject) => {
  const measure = () => {
    if (!location.href.endsWith("/page.html") || document.readyState !== "complete") return setTimeout(measure, 10);
    document.fonts.ready.then(() => {
      if (!document.fonts.check("16px Units")) reject(new Error("the font did not load"));
      resolve([devicePixelRatio, Array.from(document.querySelectorAll("p"), p => p.getBoundingClientRect().width)]);
    });
  };
  measure();
})"""


class ScaledChrome(offsets.LinuxChrome):
    """The pinned Chrome with `--force-device-scale-factor`."""

    def __init__(self, chrome: Path, scale: float):
        super().__init__(chrome)
        launch = self.harness.device_scale_launch
        self.harness.device_scale_launch = lambda _width, _height, _scale: launch(*VIEWPORT, scale)


def launch(chrome: Path | None, scale: float):
    if PLATFORM == "linux":
        if chrome is None:
            raise SystemExit("name the pinned Linux Chrome with --chrome")
        return ScaledChrome(chrome, scale)
    import windows_chrome

    return windows_chrome.WindowsChrome(chrome or windows_chrome.DEFAULT_CHROME, *VIEWPORT, scale)


def record(chrome: Path | None, scale: float, page: Path) -> list[float]:
    with launch(chrome, scale) as browser:
        browser.client.command("Page.navigate", {"url": page.as_uri()})
        found, widths = browser.evaluate(MEASURE, await_promise=True)
    if found != scale:
        raise RuntimeError(f"the scale is {found}, not {scale}")
    return widths


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    parser.add_argument("--log", type=Path, help=argparse.SUPPRESS)
    args = parser.parse_args()
    if PLATFORM == "windows":
        import capture_native_keys_oracle as native

        if native.desktop_name() != native.DESKTOP:
            return native.run_on_private_desktop(sys.argv[1:], __file__)
        if args.log:
            sys.stdout = sys.stderr = args.log.open("w", encoding="utf-8", buffering=1)
    boxes = "".join(f'<div style="font-size:{size}"><p style="line-height:{height};width:{width}">X</p></div>'
                    for size in SIZES for height in HEIGHTS for width in WIDTHS)
    rows = []
    with tempfile.TemporaryDirectory(prefix="div-font-units-") as name:
        page = Path(name) / "page.html"
        shutil.copyfile(ROOT / "crates/div-text/fonts/Ahem.ttf", page.with_name("units.ttf"))
        page.write_text("<!DOCTYPE html><style>@font-face{font-family:Units;src:url(units.ttf)}"
                        f"body{{font-family:Units;line-height:1.5}}p{{margin:0}}</style>{boxes}", encoding="utf-8")
        for scale in SCALES:
            widths = record(args.chrome, scale, page)
            if widths != record(args.chrome, scale, page):
                raise RuntimeError("two captures differ")
            for size in SIZES:
                for height in HEIGHTS:
                    row, widths = widths[:len(WIDTHS)], widths[len(WIDTHS):]
                    rows.append("  " + json.dumps({"scale": scale, "font_size": size, "line_height": height,
                                                   "widths": row}))
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(
        f'{{\n "chromium": "{offsets.CHROMIUM_VERSION}",\n "platform": "{PLATFORM}",\n'
        f' "widths": {json.dumps(WIDTHS)},\n "rows": [\n' + ",\n".join(rows) + "\n ]\n}\n",
        encoding="utf-8", newline="\n")
    print(f"wrote {len(rows)} rows")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
