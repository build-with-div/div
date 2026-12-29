#!/usr/bin/env python3
"""Capture how pinned Chromium 147's canvas 2D context parses and serializes CSS text values.

Linux: run it in a network namespace whose only interface is loopback, which
CDP needs (`unshare --user --map-root-user --net`, bring `lo` up), then

    python3 tools/qualification/capture_canvas_css_text_oracle.py

Windows: with the pinned Chrome-for-Testing 147.0.7727.50 build,

    python tools/qualification/capture_canvas_css_text_oracle.py --platform windows \
        --chrome PATH\\chrome.exe --profile-root DIR

It drives the browser headless through CDP at 400x300 and 1x, with no
input, loading only a local file (`oracle_browsers`). The page has a
300x150 `<canvas>` in the document and the root font size of 16 px.

- `spacing`: for `letterSpacing` and `wordSpacing`, each value of
  `spacing_values()` (every number in `NUMBERS` with every unit in `UNITS`,
  each unit upper-cased and capitalised with the numbers `1` and `0.5`,
  and some other strings) is assigned after the property is set to the
  sentinel `3px`, so a rejected value reads back `3px`. The record is the
  value read back and `measureText("Hg Hg").width` with it, in the default
  font `10px sans-serif`.
- `font`: each value of `font_values()` (families with a space, `"`, `'`,
  `\\`, U+0001, a non-ASCII letter and an emoji, unquoted, double-quoted
  and single-quoted, plain and with CSS escapes, and font sizes with many
  decimals) is assigned after `ctx.font` is set to the sentinel
  `13px monospace`. The record is the value read back and
  `measureText("Hg").width`.

Every context is the same one, reset to its defaults (`ctx.reset()`) before
each value. The capture runs twice and the two runs must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import oracle_browsers as ob  # noqa: E402

NAME = "canvas-css-text-v1"
WIDTH, HEIGHT = 400, 300
UNITS = ("px", "em", "rem", "ex", "rex", "ch", "rch", "ic", "ric", "cap", "rcap", "lh", "rlh", "vw",
         "vh", "vmin", "vmax", "cm", "mm", "Q", "in", "pt", "pc")
NUMBERS = ("1", "0.5", "1.23456789", "123456789", "0.000001", "1e-7", "1e21", "-0", "-1.5", "100000",
           "1234567", "0.1234565", "33.3333333")
OTHER_SPACING = ("0", "1", "-0px", "+1px", ".5px", "1.px", "1E2px", "1e+2px", "normal", "NORMAL", "",
                 " 1px", "1px ", "1 px", "calc(1px + 1em)", "calc(1px)", "calc(10% + 1px)", "10%",
                 "inherit", "initial", "unset", "1px 2px", "1Px", "1pX", "1q", "infinity",
                 "calc(infinity * 1px)", "calc(-infinity * 1px)", "calc(NaN * 1px)", "var(--x)",
                 "1x", "1dppx", "1fr", "1deg")


def spacing_values() -> list[str]:
    out = [n + u for u in UNITS for n in NUMBERS]
    for u in UNITS:
        for variant in sorted({u.upper(), u.lower(), u.capitalize()} - {u}):
            out += [n + variant for n in ("1", "0.5")]
    return out + list(OTHER_SPACING)


def css_string(text: str, quote: str) -> str:
    """A CSS string of `text` in `quote`, escaping the quote, backslash and controls."""
    out = []
    for ch in text:
        if ch == quote or ch == "\\":
            out.append("\\" + ch)
        elif ord(ch) < 0x20 or ord(ch) == 0x7F:
            out.append("\\%x " % ord(ch))
        else:
            out.append(ch)
    return quote + "".join(out) + quote


def css_ident_escaped(text: str) -> str:
    """`text` as a sequence of identifiers with every non-name character escaped."""
    out = []
    for ch in text:
        if ch.isalnum() or ch in "-_" or ord(ch) >= 0x80:
            out.append(ch)
        elif ord(ch) < 0x20 or ord(ch) == 0x7F:
            out.append("\\%x " % ord(ch))
        else:
            out.append("\\" + ch)
    return "".join(out)


FAMILIES = ("My Font", 'My"Font', "My'Font", "My\\Font", "My\u0001Font", "Fanté", "Ñandú Sans",
            "Emoji😀Font", "😀", "serif", "Serif", "sans-serif", "monospace", "system-ui", "Times New Roman",
            "  Spaced  Out  ", "initial", "inherit", "default", "123Font", "-dash", "--dashdash")
SIZES = ("13.33333px", "1e-3px", "0.0001px", "12.345678px", "13.3333333333px", "1e3px", "100000px",
         "1.5em", "120%", "larger", "small", "xx-small", "10pt", "1in", "0px", "-1px",
         "calc(10px + 0.333px)", "13.33333px/1.5", "13.33333px/normal", "13.33333px/20.5px", "1E1px",
         "12PX", "1.23456789em", "2rem", "1vw", "1Q", "0.5ch", "1ex")
PREFIXES = ("italic", "bold", "italic bold", "small-caps", "oblique 10deg", "100", "950",
            "condensed", "ultra-expanded", "italic small-caps bold condensed", "normal normal",
            "oblique", "bolder", "450")


def font_values() -> list[str]:
    out = []
    for family in FAMILIES:
        out.append(f"16px {family}")
        out.append(f"16px {css_ident_escaped(family)}")
        out.append(f"16px {css_string(family, chr(34))}")
        out.append(f"16px {css_string(family, chr(39))}")
        out.append(f"16px {css_string(family, chr(34))}, serif")
    for size in SIZES:
        out.append(f"{size} serif")
        out.append(f"{size} {css_string('My Font', chr(34))}")
    for prefix in PREFIXES:
        out.append(f"{prefix} 13.33333px serif")
    out += ["caption", "icon", "menu", "message-box", "small-caption", "status-bar", "16px", "serif",
            "", "16px serif !important", "16px serif;", "16PX SERIF", "16px a, b ,c,d"]
    return out


PAGE = """<!doctype html><meta charset=utf-8><style>
html, body { margin: 0 }
</style><body><canvas id=cv width=300 height=150></canvas><script>
window.spacing = (prop, values) => {
  const ctx = document.getElementById('cv').getContext('2d');
  return values.map(v => { ctx.reset(); ctx[prop] = '3px'; ctx[prop] = v;
    return [ctx[prop], ctx.measureText('Hg Hg').width]; });
};
window.fonts = (values) => {
  const ctx = document.getElementById('cv').getContext('2d');
  return values.map(v => { ctx.reset(); ctx.font = '13px monospace'; ctx.font = v;
    return [ctx.font, ctx.measureText('Hg').width]; });
};
window.defaults = () => { const ctx = document.getElementById('cv').getContext('2d'); ctx.reset();
  return {font: ctx.font, letterSpacing: ctx.letterSpacing, wordSpacing: ctx.wordSpacing,
          root_font_size: getComputedStyle(document.documentElement).fontSize}; };
</script>"""


def measure(browser) -> dict:
    values = spacing_values()
    return {
        "defaults": browser.evaluate("defaults()"),
        "letterSpacing": browser.evaluate(f"spacing('letterSpacing', {json.dumps(values)})"),
        "wordSpacing": browser.evaluate(f"spacing('wordSpacing', {json.dumps(values)})"),
        "font": browser.evaluate(f"fonts({json.dumps(font_values())})"),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ob.add_arguments(parser, NAME, ("linux", "windows"))
    args = parser.parse_args()
    result = ob.run_twice(args, PAGE, WIDTH, HEIGHT, measure)
    data = result["data"]
    values = spacing_values()
    document = {
        **ob.platform_fields(args, result["version"]),
        "method": f"headless CDP at {WIDTH}x{HEIGHT} and 1x, no input, local file only; one 300x150 "
                  "canvas in the document, ctx.reset() before each value",
        "page": PAGE,
        "defaults": data["defaults"],
        "record": "spacing: [read back after setting the sentinel 3px then the value, "
                  "measureText('Hg Hg').width]; font: [read back after setting the sentinel "
                  "13px monospace then the value, measureText('Hg').width]",
        "letter_spacing": [{"set": v, "get": g, "width": w}
                           for v, (g, w) in zip(values, data["letterSpacing"])],
        "word_spacing": [{"set": v, "get": g, "width": w}
                         for v, (g, w) in zip(values, data["wordSpacing"])],
        "font": [{"set": v, "get": g, "width": w} for v, (g, w) in zip(font_values(), data["font"])],
    }
    output = ob.output_path(args, NAME)
    ob.write_fixture(output, document)
    print(f"wrote {output} ({len(values)} spacing values x 2 properties, "
          f"{len(document['font'])} font values)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
