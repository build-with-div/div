"""Record how pinned Chromium 147 clamps the modal dialog's `calc()` maximum.

The user agent rule is `max-width: calc(100% - 6px - 2em)`, and the same for
`max-height`. In a viewport narrower than 38px at a 16px font, its result is
negative. Each case loads a frame of one viewport size holding:

- a real `<dialog>` opened with `showModal()`, 100px by 100px;
- a fixed box with the longhands in `DECLARATIONS`, the same size and edges.

The native test `divui/tests/calc_sizing_oracle.rs` builds the fixed box.

Windows only: it uses the pinned Windows Chrome-for-Testing, at device scale 1.
"""

from __future__ import annotations

import argparse
import html
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests/fidelity/fixtures/calc-sizing-v1/dialog-negative-max-chromium-windows.json"
VIEWPORT = (800, 600)
MAXIMUM = "calc(100% - 6px - 2em)"
SIZES = [(20, 20), (30, 45), (37, 37), (38, 38), (39, 39), (45, 30), (100, 60), (300, 200)]
SIDES = ("top", "right", "bottom", "left")
DECLARATIONS = {
    "position": "fixed",
    "left": "0px",
    "top": "0px",
    "font-size": "16px",
    "width": "100px",
    "height": "100px",
    **{f"padding-{side}": "16px" for side in SIDES},
    **{f"border-{side}-style": "solid" for side in SIDES},
    **{f"border-{side}-width": "3px" for side in SIDES},
    "max-width": MAXIMUM,
    "max-height": MAXIMUM,
}
SCRIPT = """
(async () => {
  const frames = [...document.querySelectorAll('iframe')];
  await Promise.all(frames.map(frame => frame.contentDocument?.readyState === 'complete'
    ? null : new Promise(done => frame.addEventListener('load', done, {once: true}))));
  return JSON.stringify(frames.map(frame => {
    const page = frame.contentDocument;
    const dialog = page.querySelector('dialog');
    dialog.showModal();
    const modal = dialog.getBoundingClientRect();
    const plain = page.querySelector('#plain').getBoundingClientRect();
    const style = frame.contentWindow.getComputedStyle(dialog);
    return [frame.contentWindow.innerWidth, frame.contentWindow.innerHeight,
            modal.width, modal.height, plain.width, plain.height,
            style.maxWidth, style.maxHeight];
  }));
})()
"""


def frame(width: int, height: int) -> str:
    style = "; ".join(f"{name}: {value}" for name, value in DECLARATIONS.items())
    source = (
        "<!DOCTYPE html><html><head><style>html, body { margin: 0; font-size: 16px; }</style></head>"
        '<body><dialog style="width: 100px; height: 100px"></dialog>'
        f'<div id="plain" style="{html.escape(style, quote=True)}"></div></body></html>'
    )
    return (
        f'<iframe scrolling="no" style="display: block; border: 0; width: {width}px; height: {height}px"'
        f' srcdoc="{html.escape(source, quote=True)}"></iframe>'
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import windows_chrome

    page = "<!DOCTYPE html><html><body style='margin: 0'>" + "".join(
        frame(width, height) for width, height in SIZES) + "</body></html>"
    with tempfile.TemporaryDirectory(prefix="div-calc-dialog-oracle-") as directory:
        page_path = Path(directory) / "calc-dialog.html"
        page_path.write_text(page, encoding="utf-8")
        with windows_chrome.WindowsChrome(
            args.chrome or windows_chrome.DEFAULT_CHROME, *VIEWPORT, 1.0
        ) as browser:
            browser.load(page_path)
            measured = json.loads(browser.evaluate(SCRIPT, await_promise=True))
    for (width, height), row in zip(SIZES, measured, strict=True):
        if (row[0], row[1]) != (width, height):
            raise SystemExit(f"frame {width}x{height} measured {row[0]}x{row[1]}")
    header = {
        "chromium": windows_chrome.CHROMIUM_VERSION,
        "platform": "windows",
        "declarations": DECLARATIONS,
        "columns": [
            "viewport_width", "viewport_height", "dialog_width", "dialog_height",
            "box_width", "box_height", "dialog_max_width", "dialog_max_height",
        ],
    }
    text = json.dumps(header, indent=1)[:-2] + ',\n "cases": [\n'
    text += ",\n".join(json.dumps(row) for row in measured)
    text += "\n ]\n}\n"
    json.loads(text)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(text, encoding="utf-8", newline="\n")
    print(text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
