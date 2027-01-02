#!/usr/bin/env python3
"""Record how pinned Chromium paints the selection inside a text field.

Each case is one focused `<input>` or `<textarea>` whose second to fourth
characters are selected, under rules for `::selection` on the field, on what is
around it, or on neither. The screenshot is recorded as rows of colors, in the
notation of `text-selection-v1`. The text is in the bundled Ahem font at 20px,
so a letter is a square, and the selected space shows the background.

    python3 tools/qualification/capture_text_control_selection_oracle.py \\
        --chrome out/chrome-linux64/chrome

Everything is captured twice and must repeat.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

import capture_text_selection_oracle as selection

FIXTURE = selection.FIXTURE.parent / "text-control-selection-v1"

FIELDS = {
    "input": '<input id="field" value="XX XXX">',
    "textarea": '<textarea id="field">XX XXX</textarea>',
}

RULES = {
    "none": "",
    "both": "#field::selection { background-color: rgb(255,0,0); color: rgb(0,0,255) }",
    "translucent": "#field::selection { background-color: rgba(255,0,0,.5); color: rgb(0,0,255) }",
    "background": "#field::selection { background-color: rgb(0,160,0) }",
    "color": "#field::selection { color: rgb(0,0,255) }",
    "transparent": "#field::selection { background-color: transparent }",
    "empty": "#field::selection { }",
    "around": "#around::selection { background-color: rgb(255,0,0); color: rgb(0,0,255) }",
    "around-and-field": "#around::selection { background-color: rgb(255,0,0); color: rgb(0,0,255) }"
                        " #field::selection { color: rgb(0,160,0) }",
    "everything": "::selection { background-color: rgb(255,0,0); color: rgb(0,0,255) }",
    "own-color": "#field { color: rgb(160,0,160) }"
                 " #field::selection { background-color: rgb(0,160,0) }",
    "current-color": "#field { color: rgb(160,0,160) }"
                     " #field::selection { background-color: currentcolor; color: rgb(0,0,255) }",
    "faded": "#field { opacity: .5 }"
             " #field::selection { background-color: rgb(255,0,0); color: rgb(0,0,255) }",
    "faded-none": "#field { opacity: .5 }",
}

PAGE = """<!DOCTYPE html><meta charset="utf-8"><style>
@font-face { font-family: Ahem; src: url(data:font/ttf;base64,%s) }
body { margin: 0; background: rgb(255,255,255) }
#field { display: block; box-sizing: border-box; margin: 0; border: 0; padding: 10px; width: 200px;
  height: 40px; font: 20px/20px Ahem; color: rgb(0,0,0); background-color: rgb(255,255,0);
  outline: none; border-radius: 0; resize: none; overflow: hidden; }
%s
</style><div id="around">%s</div>"""


def capture(chrome: Path) -> dict:
    ahem = selection.base64.b64encode(selection.AHEM.read_bytes()).decode()
    browser = selection.Browser(chrome)
    try:
        cases = {}
        for field, markup in FIELDS.items():
            for rule, css in RULES.items():
                browser.load(PAGE % (ahem, css, markup))
                browser.evaluate("field.focus(); field.setSelectionRange(1, 4)")
                browser.evaluate(selection.SETTLE, wait=True)
                cases[f"{field}-{rule}"] = {"field": field, "css": css,
                                            "rows": browser.screenshot()}
        return cases
    finally:
        browser.close()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    chrome = parser.parse_args().chrome.resolve()
    first, second = capture(chrome), capture(chrome)
    if first != second:
        print("differs:", [name for name in first if first[name] != second[name]])
        return 1
    system = "macos" if sys.platform == "darwin" else "linux"
    document = {
        "chromium": selection.CHROMIUM_VERSION,
        "chrome_sha256": hashlib.sha256(chrome.read_bytes()).hexdigest(),
        "platform": system,
        "viewport": [selection.WIDTH, selection.HEIGHT],
        "ahem_sha256": hashlib.sha256(selection.AHEM.read_bytes()).hexdigest(),
        "page": PAGE % ("AHEM", "RULES", "FIELD"),
        "cases": first,
    }
    FIXTURE.mkdir(parents=True, exist_ok=True)
    (FIXTURE / f"chromium-{system}.json").write_text(
        json.dumps(document, separators=(",", ":")).replace('},"', '},\n"') + "\n",
        encoding="utf-8", newline="\n")
    print(f"{len(first)} cases, twice the same")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
