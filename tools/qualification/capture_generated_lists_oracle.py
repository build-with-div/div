#!/usr/bin/env python3
"""Capture list markers, counters and `text-wrap: balance` in pinned Chromium 147.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_generated_lists_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP, through the
browser of the offset-metrics capture, and writes four groups:

`styles`: the text of an `li`'s marker for every predefined counter style and
a list of numbers, and for `@counter-style` rules. The text is the name of the
marker in the accessibility tree.

`contents`: the texts in the accessibility tree of small pages with
`::marker { content }`, `counter(list-item)` and `counters()`, in tree order.

`wraps`: the words of each line of paragraphs with `text-wrap: balance`, with
and without forced breaks, from each word's client rectangle.

`pictures`: the width and height of a box around `content: url()`, with the
picture there and missing.

The capture runs twice and the two runs must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

# `python -I` leaves the script's directory off the path.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/generated-lists-v1/chromium-linux.json"

NAMES = """disc circle square disclosure-open disclosure-closed decimal decimal-leading-zero
arabic-indic armenian upper-armenian lower-armenian bengali cambodian khmer cjk-decimal devanagari
georgian gujarati gurmukhi hebrew kannada lao malayalam mongolian myanmar oriya persian lower-roman
upper-roman tamil telugu thai tibetan lower-alpha lower-latin upper-alpha upper-latin lower-greek
hiragana hiragana-iroha katakana katakana-iroha cjk-earthly-branch cjk-heavenly-stem
japanese-informal japanese-formal korean-hangul-formal korean-hanja-informal korean-hanja-formal
simp-chinese-informal simp-chinese-formal trad-chinese-informal trad-chinese-formal cjk-ideographic
ethiopic-numeric""".split()

VALUES = [-10000, -9999, -11, -5, -1, 0, 1, 2, 3, 9, 10, 11, 12, 13, 15, 16, 19, 20, 24, 26, 27, 47,
          48, 49, 99, 100, 101, 110, 111, 120, 400, 444, 500, 999, 1000, 1001, 1010, 1100, 1999, 2024,
          3999, 4000, 6000, 9999, 10000, 10999, 11000, 19999, 20000, 78010092]

RULES = {
    "cyc": "system: cyclic; symbols: '\\25B6' '\\25B7'; suffix: ' '",
    "fix": "system: fixed 3; symbols: A B C",
    "sym": "symbols: '*' '\\2020'; suffix: ' '",
    "alp": "system: alphabetic; symbols: a b",
    "num": "system: numeric; symbols: '0' '1'; pad: 4 '0'; negative: '(' ')'",
    "add": "system: additive; additive-symbols: 10 X, 5 V, 1 I; range: 1 12, 20 30",
    "ext": "system: extends lower-roman; prefix: '['; suffix: '] '",
    "loopa": "system: extends loopb; suffix: 'a '",
    "loopb": "system: extends loopa; suffix: 'b '",
    "back": "system: fixed; symbols: q; fallback: upper-alpha; suffix: ') '",
}

CONTENTS = {
    "marker-text": ("li::marker{content:'> '}", "<ul><li>a<li>b</ul>"),
    "marker-list-item": ("li::marker{content:counter(list-item) ') '}",
                         "<ol start=3><li>a<li value=7>b<li>c</ol>"),
    "marker-empty": ("summary::marker{content:''}", "<details><summary>a</summary>b</details>"),
    "marker-none": ("li::marker{content:none}", "<ul><li>a</ul>"),
    "marker-attr": ("li::marker{content:attr(data-n) ' '}", "<ul><li data-n=x>a</ul>"),
    "before-list-item": ("li{list-style:none} li::before{content:counter(list-item, upper-roman) ' '}",
                         "<ol reversed><li>a<li>b<li>c</ol>"),
    "nested": ("li{list-style:none} li::before{content:counters(list-item, '.') ' '}",
               "<ol><li>a<ol><li>b<li>c</ol><li>d</ol>"),
    "no-list": ("p{display:list-item} p::marker{content:counter(list-item) ' '}", "<p>a<p>b"),
    "own-increment": ("li{counter-increment:list-item 2} li::marker{content:counter(list-item) ' '}",
                      "<ol><li>a<li>b</ol>"),
    "own-increment-plain": ("li{counter-increment:list-item 2}", "<ol><li>a<li>b</ol>"),
}

WORDS = "Every heading that wraps should have lines of about the same length on any screen"
WRAPS = {
    "plain": WORDS,
    "break-late": "Short start<br>" + WORDS,
    "break-early": WORDS + "<br>short end",
    "break-middle": WORDS + "<br>" + WORDS,
    "two-breaks": "One<br>" + WORDS + "<br>two",
    "short-parts": "One line<br>and another one",
}
WIDTHS = [180, 240, 300, 420]

PICTURE = ("data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='30' height='12'>"
           "<rect width='30' height='12'/></svg>")
PICTURES = {
    "alone": f'content:url("{PICTURE}")',
    "between": f'content:"a" url("{PICTURE}") "b"',
    "sized": f'content:url("{PICTURE}");width:99px;height:99px',
    "missing": 'content:url("data:image/png;base64,AAAA")',
}

BASE = ("<!doctype html><meta charset=utf-8><style>@font-face{font-family:Inter;src:url('%s')}"
        "body{margin:8px;font:16px/20px Inter}%s</style><body>%s")

LINES = """[...document.querySelectorAll('p')].map(paragraph => {
  const lines = [];
  const walker = document.createTreeWalker(paragraph, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    for (const word of node.data.matchAll(/\\S+/g)) {
      const range = document.createRange();
      range.setStart(node, word.index);
      range.setEnd(node, word.index + word[0].length);
      const top = range.getBoundingClientRect().top;
      if (!lines.length || lines.at(-1)[0] !== top) lines.push([top, []]);
      lines.at(-1)[1].push(word[0]);
    }
  }
  return lines.map(line => line[1].join(' '));
})"""


def tree_texts(browser, roles: set[str]) -> list[str]:
    nodes = browser.client.command("Accessibility.getFullAXTree")["nodes"]
    return [node["name"]["value"] for node in nodes
            if not node.get("ignored") and node.get("role", {}).get("value") in roles]


def capture(chrome: Path, directory: Path) -> dict:
    font = (ROOT / "tests/fidelity/components/assets/fonts/inter/InterVariable.woff2").as_uri()
    result = {"styles": {}, "contents": {}, "wraps": {}, "pictures": {}}
    page = directory / "page.html"

    def load(browser, style: str, body: str) -> None:
        page.write_text(BASE % (font, style, body), encoding="utf-8")
        browser.load(page)
        browser.evaluate("document.fonts.ready.then(() => 0)", await_promise=True)

    rules = "".join(f"@counter-style {name}{{{body}}}" for name, body in RULES.items())
    items = "".join(f"<li value={value}>x" for value in VALUES)
    with offsets.LinuxChrome(chrome) as browser:
        browser.client.command("Accessibility.enable")
        for name in [*NAMES, *RULES]:
            load(browser, rules, f"<ol style='list-style-type:{name}'>{items}</ol>")
            texts = tree_texts(browser, {"ListMarker"})
            if len(texts) != len(VALUES):
                raise RuntimeError(f"{name}: {len(texts)} markers for {len(VALUES)} items")
            result["styles"][name] = texts
        for name, (style, body) in CONTENTS.items():
            load(browser, style, body)
            result["contents"][name] = tree_texts(browser, {"ListMarker", "StaticText"})
        for name, text in WRAPS.items():
            for width in WIDTHS:
                load(browser, "p{margin:0;text-wrap:balance}", f"<p style='width:{width}px'>{text}")
                result["wraps"][f"{name}@{width}"] = browser.evaluate(LINES)[0]
        for name, content in PICTURES.items():
            load(browser, "b{display:inline-block;font-weight:400;line-height:20px}",
                 "<style>b::before{%s}</style><b></b>" % content)
            result["pictures"][name] = browser.evaluate(
                "(() => { const box = document.querySelector('b').getBoundingClientRect();"
                "return [box.width, box.height]; })()")
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-generated-lists-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP, no input, 1x, no network",
        "values": VALUES,
        "rules": RULES,
        "content_cases": {name: list(case) for name, case in CONTENTS.items()},
        "wrap_cases": WRAPS,
        "picture_cases": PICTURES,
        **first,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(document, indent=1, ensure_ascii=False)
    args.output.write_text(text + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
