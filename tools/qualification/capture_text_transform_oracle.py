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


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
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
