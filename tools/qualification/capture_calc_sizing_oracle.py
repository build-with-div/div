"""Record how pinned Chromium 147 reads and uses `calc()` in sizing properties.

Each case sets one of `width`, `height`, `min-width`, `min-height`,
`max-width` or `max-height` to one value, on a target box in one layout
context. Chromium reports:

- `declared`: the inline style's serialization, empty when it dropped the
  declaration;
- `computed`: `getComputedStyle()` of that property;
- the target's and its parent's `getBoundingClientRect()` width and height.

Every case sits at the page origin: far down a long page, the rectangle's
single-precision edges could not hold 1/64 px.

Valid values run in every context. Invalid values run in one context, since
only their acceptance matters. The contexts are stored in the fixture, so
the native test `divui/tests/calc_sizing_oracle.rs` builds the same boxes
from the same declarations.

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
OUTPUT = ROOT / "tests/fidelity/fixtures/calc-sizing-v1/chromium-windows.json"
VIEWPORT = (800, 600)

PROPERTIES = ["width", "height", "min-width", "min-height", "max-width", "max-height"]

# A size on the same axis, so that a minimum or maximum has something to clamp.
BASE = {
    "min-width": ("width", "20px"),
    "min-height": ("height", "20px"),
    "max-width": ("width", "250px"),
    "max-height": ("height", "150px"),
}

SIZED = {"width": "300px", "height": "200px"}
CONTEXTS = {
    "block": {"parent": SIZED, "target": {}},
    "fractional": {"parent": {"width": "123.4px", "height": "77.7px"}, "target": {}},
    "indefinite": {"parent": {"width": "300px"}, "target": {}},
    "absolute": {
        "parent": {**SIZED, "position": "relative", "padding": "7px"},
        "target": {"position": "absolute", "left": "0px", "top": "0px"},
    },
    "fixed": {
        "parent": {},
        "target": {"position": "fixed", "left": "0px", "top": "0px"},
    },
    "shrink": {"parent": {"display": "inline-block"}, "target": {}},
    "flex": {"parent": {**SIZED, "display": "flex"}, "target": {}},
    "grid": {
        "parent": {
            **SIZED,
            "display": "grid",
            "grid-template-columns": "300px",
            "grid-template-rows": "200px",
        },
        "target": {},
    },
    "flex-indefinite": {"parent": {"width": "300px", "display": "flex"}, "target": {}},
    "flex-column": {
        "parent": {"width": "300px", "display": "flex", "flex-direction": "column"},
        "target": {},
    },
    "grid-indefinite": {"parent": {"width": "300px", "display": "grid"}, "target": {}},
    "border-box": {
        "parent": SIZED,
        "target": {"box-sizing": "border-box", "padding": "5px"},
    },
    "table-cell": {
        "parent": {**SIZED, "display": "table"},
        "target": {"display": "table-cell"},
    },
    # A ratio moves a minimum or maximum to the other axis.
    "aspect-block": {"parent": {"width": "300px"}, "target": {"aspect-ratio": "2 / 1"}},
    "aspect-flex": {
        "parent": {"width": "300px", "display": "flex"},
        "target": {"aspect-ratio": "2 / 1"},
    },
    "aspect-flex-column": {
        "parent": {"width": "300px", "display": "flex", "flex-direction": "column"},
        "target": {"aspect-ratio": "2 / 1"},
    },
}

VALID = [
    # Literals, for the paths calc() shares.
    "50%",
    "100px",
    "2em",
    "0px",
    "3.3px",
    # One unit.
    "calc(100px)",
    "calc(50%)",
    "calc(2em)",
    "calc(1px / 3)",
    "calc(1px * 3.3)",
    "calc(1in / 7)",
    "calc(100% / 3)",
    # The dialog user agent rule.
    "calc(100% - 6px - 2em)",
    # Lengths and percentages.
    "calc(50% + 10px)",
    "calc(50% - 10px)",
    "calc(10px + 50%)",
    "calc(33.3333% + 0.5px)",
    "calc(100% / 3 + 1px)",
    "calc((100% - 10px) / 3)",
    "calc(2 * (25% + 3px))",
    "calc(12.5px + 12.5%)",
    "calc(0% + 40px)",
    "calc(40px + 0%)",
    "calc(0px + 25%)",
    # Relative units.
    "calc(1em + 2px)",
    "calc(2rem + 1vw)",
    "calc(10vh + 10vw)",
    "calc(1ch + 1ex)",
    "calc(1lh + 1px)",
    "calc(10% + 1em)",
    # Negative results.
    "calc(-10px)",
    "calc(-10%)",
    "calc(10% - 500px)",
    "calc(100% - 1000px)",
    # Spellings.
    "-webkit-calc(50% - 1px)",
    "CALC(50% + 1px)",
    # Not finite.
    "calc(1px * infinity)",
    "calc(1px * -infinity)",
    "calc(1px * NaN)",
    "calc(1px / 0)",
]

INVALID = [
    "calc(1)",
    "calc(0)",
    "calc(1 + 1px)",
    "calc(1% + 1)",
    "calc(1px * 2px)",
    "calc(1px / 2px)",
    "calc(2 / 1px)",
    "calc(1px+2px)",
    "calc(1px -2px)",
    "calc()",
    "calc(1px 2px)",
    "calc(1deg)",
]

SCRIPT = """
JSON.stringify([...document.querySelectorAll('[data-case]')].map(target => {
  const box = target.getBoundingClientRect();
  const parent = target.parentElement.getBoundingClientRect();
  const property = target.dataset.case;
  return [
    target.style.getPropertyValue(property),
    getComputedStyle(target).getPropertyValue(property),
    box.width, box.height, parent.width, parent.height,
  ];
}))
"""


def cases() -> list[tuple[str, str, str]]:
    result = []
    for context in CONTEXTS:
        for prop in PROPERTIES:
            result.extend((context, prop, value) for value in VALID)
    for prop in PROPERTIES:
        result.extend(("block", prop, value) for value in INVALID)
    return result


def declarations(values: dict[str, str]) -> str:
    return "; ".join(f"{name}: {value}" for name, value in values.items())


def page() -> str:
    blocks = []
    for context, prop, value in cases():
        spec = CONTEXTS[context]
        target = dict(spec["target"])
        if prop in BASE:
            name, base = BASE[prop]
            target[name] = base
        target[prop] = value
        blocks.append(
            f'<div class="case"><div style="{html.escape(declarations(spec["parent"]), quote=True)}">'
            f'<div data-case="{prop}" style="{html.escape(declarations(target), quote=True)}">'
            '<div style="width: 17px; height: 13px"></div></div></div></div>'
        )
    return (
        "<!DOCTYPE html><html><head><style>"
        "body { margin: 0; font-family: Arial; font-size: 16px; }"
        ".case { position: absolute; left: 0; top: 0; width: 800px; height: 400px;"
        " overflow: hidden; }"
        "</style></head><body>" + "".join(blocks) + "</body></html>"
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import windows_chrome

    with tempfile.TemporaryDirectory(prefix="div-calc-sizing-oracle-") as directory:
        page_path = Path(directory) / "calc-sizing.html"
        page_path.write_text(page(), encoding="utf-8")
        with windows_chrome.WindowsChrome(
            args.chrome or windows_chrome.DEFAULT_CHROME, *VIEWPORT, 1.0
        ) as browser:
            browser.load(page_path)
            measured = json.loads(browser.evaluate(SCRIPT))
    rows = [
        [context, prop, value, *values]
        for (context, prop, value), values in zip(cases(), measured, strict=True)
    ]
    header = {
        "chromium": windows_chrome.CHROMIUM_VERSION,
        "platform": "windows",
        "font_family": "Arial",
        "viewport": list(VIEWPORT),
        "base": {prop: list(base) for prop, base in BASE.items()},
        "contexts": CONTEXTS,
        "columns": [
            "context", "property", "value", "declared", "computed",
            "width", "height", "parent_width", "parent_height",
        ],
    }
    text = json.dumps(header, indent=1)[:-2] + ',\n "cases": [\n'
    text += ",\n".join(json.dumps(row, ensure_ascii=False) for row in rows)
    text += "\n ]\n}\n"
    json.loads(text)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(text, encoding="utf-8", newline="\n")
    print(f"{len(rows)} cases")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
