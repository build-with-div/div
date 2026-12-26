#!/usr/bin/env python3
"""Capture which characters `::first-letter` takes in pinned Chromium 147.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_first_letter_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300
and 1x, through the browser of the offset-metrics capture. Each case is a
block `div` whose only child is one text node, built by script so that the
HTML parser changes no character. The page sets `font: 10px "DejaVu Sans"`
and `::first-letter { font-size: 40px }`. For each code point of the text
the capture takes the bounding box of a range over it: `L` when the box is
at least 30px tall (the character is part of the first letter), `s` when it
is shorter, `-` when it has no box (the character was not rendered, such as
a collapsed space). The capture runs twice and the two runs must match.

Cases:

- `sweep`: for each sample character X, from every Unicode general
  category, the texts `X` + `bc` (X first), `a` + X + `c` (X after a
  letter) and `(` + X + `b` (X after an opening parenthesis).
- `named`: punctuation before and after the letter, spaces of several kinds
  between them, texts of punctuation only, digits, symbols, combining marks,
  clusters, digraphs, ligatures and emoji, each with `white-space: normal`
  and with `white-space: pre`.

Each sample character's general category is the one in Unicode 16.0's
UnicodeData.txt, which Chrome 147's character properties follow (the
`unicode_version` record shows that check).

`--set capture-1` writes `chromium-linux-capture-1.json` beside the fixture:
more spaces and controls in the three sweep patterns, spaces before
punctuation, and markup cases (an image, inline-blocks and `<br>` before the
letter, and punctuation in its own element). Its markup cases are set with
`innerHTML`; every case records the marks of each text node of its block, and
the heights of its atomic inlines.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

# `python -I` leaves the script's directory off the path; the CDP browser
# comes from the offset-metrics capture.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/first-letter-v1/chromium-linux.json"

# Sample characters by Unicode 16.0 general category.
SAMPLES = {
    "Cc": [0x01, 0x7F, 0x85],
    "Cf": [0xAD, 0x200B, 0x200D, 0x2060, 0x600, 0xFEFF, 0x110BD],
    "Cn": [0x378],
    "Co": [0xE000],
    "Ll": [0x61, 0xDF, 0x3B1, 0x10428],
    "Lm": [0x2B0, 0x3005, 0x30FC, 0xFF70],
    "Lo": [0xAA, 0x5D0, 0x627, 0x4E00, 0x3042, 0xAC00, 0x10000],
    "Lt": [0x1C5, 0x1F88],
    "Lu": [0x41, 0xC9, 0x10400],
    "Mc": [0x903, 0x93E],
    "Me": [0x20DD, 0x488],
    "Mn": [0x300, 0x301, 0x5B8, 0x94D],
    "Nd": [0x30, 0x660, 0xFF10, 0x104A0],
    "Nl": [0x2160, 0x3007, 0x16EE],
    "No": [0xB2, 0xBD, 0x2460, 0x10107],
    "Pc": [0x5F, 0x203F, 0xFF3F],
    "Pd": [0x2D, 0x2010, 0x2014, 0x301C, 0x30A0],
    "Pe": [0x29, 0x5D, 0x7D, 0x300D, 0xFF09],
    "Pf": [0xBB, 0x2019, 0x201D],
    "Pi": [0xAB, 0x2018, 0x201C],
    "Po": [0x21, 0x22, 0x23, 0x25, 0x26, 0x27, 0x2A, 0x2C, 0x2E, 0x3A, 0x3F, 0x40, 0x5C, 0xA1,
           0xB7, 0xBF, 0x2022, 0x2026, 0x3001, 0x3002, 0x60C, 0x5C3, 0x964, 0x10100],
    "Ps": [0x28, 0x5B, 0x7B, 0x201A, 0x201E, 0x300C, 0xFF08],
    "Sc": [0x24, 0xA2, 0x20AC, 0x11FDD],
    "Sk": [0x5E, 0x60, 0xA8, 0x1F3FB],
    "Sm": [0x2B, 0x3C, 0x7E, 0x2212, 0x10D8E],
    "So": [0xA6, 0xA9, 0x2190, 0x2600, 0x3012, 0x1F600],
    "Zl": [0x2028],
    "Zp": [0x2029],
    "Zs": [0x20, 0xA0, 0x1680, 0x2003, 0x202F, 0x3000],
}

NAMED = {
    "letter": "abc",
    "open_paren": "(abc",
    "open_paren_space": "( abc",
    "open_paren_nbsp": "(\u00a0abc",
    "open_paren_ideographic_space": "(\u3000abc",
    "open_paren_tab": "(\tabc",
    "two_open": "((abc",
    "quote_letter_quote": "\"a\" bc",
    "guillemets": "\u00aba\u00bb bc",
    "single_quotes": "\u2018a\u2019 bc",
    "letter_period": "a. bc",
    "letter_space_period": "a . bc",
    "letter_close_close_period": "a)). bc",
    "letter_close_space_period": "a)) . bc",
    "letter_nbsp_close": "a\u00a0) bc",
    "spaced_parens": "( a ) bc",
    "period_space_letter": ". abc",
    "leading_spaces": "   abc",
    "leading_nbsp": "\u00a0abc",
    "leading_ideographic_space": "\u3000abc",
    "leading_tab": "\tabc",
    "leading_newline": "\n abc",
    "punctuation_only": "...",
    "ellipsis_only": "\u2026",
    "open_paren_only": "(",
    "question_only": "?",
    "ellipsis_letter": "\u2026abc",
    "hyphen_letter": "-abc",
    "em_dash_letter": "\u2014abc",
    "letter_hyphen_letter": "a-bc",
    "letter_em_dash": "a\u2014 bc",
    "inverted_question": "\u00bfabc?",
    "inverted_exclamation": "\u00a1abc!",
    "apostrophe_s": "'s abc",
    "letter_apostrophe": "a' bc",
    "letter_apostrophe_letter": "a'bc",
    "letter_right_quote_s": "a\u2019s bc",
    "digits": "1st place",
    "digit_period": "1. abc",
    "dollar": "$5 abc",
    "plus": "+abc",
    "asterisk": "*abc",
    "hash": "#abc",
    "at": "@abc",
    "underscore": "_abc",
    "percent": "%abc",
    "ampersand": "&abc",
    "letter_colon": "a: bc",
    "letter_semicolon": "a;bc",
    "letter_comma": "a,bc",
    "quoted_paren": "\"(a)\" bc",
    "zwsp_letter": "\u200babc",
    "soft_hyphen_letter": "\u00adabc",
    "zwj_letter": "\u200dabc",
    "bom_letter": "\ufeffabc",
    "emoji_letter": "\U0001f600abc",
    "flag_letter": "\U0001f1ef\U0001f1f5abc",
    "emoji_zwj_sequence": "\U0001f468\u200d\U0001f469\u200d\U0001f467 abc",
    "emoji_modifier": "\U0001f44d\U0001f3fd abc",
    "letter_combining": "e\u0301xy",
    "letter_two_combining": "a\u0308\u0301bc",
    "combining_first": "\u0301abc",
    "enclosing_mark": "a\u20dd bc",
    "titlecase_digraph": "\u01c5xy",
    "ij_digraph": "\u0133xy",
    "dutch_ij": "ijsland",
    "fi_ligature": "\ufb01xy",
    "devanagari_conjunct": "\u0915\u094d\u0937\u093f abc",
    "devanagari_vowel_sign": "\u0915\u093e abc",
    "thai": "\u0e40\u0e01 abc",
    "thai_sara_am": "\u0e01\u0e33 abc",
    "hangul_syllable": "\uac01 abc",
    "hangul_jamo": "\u1100\u1161\u11a8 abc",
    "hebrew_point": "\u05d0\u05b8bc",
    "arabic": "\u0627\u0644\u0639\u0631\u0628\u064a\u0629",
    "cjk": "\u65e5\u672c\u8a9e",
    "cjk_brackets": "\u300c\u65e5\u672c\u300d",
    "fullwidth_parens": "\uff08\u65e5\uff09\u672c",
    "ideographic_full_stop": "\u65e5\u3002\u672c",
    "astral_letter": "\U00010400bc",
    "private_use": "\ue000bc",
    "superscript_two": "\u00b2abc",
    "low_quote": "\u201eabc\u201c",
    "space_between_punctuation": "( ( abc",
    "close_paren_first": ")abc",
    "close_then_letter": ") abc",
    "line_separator": "\u2028abc",
}


def sweep_cases() -> list[dict]:
    cases = []
    for category, code_points in SAMPLES.items():
        for code_point in code_points:
            char = chr(code_point)
            for pattern, text in (("first", char + "bc"), ("after_letter", "a" + char + "c"),
                                  ("after_open_paren", "(" + char + "b")):
                cases.append({"kind": "sweep", "category": category,
                              "sample": format(code_point, "x"), "pattern": pattern,
                              "white_space": "normal", "text": text})
    return cases


def named_cases() -> list[dict]:
    cases = []
    for white_space in ("normal", "pre"):
        for name, text in NAMED.items():
            cases.append({"kind": "named", "name": name, "white_space": white_space,
                          "text": text})
    return cases


PAGE = """<!doctype html><meta charset=utf-8><style>
body{margin:0;font:10px "DejaVu Sans"} div{width:390px}
div::first-letter{font-size:40px}
</style><body><script>
const cases = %s;
for (const [index, c] of cases.entries()) {
  const div = document.createElement('div');
  div.id = 'c' + index;
  div.style.whiteSpace = c[1];
  div.appendChild(document.createTextNode(c[0]));
  document.body.appendChild(div);
}
</script>"""

RECORD = """(() => {
  const out = [];
  for (const div of document.querySelectorAll('div[id^=c]')) {
    const node = div.firstChild, text = node.data;
    let marks = '', offset = 0;
    for (const char of text) {
      const range = document.createRange();
      range.setStart(node, offset);
      range.setEnd(node, offset + char.length);
      const boxes = [...range.getClientRects()];
      const height = Math.max(0, ...boxes.map(b => b.height));
      marks += boxes.length === 0 ? '-' : (height >= 30 ? 'L' : 's');
      offset += char.length;
    }
    out.push(marks);
  }
  return out;
})()"""

VERSION = """(() => ({
  u16_letter_is_letter: /\\p{L}/u.test(String.fromCodePoint(0x1C89)),
  u17_letter_is_letter: /\\p{L}/u.test(String.fromCodePoint(0xA7CE)),
}))()"""


def capture(chrome: Path, directory: Path, cases: list[dict]) -> tuple[list, dict]:
    path = directory / "page.html"
    data = json.dumps([[case["text"], case["white_space"]] for case in cases])
    path.write_text(PAGE % data, encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(path)
        values = browser.evaluate(RECORD)
        version = browser.evaluate(VERSION)
    if len(values) != len(cases):
        raise RuntimeError("the page lost cases")
    return values, version


FIXTURE_CAPTURE_1 = FIXTURE.with_name("chromium-linux-capture-1.json")

# More white space and controls, in the three sweep patterns, under normal and pre.
CAPTURE_1_SAMPLES = [0x2000, 0x2001, 0x2002, 0x2004, 0x2005, 0x2006, 0x2007, 0x2008, 0x2009, 0x200A,
                     0x205F, 0x0B, 0x0C, 0x0D, 0x1C, 0x1F]
CAPTURE_1_TEXTS = [" (abc", "  \"abc", " ( abc", "\u00a0(abc", " \u0301abc"]
CAPTURE_1_MARKUP = [
    '<img style="display:inline-block;width:10px;height:10px">abc',
    '<span style="display:inline-block">x</span>abc',
    '(<span style="display:inline-block">x</span>abc',
    'a<br>.bc',
    '(<br>abc',
    '<span>(</span> abc',
]


def capture_1_cases() -> list[dict]:
    cases = []
    for code_point in CAPTURE_1_SAMPLES:
        char = chr(code_point)
        for pattern, text in (("first", char + "bc"), ("after_letter", "a" + char + "c"),
                              ("after_open_paren", "(" + char + "b")):
            for white_space in ("normal", "pre"):
                cases.append({"kind": "sweep", "sample": format(code_point, "x"), "pattern": pattern,
                              "white_space": white_space, "text": text})
    for text in CAPTURE_1_TEXTS:
        for white_space in ("pre", "normal"):
            cases.append({"kind": "text", "white_space": white_space, "text": text})
    for markup in CAPTURE_1_MARKUP:
        for white_space in ("normal", "pre"):
            cases.append({"kind": "markup", "white_space": white_space, "html": markup})
    return cases


PAGE_CAPTURE_1 = """<!doctype html><meta charset=utf-8><style>
body{margin:0;font:10px "DejaVu Sans"} div{width:390px}
div::first-letter{font-size:40px}
</style><body><script>
const cases = %s;
for (const [index, c] of cases.entries()) {
  const div = document.createElement('div');
  div.id = 'c' + index;
  div.style.whiteSpace = c.white_space;
  if (c.html !== undefined) div.innerHTML = c.html;
  else div.appendChild(document.createTextNode(c.text));
  document.body.appendChild(div);
}
</script>"""

RECORD_CAPTURE_1 = """(() => {
  const out = [];
  for (const div of document.querySelectorAll('div[id^=c]')) {
    const nodes = [];
    const walker = document.createTreeWalker(div, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const text = node.data;
      let marks = '', offset = 0;
      for (const char of text) {
        const range = document.createRange();
        range.setStart(node, offset);
        range.setEnd(node, offset + char.length);
        const boxes = [...range.getClientRects()];
        const height = Math.max(0, ...boxes.map(b => b.height));
        marks += boxes.length === 0 ? '-' : (height >= 30 ? 'L' : 's');
        offset += char.length;
      }
      nodes.push({text: [...text].map(c => c.codePointAt(0).toString(16)), marks});
    }
    const atomic = [...div.querySelectorAll('img,span[style*=inline-block]')]
      .map(e => e.getBoundingClientRect().height);
    out.push({nodes, atomic_heights: atomic});
  }
  return out;
})()"""


def capture_set_1(chrome: Path, directory: Path, cases: list[dict]) -> list:
    path = directory / "page.html"
    data = json.dumps([{key: case[key] for key in ("white_space", "text", "html") if key in case}
                       for case in cases])
    path.write_text(PAGE_CAPTURE_1 % data, encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(path)
        values = browser.evaluate(RECORD_CAPTURE_1)
    if len(values) != len(cases):
        raise RuntimeError("the page lost cases")
    return values


def main_capture_1(chrome: Path, output: Path) -> int:
    cases = capture_1_cases()
    with tempfile.TemporaryDirectory(prefix="div-first-letter-") as directory:
        first = capture_set_1(chrome, Path(directory), cases)
        second = capture_set_1(chrome, Path(directory), cases)
    if first != second:
        raise RuntimeError("the two captures differ")
    results = []
    for case, value in zip(cases, first):
        record = {key: value for key, value in case.items() if key != "text"}
        if "text" in case:
            record["input"] = [format(ord(c), "x") for c in case["text"]]
        record.update(value)
        results.append(record)
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network; one block div per case, "
                  "its text node built by script or its markup set with innerHTML, DejaVu Sans 10px, "
                  "::first-letter { font-size: 40px }",
        "record": "for each text node of the block in document order: its code points in hexadecimal "
                  "and marks with one letter per code point: L = in the first letter (box at least "
                  "30px tall), s = rendered outside it, - = not rendered; atomic_heights: the height "
                  "of each image or inline-block, in px",
        "results": results,
    }
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                      encoding="utf-8", newline="\n")
    print(f"wrote {output} ({len(results)} cases)")
    return 0

def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--set", choices=("v1", "capture-1"), default="v1")
    args = parser.parse_args()
    if args.set == "capture-1":
        return main_capture_1(args.chrome, args.output or FIXTURE_CAPTURE_1)
    args.output = args.output or FIXTURE
    cases = sweep_cases() + named_cases()
    with tempfile.TemporaryDirectory(prefix="div-first-letter-") as directory:
        first = capture(args.chrome, Path(directory), cases)
        second = capture(args.chrome, Path(directory), cases)
    if first != second:
        raise RuntimeError("the two captures differ")
    values, version = first
    results = []
    for case, marks in zip(cases, values):
        record = {key: value for key, value in case.items() if key != "text"}
        record["input"] = [format(ord(c), "x") for c in case["text"]]
        record["marks"] = marks
        results.append(record)
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network; one block div per case "
                  "holding one text node built by script, DejaVu Sans 10px, "
                  "::first-letter { font-size: 40px }",
        "record": "input as code points in hexadecimal; marks has one letter per code point: "
                  "L = in the first letter (box at least 30px tall), s = rendered outside it, "
                  "- = not rendered",
        "categories": "Unicode 16.0 general categories of the sweep samples",
        "unicode_version": version,
        "results": results,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output} ({len(results)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
