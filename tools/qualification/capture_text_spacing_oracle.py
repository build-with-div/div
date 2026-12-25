"""Capture where pinned Chromium 147 adds letter and word spacing on Linux.

Every probe is a span in DejaVu Sans at 100px, measured without spacing, with
`letter-spacing: 10px` and with `word-spacing: 10px`. What spacing adds doesn't
depend on the font that draws a character, so characters DejaVu Sans lacks can
be probed too: the record keeps the added widths next to the plain one.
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
FIXTURE = ROOT / "tests/fidelity/fixtures/text-spacing-v1/chromium-linux.json"
FONT = ROOT / "crates/div-text/fonts/DejaVuSans.ttf"

# Three letters of scripts that join, and of some that do not.
SCRIPTS = {
    "latin": "abc", "greek": "αβγ", "hebrew": "אבג", "arabic": "بتث",
    "syriac": "ܒܓܕ", "thaana": "ހށނ", "nko": "ߊߋߌ", "mandaic": "ࡀࡁࡂ",
    "samaritan": "ࠀࠁࠂ", "mongolian": "ᠠᠡᠢ", "phags_pa": "ꡀꡁꡂ",
    "adlam": "\U0001E900\U0001E901\U0001E902", "rohingya": "\U00010D00\U00010D01\U00010D02",
    "manichaean": "\U00010AC0\U00010AC1\U00010AC2", "psalter": "\U00010B80\U00010B81\U00010B82",
    "sogdian": "\U00010F30\U00010F31\U00010F32", "chorasmian": "\U00010FB0\U00010FB1\U00010FB2",
    "devanagari": "कखग", "bengali": "কখগ", "tibetan": "ཀཁག", "thai": "กขค", "han": "一二三",
    "hangul": "가나다",
}
SEPARATORS = {
    "space": " ", "nbsp": "\u00a0", "tab": "\t", "newline": "\n", "ethiopic": "\u1361",
    "ogham": "\u1680", "en_space": "\u2002", "em_space": "\u2003", "thin_space": "\u2009",
    "zero_width_space": "\u200b", "narrow_nbsp": "\u202f", "math_space": "\u205f",
    "word_joiner": "\u2060", "ideographic": "\u3000", "aegean_line": "\U00010100",
    "aegean_dot": "\U00010101", "ugaritic": "\U0001039F", "phoenician": "\U0001091F",
    "tibetan_tsek": "\u0f0b",
}
CLUSTERS = {
    "acute": "e\u0301x", "two_marks": "a\u0301\u0323x", "zwj": "a\u200db", "zwnj": "a\u200cb",
    "soft_hyphen": "a\u00adb", "variation": "a\ufe0fb", "word_joiner": "a\u2060b",
    "conjunct": "क्षa", "hebrew_point": "שָx", "ffi": "ffi", "lrm": "a\u200eb", "one": "a",
    "surrogate": "\U0001D400\U0001D401", "leading_mark": "\u0301a",
    "emoji_zwj": "\U0001F469\u200d\U0001F4BBx", "flag": "\U0001F1E9\U0001F1EAx",
    "keycap": "1\ufe0f\u20e3x", "skin_tone": "\U0001F44D\U0001F3FDx", "jamo": "\u1100\u1161\u11a8x",
    "spacing_mark": "\u0915\u093fx", "arabic_mark_in_latin": "a\u064ex",
}
MIXED = {
    "arabic_space_latin": "بت ab", "latin_space_arabic": "ab بت", "arabic_digits": "بت12",
    "digits_arabic": "12بت", "arabic_arabic_digits": "بت١٢", "arabic_parens": "(بت)",
    "arabic_stop": "بت.", "stop_arabic": ".بت", "arabic_spaces": "بت بت", "tatweel": "بـت",
    "tatweel_only": "ــ", "arabic_marks": "بَتِ", "arabic_hebrew": "בגبت", "hebrew_arabic_space": "בג بت",
    "arabic_comma": "بت، بت", "space_only": "  ", "nbsp_pair": "a\u00a0\u00a0b", "digits_only": "12",
    "paired": "ab (بت) cd", "paired_reverse": "بت (ab) تب", "unpaired": "ab بت) cd",
    "nested": "بت [a(b)c] ت", "comma_only": "\u060c", "latin_comma": "a\u060cb",
    "latin_tatweel": "a\u0640b",
    "latin_comma_space": "a\u060c 1b", "comma_latin": "\u060ca", "comma_hebrew": "א\u060c ב",
    "leading_digits_two": "12 34 بت", "three": "ab بت אב 12 cd",
}
PROBES = {f"{group}/{name}": text for group, table in (
    ("script", SCRIPTS), ("cluster", CLUSTERS), ("mixed", MIXED)) for name, text in table.items()}
PROBES.update({f"separator/{name}": f"a{text}b" for name, text in SEPARATORS.items()})
PROBES.update({f"separator_first/{name}": f"{text}b" for name, text in SEPARATORS.items()})

# Ligatures that the author asks for stay joined under letter spacing. A record
# is the plain width and the widths with `letter-spacing: 10px`: as it is, with
# `font-variant-ligatures: common-ligatures` and with `"liga" 1`.
LIGATURES = {"ffi": "ffi", "fi": "fi", "office": "office", "alef": "لا"}

PAGE = """<!DOCTYPE html><html><head><style>
@font-face {{ font-family: S; src: url("{font}"); }}
span {{ font: 100px S; white-space: pre; display: inline-block; }}
</style></head><body><script>
"use strict";
async function measure(probes) {{
  await document.fonts.load("100px S");
  const out = {{}};
  for (const [name, text] of Object.entries(probes)) {{
    for (const direction of ["ltr", "rtl"]) {{
      const widths = ["", "letter-spacing: 10px", "word-spacing: 10px"].map(style => {{
        const span = document.createElement("span");
        span.style.cssText = style;
        span.dir = direction;
        span.textContent = text;
        document.body.appendChild(span);
        const width = span.getBoundingClientRect().width;
        span.remove();
        return width;
      }});
      out[`${{name}}/${{direction}}`] =
        [text, widths[0], widths[1] - widths[0], widths[2] - widths[0]];
    }}
  }}
  return out;
}}
function ligatures(probes) {{
  const out = {{}};
  for (const [name, text] of Object.entries(probes)) {{
    out[name] = ["", "letter-spacing: 10px",
      "letter-spacing: 10px; font-variant-ligatures: common-ligatures",
      "letter-spacing: 10px; font-feature-settings: 'liga' 1"].map(style => {{
      const span = document.createElement("span");
      span.style.cssText = style;
      span.textContent = text;
      document.body.appendChild(span);
      const width = span.getBoundingClientRect().width;
      span.remove();
      return width;
    }});
    out[name].unshift(text);
  }}
  return out;
}}
</script></body></html>"""


def capture(chrome: Path, directory: Path) -> dict:
    page = directory / "text-spacing.html"
    page.write_text(PAGE.format(font=FONT.as_uri()), encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(page)
        probes = browser.evaluate(f"measure({json.dumps(PROBES)})", await_promise=True)
        ligatures = browser.evaluate(f"ligatures({json.dumps(LIGATURES)})")
        return {"probes": probes, "ligatures": ligatures}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    for variable in ("DISPLAY", "WAYLAND_DISPLAY"):
        os.environ.pop(variable, None)
    with tempfile.TemporaryDirectory(prefix="div-text-spacing-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        differing = [
            name for group in first for name in first[group]
            if first[group][name] != second[group][name]
        ]
        raise RuntimeError(f"the two captures differ: {differing}")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless, DejaVu Sans from a file: URL, no network",
        "record": "text, plain width, added by letter-spacing 10px, added by word-spacing 10px",
        **first,
    }
    lines = json.dumps(document, indent=1, ensure_ascii=True)
    args.output.write_text(lines + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
