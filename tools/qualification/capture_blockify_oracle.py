"""Record how pinned Chromium 147 blockifies boxes (CSS 2.1 §9.7, CSS
Display 3 §2.7).

Each case puts one element of a display in `DISPLAYS` into a context in
`CONTEXTS`: absolutely or fixed positioned, floated, or a flex or grid item.
The element is 50px by 20px with nothing inside, so a box that stays inline
has no size. Chromium records its computed `display` and its border-box
width and height. A `static` context is the control: no blockification.

The native test `divui/tests/blockify_oracle.rs` builds the same cases.

Windows only: it uses the pinned Windows Chrome-for-Testing, at device scale 1.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests/fidelity/fixtures/blockify-v1/chromium-windows.json"
VIEWPORT = (800, 600)
DISPLAYS = [
    "inline", "inline-block", "inline-flex", "inline-grid", "inline-table",
    "table-row-group", "table-row", "table-cell", "table-caption",
    "table-column", "list-item", "flow-root", "block", "contents",
]
CONTEXTS = {
    "static": ("", ""),
    "absolute": ("", "position: absolute"),
    "fixed": ("", "position: fixed"),
    "float": ("", "float: left"),
    "flex-item": ("display: flex", ""),
    "inline-flex-item": ("display: inline-flex", ""),
    "grid-item": ("display: grid", ""),
    "inline-grid-item": ("display: inline-grid", ""),
}
SCRIPT = """
JSON.stringify([...document.querySelectorAll('.probe')].map(probe => {
  const rect = probe.getBoundingClientRect();
  return [getComputedStyle(probe).display, rect.width, rect.height];
}))
"""


def case(display: str, context: str) -> str:
    parent, own = CONTEXTS[context]
    return (
        f'<div style="position: relative; height: 40px; {parent}">'
        f'<span class="probe" style="display: {display}; width: 50px; height: 20px; {own}">'
        '</span></div>'
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import windows_chrome

    cases = [(display, context) for context in CONTEXTS for display in DISPLAYS]
    page = "<!DOCTYPE html><html><body style='margin: 0'>" + "".join(
        case(*pair) for pair in cases) + "</body></html>"
    with tempfile.TemporaryDirectory(prefix="div-blockify-oracle-") as directory:
        page_path = Path(directory) / "blockify.html"
        page_path.write_text(page, encoding="utf-8")
        with windows_chrome.WindowsChrome(
            args.chrome or windows_chrome.DEFAULT_CHROME, *VIEWPORT, 1.0
        ) as browser:
            browser.load(page_path)
            measured = json.loads(browser.evaluate(SCRIPT))
    header = {
        "chromium": windows_chrome.CHROMIUM_VERSION,
        "platform": "windows",
        "contexts": CONTEXTS,
        "columns": ["context", "display", "computed_display", "width", "height"],
    }
    text = json.dumps(header, indent=1)[:-2] + ',\n "cases": [\n'
    text += ",\n".join(
        json.dumps([context, display, *values])
        for (display, context), values in zip(cases, measured, strict=True)
    )
    text += "\n ]\n}\n"
    json.loads(text)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(text, encoding="utf-8", newline="\n")
    print(text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
