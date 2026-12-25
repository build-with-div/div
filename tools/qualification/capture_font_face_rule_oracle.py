"""Capture what pinned Chromium 147 does with `@font-face` rules on Linux.

Every sheet in `tests/fidelity/fixtures/font-face-rule-v1/sheets` is loaded
from its file, so that `url()` resolves against the sheet, together with a rule
for the family `F` (DejaVu Sans Mono), which stands for the fallback. The fonts
are the repository's own, and each has its own letter width, so the width of a
letter tells which face drew it. No installed font takes part.

The record holds each `@font-face` rule as Chromium serializes it, the faces of
`document.fonts` after loading, and the width and height of every probe.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/font-face-rule-v1"
FALLBACK = ROOT / "crates/div-text/fonts/DejaVuSansMono.ttf"

# The probes: [font weight, font style, text], at 100px in `T, F`.
PROBES = [
    [400, "normal", "a"], [400, "normal", "b"], [400, "normal", "c"], [400, "normal", "1"],
    [400, "normal", "\u00e9"], [400, "normal", "ab\u00e9"], [700, "normal", "a"],
    [900, "normal", "a"], [400, "italic", "a"], [700, "italic", "a"],
]
# Families other than `T` that a sheet declares.
FAMILIES = {"family_two_words": "Two Words", "family_generic": "'serif'"}

PAGE = """<!DOCTYPE html><html><head>
<style>@font-face {{ font-family: F; src: url("{fallback}"); }}</style>
<link rel="stylesheet" href="{sheet}">
<style>span {{ font-size: 100px; white-space: pre; display: inline-block; }}</style>
</head><body><script>
"use strict";
async function read(probes, family) {{
  const spans = probes.map(([weight, style, text]) => {{
    const span = document.createElement("span");
    span.style.cssText = `font-family: ${{family}}, F; font-weight: ${{weight}}; font-style: ${{style}}`;
    span.textContent = text;
    document.body.appendChild(span);
    return span;
  }});
  document.body.offsetWidth;
  await document.fonts.ready;
  // A `file:` sheet is another origin to scripts, so read the faces only.
  const faces = [...document.fonts].map(face => [face.family, face.style, face.weight,
    face.stretch, face.unicodeRange, face.featureSettings, face.variationSettings ?? null,
    face.display, face.ascentOverride, face.descentOverride, face.lineGapOverride,
    face.sizeAdjust ?? null, face.status]);
  const probed = spans.map(span => {{
    const box = span.getBoundingClientRect();
    return [box.width, box.height];
  }});
  return {{faces: faces.filter(face => face[0] !== "F"), probes: probed}};
}}
</script></body></html>"""

SERIALIZE = """(text) => {
  const style = document.createElement("style");
  style.textContent = text;
  document.head.appendChild(style);
  const list = [];
  const walk = rules => { for (const rule of rules) {
    if (rule instanceof CSSFontFaceRule) list.push(rule.cssText);
    else if (rule.cssRules) walk(rule.cssRules);
  } };
  walk(style.sheet.cssRules);
  style.remove();
  return list;
}"""


def capture(chrome: Path, directory: Path) -> dict:
    out = {}
    with offsets.LinuxChrome(chrome) as browser:
        for sheet in sorted((FIXTURE / "sheets").glob("*.css")):
            name = sheet.stem
            page = directory / f"{name}.html"
            page.write_text(PAGE.format(fallback=FALLBACK.as_uri(), sheet=sheet.as_uri()),
                            encoding="utf-8")
            browser.load(page)
            family = FAMILIES.get(name, "T")
            record = browser.evaluate(
                f"read({json.dumps(PROBES)}, {json.dumps(family)})", await_promise=True)
            text = sheet.read_text(encoding="utf-8")
            record["rules"] = browser.evaluate(f"({SERIALIZE})({json.dumps(text)})")
            out[name] = record
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE / "chromium-linux.json")
    args = parser.parse_args()
    for variable in ("DISPLAY", "WAYLAND_DISPLAY"):
        os.environ.pop(variable, None)
    with tempfile.TemporaryDirectory(prefix="div-font-face-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        differing = [name for name in first if first[name] != second[name]]
        raise RuntimeError(f"the two captures differ: {differing}")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless, sheets and fonts from file: URLs, no network",
        "face": ["family", "style", "weight", "stretch", "unicodeRange", "featureSettings",
                 "variationSettings", "display", "ascentOverride", "descentOverride",
                 "lineGapOverride", "sizeAdjust", "status"],
        "probes": PROBES,
        "families": FAMILIES,
        "sheets": first,
    }
    lines = json.dumps(document, indent=1, ensure_ascii=True)
    args.output.write_text(lines + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
