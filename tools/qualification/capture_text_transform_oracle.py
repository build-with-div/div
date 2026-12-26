#!/usr/bin/env python3
"""Capture what `text-transform` does to text in pinned Chromium 147.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_text_transform_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300
and 1x, through the browser of the offset-metrics capture. One page holds
every case as its own block `div` with a `lang` attribute (or none) and one
`text-transform` value. The page is `white-space: pre`, so no space is
collapsed. For each case the capture records the element's `innerText`,
which Chrome gives with the transform applied, as a list of code points in
hexadecimal. The capture runs twice and the two runs must match.

The texts cover letters with one-to-many case mappings, titlecase digraphs,
final sigma, Turkish, Azeri, Lithuanian, Greek and Dutch, word boundaries for
`capitalize` (punctuation, digits, apostrophes, hyphens, combining marks,
format characters, spaces of several kinds), the full-width and full-size
kana forms, and `math-auto` on single letters and on longer text. The
capture also records which Unicode version the browser's case mapping
follows, from letters that Unicode 16.0 and 17.0 added.

It also records, for every keyword, whether `CSS.supports` accepts it and
the computed `text-transform` of an element that declares it. Chrome 147
drops `full-width` and `full-size-kana` as invalid, so the texts for those
forms are captured only under `none`, `uppercase` and `lowercase`.

`--set capture-1` to `--set capture-6` write `chromium-linux-capture-N.json`
beside the fixture, by the same method, one case per block `div` with its
`lang` (or none). Set 1 holds Greek uppercasing under `el` and its variants,
`capitalize` after punctuation, marks and format characters, Turkish, Azeri
and Lithuanian casing under more language tags, and `math-auto` on single
code points and on a text split by an element. Sets 2 and 3 hold more Greek
cases, Georgian, and `capitalize` of supplementary-plane letters; set 4 more
supplementary-plane letters; set 5 the inputs of baseline tests that assert
locale and ligature casing; set 6 `capitalize` after a split followed by
modifier letters, Greek letters with prosgegrammeni and the upsilon-hook
symbols, and `math-auto` around white space under `white-space: normal` and
`pre` (a case's `ws`). Each result records its part (and, in set 5, the
test), the transform, the language, the input and the output as code points
in hexadecimal.
"""

from __future__ import annotations

import argparse
import html
import json
from pathlib import Path
import sys
import tempfile

# `python -I` leaves the script's directory off the path; the CDP browser
# comes from the offset-metrics capture.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/text-transform-v1/chromium-linux.json"

TRANSFORMS = ("none", "uppercase", "lowercase", "capitalize", "full-width", "full-size-kana",
              "math-auto")
LANGS = (None, "en", "tr", "az", "lt", "el", "nl", "de")

# Texts for the case transforms, captured in every language above.
CASE_TEXTS = {
    "ascii": "hello world HELLO World",
    "latin1": "\u00fcber \u00c9COLE \u00e7a \u00ff \u00b5",
    "sharp_s": "stra\u00dfe \u1e9e",
    "ligatures": "\ufb01sh \ufb02our \ufb00 \ufb03 \ufb06",
    "one_to_many": "\u0149 \u01f0 \u0390 \u03b0 \u0587 \u1e96",
    "digraphs": "\u01c4 \u01c5 \u01c6 \u01c7 \u01c8 \u01c9 \u01f1 \u01f2 \u01f3 \u01c6emal",
    "greek": "\u038c\u03a3\u039f\u03a3 \u03cc\u03c3\u03bf\u03c2 \u0391\u03a3 \u03b1\u03c3 \u03a3",
    "greek_iota": "\u1fb3 \u1fbc \u1f80 \u1f88 \u1ff3 \u1ffc \u1fb7",
    "greek_accents": "\u03ac\u03ad\u03ae\u03af\u03cc\u03cd\u03ce \u0390 \u1f00\u1f01",
    "final_sigma": "\u03a3\u0391\u03a3 \u039f\u0394\u039f\u03a3. \u03a3. \u0391\u03a3\u03a3 \u03a3\u03a3",
    "turkish": "\u0130stanbul \u0131i Ii \u0130\u0131 i\u0307",
    "lithuanian": "i\u0307 i\u0300 \u00cc \u00cd \u0128 \u012e\u0301 J\u0301 j\u0307",
    "dutch": "ijsland IJssel \u0133s \u0132s ij-stad",
    "unicode16": "\u1c89 \u1c8a \U00010d50 \U00010d70",
    "unicode17": "\ua7ce \ua7cf \U00016ea0 \U00016ebb",
    "circled": "\u24d0\u24d1 \u24b6",
    "fullwidth_letters": "\uff41\uff42 \uff21\uff22",
    "cjk_mixed": "\u65e5\u672c\u8a9e text \u3042\u3044",
}

# Word boundaries for `capitalize`, captured with no language and with `nl` and `tr`.
CAPITALIZE_TEXTS = {
    "hyphen_underscore": "hello-world foo_bar e-mail \u00fcber-cool",
    "apostrophes": "o'neil don't you\u2019re \u2018single\u2019 \u201cdouble\u201d 'quoted'",
    "digits": "3rd 1st-place 2x 10km x1 \u0663abc",
    "punctuation": "x.y.z foo.bar x:y a/b a@b \u00abquoted\u00bb (paren) [br] {cb} \u00bfqu\u00e9? \u00a1hola!",
    "spaces": "tab\tsep nbsp\u00a0word ideo\u3000space em\u2003space thin\u2009space",
    "format": "zw\u200bsplit soft\u00adhyphen zwj\u200dx zwnj\u200cx word\u2060joiner",
    "combining": "a\u0301ccent \u0301a e\u0308\u0301x",
    "titlecase_first": "\u01c6emal \u01f3abc \u0149abc \ufb01sh \u00dfa \u1f80a",
    "dutch_ij": "ijsland ijs IJs ij",
    "scripts": "\u0430\u0431\u0432 \u0561\u0562 \u10d0\u10d1 \u05d0\u05d1 \u0627\u0628 \u0915\u0916",
    "already_upper": "HELLO wORLD McDonald",
    "lines": "first line\nsecond line\n third",
    "symbols": "#hash $dollar %percent &amp +plus =eq ~tilde |bar",
}

# Texts for the width and kana transforms, captured with no language.
FORM_TEXTS = {
    "ascii_printable": "".join(chr(c) for c in range(0x20, 0x7f)),
    "latin1_signs": "\u00a2\u00a3\u00a5\u00a6\u00ac\u00af\u20a9 \u00a0",
    "halfwidth_katakana": "\uff66\uff67\uff71\uff72\uff76\uff9e\uff9f\uff70\uff61\uff62\uff63\uff64\uff65",
    "halfwidth_hangul": "\uffa1\uffa4\uffc2\uffdc",
    "halfwidth_forms": "\uffe8\uffe9\uffea\uffeb\uffec\uffed\uffee",
    "already_full": "\uff21\uff41\uff10\u3000\uffe5",
    "small_hiragana": "\u3041\u3043\u3045\u3047\u3049\u3063\u3083\u3085\u3087\u308e\u3095\u3096",
    "small_katakana": "\u30a1\u30a3\u30a5\u30a7\u30a9\u30c3\u30e3\u30e5\u30e7\u30ee\u30f5\u30f6",
    "katakana_ext": "\u31f0\u31f1\u31f2\u31f3\u31f4\u31f5\u31f6\u31f7\u31f8\u31f9\u31fa\u31fb\u31fc\u31fd\u31fe\u31ff",
    "halfwidth_small": "\uff67\uff68\uff69\uff6a\uff6b\uff6c\uff6d\uff6e\uff6f",
    "kana_ext_small": "\U0001b132\U0001b150\U0001b151\U0001b152\U0001b155\U0001b164\U0001b165\U0001b166\U0001b167",
    "full_kana": "\u3042\u30a2\u3064\u30c4",
    "mixed": "abc \u3041 \uff67 \u00e9",
}

# Texts for `math-auto`, captured with no language.
MATH_TEXTS = {
    "x": "x", "A": "A", "z": "z", "Z": "Z", "h": "h", "dotless_i": "\u0131", "dotless_j": "\u0237",
    "alpha": "\u03b1", "Omega": "\u03a9", "nabla": "\u2207", "partial": "\u2202", "epsilon_var": "\u03f5",
    "digit": "1", "e_acute": "\u00e9", "two": "xy", "x_space": "x ", "space_x": " x",
    "aleph": "\u2135", "dotted_i": "i", "theta_var": "\u03d1",
}


def all_cases() -> list[tuple[str, str, str | None, str]]:
    """Each case as (text name, transform, lang, text)."""
    cases = []
    for transform in ("none", "uppercase", "lowercase", "capitalize"):
        for lang in LANGS:
            for name, text in CASE_TEXTS.items():
                cases.append((name, transform, lang, text))
    for lang in (None, "nl", "tr"):
        for name, text in CAPITALIZE_TEXTS.items():
            cases.append((name, "capitalize", lang, text))
            if lang is None:
                cases.append((name, "uppercase", lang, text))
    for transform in ("none", "uppercase", "lowercase"):
        for name, text in FORM_TEXTS.items():
            cases.append((name, transform, None, text))
    for transform in ("none", "math-auto"):
        for name, text in MATH_TEXTS.items():
            cases.append((name, transform, None, text))
    return cases


def page(cases) -> str:
    rows = []
    for index, (_name, transform, lang, text) in enumerate(cases):
        lang_attribute = f' lang="{lang}"' if lang else ""
        rows.append(f'<div id="c{index}"{lang_attribute} style="text-transform: {transform}">'
                    f"{html.escape(text, quote=False)}</div>")
    return ("<!doctype html><meta charset=utf-8><style>body{margin:0;white-space:pre;"
            "font:10px 'DejaVu Sans'}</style>" + "".join(rows))


RECORD = """(() => {
  const out = [];
  for (const e of document.querySelectorAll('div[id^=c]'))
    out.push([...e.innerText].map(c => c.codePointAt(0).toString(16)));
  return out;
})()"""

SUPPORT = """(() => {
  const out = {};
  const box = document.createElement('div');
  document.body.appendChild(box);
  for (const keyword of %s) {
    box.innerHTML = '<div></div>';
    const e = box.firstChild;
    e.style.cssText = 'text-transform: ' + keyword;
    out[keyword] = {supports: CSS.supports('text-transform', keyword),
                    computed: getComputedStyle(e).textTransform};
  }
  box.innerHTML = '';
  return out;
})()"""

KEYWORDS = TRANSFORMS + ("capitalize full-width", "full-width full-size-kana")


def capture(chrome: Path, directory: Path, cases) -> tuple[list, dict]:
    path = directory / "page.html"
    path.write_text(page(cases), encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(path)
        values = browser.evaluate(RECORD)
        support = browser.evaluate(SUPPORT % json.dumps(list(KEYWORDS)))
    if len(values) != len(cases):
        raise RuntimeError("the page lost cases")
    return values, support


# Capture sets: (part, transform, lang, inputs, extra). Inputs are code point sequences in hexadecimal, joined by `|`;
# an `html` extra replaces the text with that markup.
CAPTURE_SETS = {
    'capture-1': [
        ('A', 'uppercase', 'el',
            '1FD2 | 1FD3 | 1FE2 | 1FE3 | 1FD7 | 1FE7 | 03CA | 03CB | 03B9 0344 | 03B9 0308 0301'
            '| 03B9 0308 | 03C5 0308 | 03B1 0301 | 03B1 0300 | 03B1 0342 | 03B1 0313 | 03B1 0314'
            '| 03B1 0343 | 03B1 0345 | 03B1 0313 0345 | 1FB4 | 1FC4 | 1FF4 | 1FB2 | 1F84 | 1F8C'
            '| 1FB7 | 0386 | 0388 | 0389 | 038A | 038C | 038E | 038F | 1FBB | 1FBE | 1FB0 | 1FB1'
            '| 1FD0 | 1FD1 | 03B1 0306 | 03B1 0304 | 03B1 0323 | 03AC 03B9 | 03AC 03C5'
            '| 03AD 03B9 | 03CC 03B9 | 03CC 03C5 | 03AE 03C5 | 03CD 03B9 | 03B1 03AF | 03B1 03B9'
            '| 03B1 03CA | 03AC 03CA | 03B7 03AF | 03AF 03C5 | 03AC 03AF | 1F70 03B9 | 1FB6 03B9'
            '| 1F00 03B9 | 1F04 03B9 | 03B1 0301 03B9 | 03AC 0399 | 0386 0399 | 0386 03B9'
            '| 03AC 0020 03B9 | 03AC 1F76 | 03AC 03B9 0301 | 03C4 03C3 03AC 03B9'
            '| 03C1 03BF 03BB 03CC 03B9 | 0391 03AF 03B3 03C5 03C0 03C4 03BF 03C2',
            {}),
        ('A-lang', 'uppercase', 'el-GR',
            '03AC 03B9 | 03AC',
            {}),
        ('A-lang', 'uppercase', 'EL',
            '03AC 03B9 | 03AC',
            {}),
        ('A-lang', 'uppercase', 'grc',
            '03AC 03B9 | 03AC',
            {}),
        ('A-lang', 'uppercase', 'el-Latn',
            '03AC 03B9 | 03AC',
            {}),
        ('B', 'capitalize', None,
            '0061 00B7 0062 | 0061 0387 0062 | 0061 05F4 0062 | 0061 2027 0062 | 0061 FE13 0062'
            '| 0061 FE55 0062 | 0061 FF1A 0062 | 0061 2018 0062 | 0061 2024 0062 | 0061 FE52 0062'
            '| 0061 FF07 0062 | 0061 FF0E 0062 | 0061 002E 0301 0062 | 0061 002E 00AD 0062'
            '| 0031 002E 0035 0078 | 0078 002E 0031 | 0061 002E | 005F 0061 0062 0063'
            '| 0061 005F 0062 | 005F 005F 0061 | 65E5 672C 8A9E 0074 0065 0078 0074'
            '| 30AB 30BF 0074 0065 0078 0074 | 3042 0074 0065 0078 0074 | 0301 0061 0062 0063'
            '| 00AD 0061 0062 0063 | 200D 0061 0062 0063 | 1F600 0061 0062 0063 | 0061 1F600 0062'
            '| 1F1EF 1F1F5 0061 0062 0063 | 0061 A7CE 0062 | 0061 16EA0 0062 | 02BC 0061 0062'
            '| 0149 0061 | 24D0 0062 | 2160 0061 | 00B2 0061',
            {}),
        ('C', 'uppercase', 'tr-TR',
            '0069 0049 0130 0131',
            {}),
        ('C', 'uppercase', 'TR',
            '0069 0049 0130 0131',
            {}),
        ('C', 'uppercase', 'az-Latn',
            '0069 0049 0130 0131',
            {}),
        ('C', 'uppercase', 'az-Cyrl',
            '0069 0049 0130 0131',
            {}),
        ('C', 'uppercase', 'tr_TR',
            '0069 0049 0130 0131',
            {}),
        ('C', 'uppercase', 'tur',
            '0069 0049 0130 0131',
            {}),
        ('C', 'uppercase', 'ku',
            '0069 0049 0130 0131',
            {}),
        ('C', 'uppercase', 'lt-LT',
            '0049 0300 | 0069 0307',
            {}),
        ('C', 'uppercase', 'LT',
            '0049 0300 | 0069 0307',
            {}),
        ('C', 'lowercase', 'tr-TR',
            '0069 0049 0130 0131',
            {}),
        ('C', 'lowercase', 'TR',
            '0069 0049 0130 0131',
            {}),
        ('C', 'lowercase', 'az-Latn',
            '0069 0049 0130 0131',
            {}),
        ('C', 'lowercase', 'az-Cyrl',
            '0069 0049 0130 0131',
            {}),
        ('C', 'lowercase', 'tr_TR',
            '0069 0049 0130 0131',
            {}),
        ('C', 'lowercase', 'tur',
            '0069 0049 0130 0131',
            {}),
        ('C', 'lowercase', 'ku',
            '0069 0049 0130 0131',
            {}),
        ('C', 'lowercase', 'lt-LT',
            '0049 0300 | 0069 0307',
            {}),
        ('C', 'lowercase', 'LT',
            '0049 0300 | 0069 0307',
            {}),
        ('D', 'math-auto', None,
            '1D465 | 0020 | 03C2 | 1D6A4 | 0041 0301 | 2207 0020 | ',
            {}),
        ('D', 'math-auto', None, None, {'html': 'x<span>y</span>'}),
    ],
    'capture-2': [
        ('A', 'uppercase', 'el',
            '03AE | 0389 | 03B7 0301 | 0397 0301 | 1F74 | 1F75 | 1FCA | 1FCB | 1F24 | 1F25 | 1FC6'
            '| 1FC3 | 1FC4 | 03AE 0020 | 0020 03AE | 03B1 0020 03AE 0020 03B2'
            '| 03B1 0020 0389 0020 03B2 | 03AE 002E | 03AE 002C | 0028 03AE 0029 | 03AE 03B4 03B7'
            '| 0389 03B4 03B7 | 03B4 03AE | 03AE 03AE | 0061 03AE | 03AE 0061 | 0031 03AE'
            '| 03AE 0031 | 03AE 0323 | 03AE 0308 | 03AE 00AD | 00AD 03AE | 03AE 2019 | 2019 03AE',
            {}),
        ('B', 'uppercase', 'el',
            '03AC | 03AD | 03AF | 03CC | 03CD | 03CE | 0390 | 03B0 | 1F71 | 1F00',
            {}),
        ('C', 'uppercase', 'el',
            '03B1 0301 03C5 | 03B1 0301 03AF | 03B1 0301 1F76 | 03B1 0342 03B9 | 03B1 0300 03B9'
            '| 03B1 0313 0301 03B9 | 1F00 0301 03B9 | 03AC 0301 03B9 | 03B1 0301 0399'
            '| 0391 0301 03B9 | 03B1 0301 03B9 0301 | 03B1 0301 03B9 0308 | 03AC 03B9 0308'
            '| 03AC 0323 03B9 | 03B1 0323 0301 03B9 | 03AC 03C5 03B9 | 03AC 03B9 03C5',
            {}),
    ],
    'capture-3': [
        ('A', 'capitalize', None,
            '10D70 | 10D70 10D71 | 0020 10D70 | 0061 0020 10D70 | 10D70 0020 10D71 | 1E922'
            '| 1E922 1E923 | 0020 1E922 | 10CC0 | 10CC0 10CC1 | 0020 10CC0 | 10D50 | 1E900'
            '| 10C80',
            {}),
        ('A', 'uppercase', None,
            '1E922 1E900 10CC0 10C80 10D70 10D50',
            {}),
        ('A', 'lowercase', None,
            '1E922 1E900 10CC0 10C80 10D70 10D50',
            {}),
        ('B', 'uppercase', None,
            '10D0 10D1',
            {}),
        ('B', 'uppercase', 'ka',
            '10D0 10D1',
            {}),
        ('B', 'uppercase', 'en',
            '10D0 10D1',
            {}),
        ('B', 'lowercase', None,
            '10D0 10D1',
            {}),
        ('B', 'lowercase', 'ka',
            '10D0 10D1',
            {}),
        ('B', 'lowercase', 'en',
            '10D0 10D1',
            {}),
        ('B', 'capitalize', None,
            '10D0 10D1',
            {}),
        ('B', 'capitalize', 'ka',
            '10D0 10D1',
            {}),
        ('B', 'capitalize', 'en',
            '10D0 10D1',
            {}),
        ('B', 'uppercase', None,
            '1C90 1C91',
            {}),
        ('B', 'uppercase', 'ka',
            '1C90 1C91',
            {}),
        ('B', 'uppercase', 'en',
            '1C90 1C91',
            {}),
        ('B', 'lowercase', None,
            '1C90 1C91',
            {}),
        ('B', 'lowercase', 'ka',
            '1C90 1C91',
            {}),
        ('B', 'lowercase', 'en',
            '1C90 1C91',
            {}),
        ('B', 'capitalize', None,
            '1C90 1C91',
            {}),
        ('B', 'capitalize', 'ka',
            '1C90 1C91',
            {}),
        ('B', 'capitalize', 'en',
            '1C90 1C91',
            {}),
        ('B', 'uppercase', None,
            '10FD',
            {}),
        ('B', 'uppercase', 'ka',
            '10FD',
            {}),
        ('B', 'uppercase', 'en',
            '10FD',
            {}),
        ('B', 'lowercase', None,
            '10FD',
            {}),
        ('B', 'lowercase', 'ka',
            '10FD',
            {}),
        ('B', 'lowercase', 'en',
            '10FD',
            {}),
        ('B', 'capitalize', None,
            '10FD',
            {}),
        ('B', 'capitalize', 'ka',
            '10FD',
            {}),
        ('B', 'capitalize', 'en',
            '10FD',
            {}),
        ('B', 'uppercase', None,
            '2D00 2D01',
            {}),
        ('B', 'uppercase', 'ka',
            '2D00 2D01',
            {}),
        ('B', 'uppercase', 'en',
            '2D00 2D01',
            {}),
        ('B', 'lowercase', None,
            '2D00 2D01',
            {}),
        ('B', 'lowercase', 'ka',
            '2D00 2D01',
            {}),
        ('B', 'lowercase', 'en',
            '2D00 2D01',
            {}),
        ('B', 'capitalize', None,
            '2D00 2D01',
            {}),
        ('B', 'capitalize', 'ka',
            '2D00 2D01',
            {}),
        ('B', 'capitalize', 'en',
            '2D00 2D01',
            {}),
        ('B', 'uppercase', None,
            '10A0 10A1',
            {}),
        ('B', 'uppercase', 'ka',
            '10A0 10A1',
            {}),
        ('B', 'uppercase', 'en',
            '10A0 10A1',
            {}),
        ('B', 'lowercase', None,
            '10A0 10A1',
            {}),
        ('B', 'lowercase', 'ka',
            '10A0 10A1',
            {}),
        ('B', 'lowercase', 'en',
            '10A0 10A1',
            {}),
        ('B', 'capitalize', None,
            '10A0 10A1',
            {}),
        ('B', 'capitalize', 'ka',
            '10A0 10A1',
            {}),
        ('B', 'capitalize', 'en',
            '10A0 10A1',
            {}),
        ('B', 'uppercase', None,
            '10F7',
            {}),
        ('B', 'uppercase', 'ka',
            '10F7',
            {}),
        ('B', 'uppercase', 'en',
            '10F7',
            {}),
        ('B', 'lowercase', None,
            '10F7',
            {}),
        ('B', 'lowercase', 'ka',
            '10F7',
            {}),
        ('B', 'lowercase', 'en',
            '10F7',
            {}),
        ('B', 'capitalize', None,
            '10F7',
            {}),
        ('B', 'capitalize', 'ka',
            '10F7',
            {}),
        ('B', 'capitalize', 'en',
            '10F7',
            {}),
        ('C', 'uppercase', 'el',
            '1F20 | 03B7 0300 | 03B7 0342 | 03B7 0313 0301 | 03B7 0301 0301 | 03AE 0301'
            '| 05D0 03AE | 03AE 05D0 | 65E5 03AE | 03AE 0020 03B9 | 03AE 03B9 | 02BC 03AE'
            '| 03AE 02BC | 0345 03AE | 03B1 0323 0345',
            {}),
    ],
    'capture-4': [
        ('A', 'capitalize', None,
            '10428 | 10428 10429 | 0020 10428 | 104D8 | 118C0 | 16E60 | 10597 | 1E030'
            '| 10428 0061 | 0061 0020 10428 0020 0062',
            {}),
        ('B', 'uppercase', None,
            '10428 104D8 118C0 16E60 10597',
            {}),
    ],
    'capture-5': [
        ('T', 'uppercase', 'el',
            '03AE',
            {'test': 'el_upper_eta_tonos'}),
        ('T', 'uppercase', 'el',
            '1FD3',
            {'test': 'el_upper_greek_extended_iota_dialytika_oxia'}),
        ('T', 'uppercase', 'el',
            '1FD2',
            {'test': 'el_upper_greek_extended_iota_dialytika_varia'}),
        ('T', 'uppercase', 'el',
            '1FE3',
            {'test': 'el_upper_greek_extended_upsilon_dialytika_oxia'}),
        ('T', 'uppercase', 'el',
            '1FE2',
            {'test': 'el_upper_greek_extended_upsilon_dialytika_varia'}),
        ('T', 'uppercase', 'el',
            '0389',
            {'test': 'el_upper_precomposed_uppercase_eta_tonos'}),
        ('T', 'capitalize', 'nl',
            '0069 006A 0073 0073 0065 006C 006D 0065 0065 0072',
            {'test': 'nl_capitalize_ij_digraph'}),
        ('T', 'capitalize', 'nl',
            '0069 006A 0073 0020 0065 006E 0020 0069 006A 0073 006A 0065',
            {'test': 'nl_capitalize_multiple_words'}),
        ('T', 'capitalize', 'nl-NL',
            '0069 006A 0073 0073 0065 006C 006D 0065 0065 0072',
            {'test': 'nl_locale_with_region'}),
        ('T', 'capitalize', 'tr',
            '0069 0073 0074 0061 006E 0062 0075 006C',
            {'test': 'tr_capitalize_istanbul'}),
        ('T', 'capitalize', 'tr',
            '0069 0073 0074 0061 006E 0062 0075 006C 0020 0069 006C 00E7 0065 0073 0069',
            {'test': 'tr_capitalize_multiple_words'}),
        ('T', 'capitalize', None,
            'FB00 006F 006F',
            {'test': 'capitalize_ligature_ff'}),
        ('T', 'capitalize', None,
            'FB03 0063 0065',
            {'test': 'capitalize_ligature_ffi'}),
        ('T', 'capitalize', None,
            'FB04 0061 0074',
            {'test': 'capitalize_ligature_ffl'}),
        ('T', 'capitalize', None,
            'FB01 006E 0064',
            {'test': 'capitalize_ligature_fi'}),
        ('T', 'capitalize', None,
            'FB02 006F 0077',
            {'test': 'capitalize_ligature_fl'}),
        ('T', 'capitalize', None,
            'FB05 0061 0072',
            {'test': 'capitalize_ligature_long_st'}),
        ('T', 'capitalize', None,
            'FB06 0065 0070',
            {'test': 'capitalize_ligature_st'}),
        ('T', 'capitalize', None,
            '0587',
            {'test': 'capitalize_armenian_ligature'}),
        ('T', 'capitalize', None,
            '0073 0074 0072 0061 00DF 0065 | 00DF 0074 0072 0061 00DF 0065',
            {'test': 'capitalize_eszett_to_ss'}),
    ],
    'capture-6': [
        ('A', 'capitalize', None,
            '0061 002E 02BC 0062 | 0061 002E 02B0 0062 | 0061 003A 02BC 0062'
            '| 0061 003A 02B0 0062 | 0061 002E 02C6 0062 | 0061 002E 0301 0062'
            '| 0061 002E 00AD 0062 | 02B0 0061 0062 | 02BC 0061 0062 | 0061 002E 02BC 02BC 0062'
            '| 0061 002E 3005 0062',
            {}),
        ('B', 'uppercase', 'el',
            '03D3 | 03D4 | 03D2 | 03D2 0308 | 03AC 1FBE | 03B1 1FBE | 03AC 03B9 | 1FBE | 03B1 0301 1FBE',
            {}),
        ('C', 'math-auto', None,
            '0020 0078 0020 | 0078 | 000A 0078 000A | 0009 0078 | 0020 0020 0078 | 0078 0020',
            {'ws': 'normal'}),
        ('C', 'math-auto', None,
            '0020 0078 0020 | 0078 | 000A 0078 000A | 0009 0078 | 0020 0020 0078 | 0078 0020',
            {'ws': 'pre'}),
    ],
}


def capture_set_cases(name: str) -> list[dict]:
    cases = []
    for part, transform, lang, inputs, extra in CAPTURE_SETS[name]:
        if inputs is None:
            cases.append({"part": part, "transform": transform, "lang": lang, **extra})
            continue
        for sequence in "".join(inputs).split("|"):
            cps = [int(x, 16) for x in sequence.split()]
            case = {"part": part, "transform": transform, "lang": lang, "input": cps}
            if extra.get("ws"):
                case["ws"] = extra["ws"]
            if extra.get("test"):
                case = {"part": part, "test": extra["test"], "transform": transform, "lang": lang, "input": cps}
            cases.append(case)
    return cases


SET_PAGE = """<!doctype html><meta charset=utf-8><style>body{margin:0;white-space:pre;font:10px 'DejaVu Sans'}</style>
<body><script>
const cases = %s;
for (const [i, c] of cases.entries()) {
  const d = document.createElement('div');
  d.id = 'c' + i;
  if (c.lang !== null) d.setAttribute('lang', c.lang);
  d.style.textTransform = c.transform;
  if (c.ws !== undefined) d.style.whiteSpace = c.ws;
  if (c.html !== undefined) d.innerHTML = c.html;
  else d.appendChild(document.createTextNode(String.fromCodePoint(...c.input)));
  document.body.appendChild(d);
}
</script>"""


def capture_set(chrome: Path, directory: Path, cases: list[dict]) -> list:
    path = directory / "page.html"
    path.write_text(SET_PAGE % json.dumps(cases), encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(path)
        values = browser.evaluate(RECORD)
    if len(values) != len(cases):
        raise RuntimeError("the page lost cases")
    return values


def main_capture_set(chrome: Path, name: str, output: Path) -> int:
    cases = capture_set_cases(name)
    with tempfile.TemporaryDirectory(prefix="div-text-transform-") as directory:
        first = capture_set(chrome, Path(directory), cases)
        second = capture_set(chrome, Path(directory), cases)
    if first != second:
        raise RuntimeError("the two captures differ")
    results = []
    for case, shown in zip(cases, first):
        row = dict(case)
        if "input" in row:
            row["input"] = [format(c, "x") for c in row["input"]]
        row["output"] = shown
        results.append(row)
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network; innerText of each case, "
                  "one block div per case built with the DOM, white-space: pre, DejaVu Sans 10px",
        "record": "input and output as lists of code points in hexadecimal",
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
    parser.add_argument("--set", choices=("v1", *CAPTURE_SETS), default="v1")
    args = parser.parse_args()
    if args.set != "v1":
        output = args.output or FIXTURE.with_name(f"chromium-linux-{args.set}.json")
        return main_capture_set(args.chrome, args.set, output)
    args.output = args.output or FIXTURE
    cases = all_cases()
    with tempfile.TemporaryDirectory(prefix="div-text-transform-") as directory:
        first = capture(args.chrome, Path(directory), cases)
        second = capture(args.chrome, Path(directory), cases)
    if first != second:
        raise RuntimeError("the two captures differ")
    results = []
    values, support = first
    for (name, transform, lang, text), shown in zip(cases, values):
        results.append({
            "text_name": name, "transform": transform, "lang": lang,
            "input": [format(ord(c), "x") for c in text], "output": shown,
        })
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network; innerText of each case, "
                  "one block div per case, white-space: pre, DejaVu Sans 10px",
        "record": "input and output as lists of code points in hexadecimal",
        "keywords": support,
        "results": results,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output} ({len(results)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
