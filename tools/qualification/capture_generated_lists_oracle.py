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

`markers`: for list items with `list-style-image` or a picture in the `content`
of `::marker`, the bounds of the red picture in a screenshot, and the client
rectangles of the item and of its text. The numbers are left, top, right and
bottom. `scaled` is the same for some of the cases on a display with two device
pixels to a CSS pixel; the picture is in device pixels.

`numbers`: the value of the counter `list-item` at every item of small lists, as
the plain marker, `::marker { content }` and `li::before` write it. A counter
style with one more letter for each number makes it the distance of the item's
text from the item's edge.

All text is set in Ahem, so that a line holds the same words on every system.

The capture runs twice and the two runs must match.
"""

from __future__ import annotations

import argparse
import base64
import json
from pathlib import Path
import sys
import tempfile

# `python -I` leaves the script's directory off the path.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_collapsed_borders_oracle as borders  # noqa: E402
import capture_image_element_oracle as images  # noqa: E402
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
          3999, 4000, 6000, 9999, 10000, 10999, 11000, 15016, 19999, 20000, 99999, 100000, 110000,
          120304, 999000, 999999, 1000000, 1000010, 10000000, 78010092, 99990000, 99999999, 100000000,
          100010000, 123456789, 2147483647, -100000, -123456789]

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
    "marker-image": ("li::marker{content:url('data:image/svg+xml,<svg/>') 'x '}", "<ul><li>a</ul>"),
    "list-style-image": ("ol{list-style-image:linear-gradient(red,red)}", "<ol><li>a</ol>"),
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
WIDTHS = [150, 200, 260, 330, 420]

PICTURE = ("data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='30' height='12'>"
           "<rect width='30' height='12'/></svg>")
PICTURES = {
    "alone": f'content:url("{PICTURE}")',
    "between": f'content:"a" url("{PICTURE}") "b"',
    "sized": f'content:url("{PICTURE}");width:99px;height:99px',
    "missing": 'content:url("data:image/png;base64,AAAA")',
}

RED = (255, 0, 0)
MARKER_PICTURES = {
    "small": 'url("%s")' % images.data(images.png(10, 10, RED)),
    "wide": 'url("%s")' % images.data(images.png(17, 12, RED)),
    "tall": 'url("%s")' % images.data(images.png(30, 41, RED)),
    "vector": ('url("data:image/svg+xml,<svg xmlns=\'http://www.w3.org/2000/svg\' width=\'14\' '
               'height=\'9\'><rect width=\'14\' height=\'9\' fill=\'red\'/></svg>")'),
    "unsized": ('url("data:image/svg+xml,<svg xmlns=\'http://www.w3.org/2000/svg\' '
                'viewBox=\'0 0 2 1\'><rect width=\'2\' height=\'1\' fill=\'red\'/></svg>")'),
    "gradient": "linear-gradient(red,red)",
    "missing": 'url("data:image/png;base64,AAAA")',
}
FONTS = ["10px/10px", "16px/20px", "20px/50px", "16px/normal"]


def marker_cases() -> dict[str, tuple[str, str]]:
    """The rules and the item of every case of `markers`."""
    cases = {}
    for name, picture in MARKER_PICTURES.items():
        for how, rule in [("image", "li{list-style-image:%s}"), ("content", "li::marker{content:%s}")]:
            for position in ["outside", "inside"]:
                for direction in ["ltr", "rtl"]:
                    for font in FONTS:
                        style = (rule % picture + "ol{list-style-position:%s;direction:%s;font:%s Ahem}"
                                 % (position, direction, font))
                        cases[f"{name}-{how}-{position}-{direction}-{font}"] = (style, "<li>xx")
    small, tall = MARKER_PICTURES["small"], MARKER_PICTURES["tall"]
    font = "ol{font:16px/20px Ahem}"
    cases |= {
        "type-none": (font + "li{list-style:none %s}" % small, "<li>xx"),
        "type-square": (font + "li{list-style:square inside %s}" % small, "<li>xx"),
        "content-beats-image": (font + "li{list-style:inside %s}li::marker{content:'x'}" % tall, "<li>xx"),
        "content-none": (font + "li{list-style:%s}li::marker{content:none}" % small, "<li>xx"),
        "content-text-after": (font + "li{list-style:inside}li::marker{content:%s 'x'}" % small, "<li>xx"),
        "content-text-before": (font + "li{list-style:inside}li::marker{content:'x' %s}" % small, "<li>xx"),
        "content-two-outside": (font + "li::marker{content:%s 'x' %s}" % (small, small), "<li>xx"),
        "marker-font": (font + "li{list-style:inside %s}li::marker{font-size:40px}" % small, "<li>xx"),
        "padded": (font + "li{list-style-image:%s;padding:7px;border:3px solid}" % small, "<li>xx"),
        "two-lines": (font + "li{list-style:inside %s}" % small, "<li>xx xx xx"),
        "empty-outside": (font + "li{list-style-image:%s}" % tall, "<li>"),
        "empty-inside": (font + "li{list-style:inside %s}" % tall, "<li>"),
        "block-child-outside": (font + "li{list-style-image:%s}" % small, "<li><p>xx</p>"),
        "block-child-inside": (font + "li{list-style:inside %s}" % small, "<li><p>xx</p>"),
        "tall-block-child-outside": (font + "li{list-style-image:%s}" % tall, "<li><p>xx</p>"),
        "tall-block-child-inside": (font + "li{list-style:inside %s}" % tall, "<li><p>xx</p>"),
        "tall-nested": (font + "li{list-style-image:%s}" % tall, "<li><div><p>xx</p><p>xx</p></div>"),
        "tall-child-padding": (font + "li{list-style-image:%s}p{padding-top:10px}" % tall, "<li><p>xx</p>"),
        "tall-child-margin": (font + "li{list-style-image:%s}p{margin-top:10px}" % tall, "<li><p>xx</p>"),
        "tall-child-margin-barrier": (font + "li{list-style-image:%s;padding:7px}p{margin-top:10px}" % tall,
                                      "<li><p>xx</p>"),
        "tall-child-height": (font + "li{list-style-image:%s;height:30px}" % tall, "<li><p>xx</p>"),
        "small-child-line": ("ol{font:16px/40px Ahem}p{line-height:10px}", "<li><p>xx</p>"),
        "small-child-font": ("ol{font:20px/30px Ahem}p{font:10px/10px Ahem}", "<li><p>xx</p>"),
        "small-child-two": ("ol{font:20px/30px Ahem}p{font:10px/10px Ahem}", "<li><p>xx</p><p>xx</p>"),
        "small-child-disc": ("ol{font:20px/30px Ahem;list-style-type:disc}p{font:10px/10px Ahem}",
                             "<li><p>xx</p>"),
        "small-child-float": ("ol{font:20px/30px Ahem}p{font:10px/10px Ahem}b{float:right}",
                              "<li><b>x</b><p>xx</p>"),
        "no-line-child": ("ol{font:20px/30px Ahem}p{height:5px}", "<li><p></p>"),
        "tall-content-block": (font + "li::marker{content:%s}" % tall, "<li><p>xx</p>"),
        "tall-text-then-block": (font + "li{list-style-image:%s}" % tall, "<li>xx<p>xx</p>"),
        "tall-two-lines": (font + "li{list-style-image:%s}" % tall, "<li>xx xx xx"),
        "big-text": (font + "li{list-style-image:%s}b{font-size:40px;line-height:44px}" % small, "<li><b>xx</b>"),
    }
    for position in ["outside", "inside"]:
        for font in ["16px/20px", "16px/normal", "16px/1.5"]:
            for size in [8, 24, 40]:
                rule = ("ol{list-style-position:%s;font:%s Ahem}li::marker{font-size:%dpx;color:red}"
                        % (position, font, size))
                cases[f"text-{size}-{position}-{font}"] = (rule, "<li>xx")
                cases[f"text-{size}-{position}-{font}-block"] = (rule, "<li><p>xx</p>")
    return cases


SCALED = [f"{picture}-image-{position}-ltr-{font}" for picture in ["small", "tall", "vector", "gradient"]
          for position in ["outside", "inside"] for font in ["10px/10px", "20px/50px"]]
SCALED += ["block-child-outside", "tall-block-child-outside", "type-square"]

# From -9 on, every number has one more letter.
BARS = "@counter-style bars{system:fixed -9;suffix:'';symbols:%s}" % " ".join("x" * n for n in range(1, 50))
NUMBER_STYLES = {
    "plain": "li{list-style:bars inside}",
    "marker": "li{list-style:bars inside}li::marker{content:counter(list-item,bars)}",
    "before": "li{list-style:none}li::before{content:counter(list-item,bars)}",
}
NUMBERS = {
    "ordered": ("", "<ol><li>x<li>x</ol>"),
    "unordered": ("", "<ul><li>x<li>x</ul>"),
    "start-value": ("", "<ol start=3><li>x<li value=7>x<li>x</ol>"),
    "reversed": ("", "<ol reversed><li>x<li>x<li>x</ol>"),
    "reversed-start": ("", "<ol reversed start=5><li>x<li value=9>x<li>x</ol>"),
    "nested": ("", "<ol><li>x<ol start=5><li>x<li>x</ol><li>x</ol>"),
    "hidden-item": ("", "<ol><li>x<li style='display:none'>x<li>x</ol>"),
    "own-increment": ("li{counter-increment:list-item 2}", "<ol><li>x<li>x</ol>"),
    "increment-zero": ("li{counter-increment:list-item 0}", "<ol start=4><li>x<li>x</ol>"),
    "increment-other": ("li{counter-increment:other 3}", "<ol><li>x<li>x</ol>"),
    "increment-reversed": ("li{counter-increment:list-item 2}", "<ol reversed start=8><li>x<li>x</ol>"),
    "increment-value": ("li{counter-increment:list-item 2}", "<ol><li>x<li value=7>x<li>x</ol>"),
    "increment-one-item": ("li:nth-child(2){counter-increment:list-item 5}", "<ol><li>x<li>x<li>x</ol>"),
    "reset": ("ol{counter-reset:list-item 4}", "<ol><li>x<li>x</ol>"),
    "reset-start": ("ol{counter-reset:list-item 4}", "<ol start=9><li>x<li>x</ol>"),
    "reset-other": ("ol{counter-reset:other 4}", "<ol><li>x<li>x</ol>"),
    "reset-item": ("li:nth-child(2){counter-reset:list-item 7}", "<ol><li>x<li>x<li>x</ol>"),
    "set": ("li:nth-child(2){counter-set:list-item 9}", "<ol><li>x<li>x<li>x</ol>"),
    "set-value": ("li:nth-child(2){counter-set:list-item 9}", "<ol><li>x<li value=5>x<li>x</ol>"),
    "increment-elsewhere": ("b{counter-increment:list-item 3}", "<ol><li>x<b></b><li>x</ol>"),
    "no-list": ("div{display:list-item}", "<section><div class=li>x</div><div class=li>x</div></section>"),
}

# The value that each item's text shows.
NUMBER_VALUES = """[...document.querySelectorAll('li, .li')].map(item => {
  const range = document.createRange();
  range.selectNodeContents(item.firstChild);
  const text = range.getClientRects()[0];
  return text ? Math.round((text.left - item.getBoundingClientRect().left) / 10) - 10 : null;
})"""

BASE = ("<!doctype html><meta charset=utf-8><style>@font-face{font-family:Ahem;src:url('%s')}"
        "body{margin:8px;font:10px/10px Ahem}%s</style><body>%s")

# The lists of `markers` stand at 100px, 40px and are 100px wide. Their text is
# transparent, so that its edges do not cover a picture beside it.
MARKER_BASE = ("*{margin:0;padding:0}body{color:transparent}"
               "ol{position:absolute;left:100px;top:40px;width:100px}")

MARKER_BOXES = """(() => {
  const rect = box => [box.left, box.top, box.right, box.bottom];
  const item = document.querySelector('li');
  const range = document.createRange();
  range.selectNodeContents(item);
  return {item: rect(item.getBoundingClientRect()),
          text: item.textContent ? rect(range.getClientRects()[0]) : null};
})()"""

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


def red_bounds(browser) -> list[int] | None:
    """The bounds of what is red in the page's top left corner."""
    clip = {"x": 0, "y": 0, "width": 300, "height": 160, "scale": 1}
    data = browser.client.command("Page.captureScreenshot", {"format": "png", "clip": clip})["data"]
    width, height, pixel = borders.read_png(base64.b64decode(data))
    red = [(x, y) for y in range(height) for x in range(width) if pixel(x, y) == RED]
    if not red:
        return None
    columns, rows = [x for x, _ in red], [y for _, y in red]
    return [min(columns), min(rows), max(columns) + 1, max(rows) + 1]


def capture(chrome: Path, directory: Path) -> dict:
    font = (ROOT / "crates/div-text/fonts/Ahem.ttf").as_uri()
    result = {"styles": {}, "contents": {}, "wraps": {}, "pictures": {}, "markers": {},
              "scaled": {}, "numbers": {}}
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
            load(browser, "b{display:inline-block;font-weight:400}",
                 "<style>b::before{%s}</style><b></b>" % content)
            result["pictures"][name] = browser.evaluate(
                "(() => { const box = document.querySelector('b').getBoundingClientRect();"
                "return [box.width, box.height]; })()")
        for name, (style, body) in marker_cases().items():
            load(browser, MARKER_BASE + style, f"<ol>{body}</ol>")
            result["markers"][name] = {"picture": red_bounds(browser), **browser.evaluate(MARKER_BOXES)}
        for name, (style, body) in NUMBERS.items():
            for how, shown in NUMBER_STYLES.items():
                shown = shown if name != "no-list" else shown.replace("li{", ".li{").replace("li::", ".li::")
                load(browser, "body,ol,ul{margin:0;padding:0}" + BARS + shown + style, body)
                result["numbers"].setdefault(name, {})[how] = browser.evaluate(NUMBER_VALUES)
    with offsets.LinuxChrome(chrome, scale=2.0) as browser:
        for name, (style, body) in marker_cases().items():
            if name in SCALED:
                load(browser, MARKER_BASE + style, f"<ol>{body}</ol>")
                result["scaled"][name] = {"picture": red_bounds(browser),
                                          **browser.evaluate(MARKER_BOXES)}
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
        "number_cases": {name: list(case) for name, case in NUMBERS.items()},
        "marker_base": MARKER_BASE,
        "marker_cases": {name: list(case) for name, case in marker_cases().items()},
        **first,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(document, indent=1, ensure_ascii=False)
    args.output.write_text(text + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
