#!/usr/bin/env python3
"""Capture inside list markers, `text-underline-position` and `content` on
elements in pinned Chromium 147.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_text_details_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP and writes
six groups, and some cases again at two device pixels to a CSS pixel. Rectangles are left, top, right and bottom.

`inside`: a list item whose marker is `inside`, in narrow boxes and in boxes as
wide as their content. For each, the rectangle of the item, those of each line
of its text, and the bounds of the red marker.

`underlines`: the bounds of the red underline of transparent text, the rows of
red in its middle column, and the rectangle of the text.

`raised`: the same for each kind of line, where a child of the decorated box is
raised or lowered by `vertical-align` or has another font size.

`vertical`: the same for underlines of vertical text.

`elements`: elements with `content: url()` of their own. For each, the
rectangles of the element and of its child, the bounds of the red picture, and
the nodes of the accessibility tree.

`boxes`: small pages (`text_details_boxes.py`). For each, the rectangles of
every element, with each text in a `span` of its own, and the bounds of what is
red: markers and lines.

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
import capture_generated_lists_oracle as lists  # noqa: E402
import capture_image_element_oracle as images  # noqa: E402
import capture_offset_metrics_oracle as offsets  # noqa: E402
import text_details_boxes as boxes  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/text-details-v1/chromium-linux.json"
RED = (255, 0, 0)
SMALL, TALL = lists.MARKER_PICTURES["small"], lists.MARKER_PICTURES["tall"]
UNSIZED, MISSING = lists.MARKER_PICTURES["unsized"], lists.MARKER_PICTURES["missing"]

# The marker `1. ` is 30px wide.
INSIDE_BASE = ("*{margin:0;padding:0}body{color:transparent}li::marker{color:red}"
               "ol{position:absolute;left:100px;top:40px;font:10px/10px Ahem;list-style:decimal inside}")
INSIDE = {
    "fits": ("ol{width:70px}", "<li>xxxx"),
    "too-long": ("ol{width:60px}", "<li>xxxx"),
    "too-long-everywhere": ("ol{width:60px}", "<li>xxxxxxxx"),
    "second-word": ("ol{width:60px}", "<li>xx xxxx"),
    "two-long-words": ("ol{width:60px}", "<li>xxxx xxxxx"),
    "marker-too-wide": ("ol{width:20px}", "<li>x"),
    "marker-just-fits": ("ol{width:25px}", "<li>x"),
    "no-width": ("ol{width:0}", "<li>x"),
    "nowrap": ("ol{width:60px;white-space:nowrap}", "<li>xxxx"),
    "pre": ("ol{width:60px;white-space:pre}", "<li>xxxx"),
    "pre-wrap": ("ol{width:60px;white-space:pre-wrap}", "<li>xxxx"),
    "anywhere": ("ol{width:60px;overflow-wrap:anywhere}", "<li>xxxx"),
    "anywhere-long": ("ol{width:60px;overflow-wrap:anywhere}", "<li>xxxxxxxx"),
    "break-word-long": ("ol{width:60px;overflow-wrap:break-word}", "<li>xxxxxxxx"),
    "break-all": ("ol{width:60px;word-break:break-all}", "<li>xxxxxxxx"),
    "in-inline": ("ol{width:60px}", "<li><b>xxxx</b>"),
    "in-padded-inline": ("ol{width:60px}b{padding-left:15px}", "<li><b>xx</b>"),
    "atomic": ("ol{width:60px}b{display:inline-block;width:40px;height:5px}", "<li><b></b>"),
    "atomic-fits": ("ol{width:60px}b{display:inline-block;width:30px;height:5px}", "<li><b></b>"),
    "center": ("ol{width:60px;text-align:center}", "<li>xxxx"),
    "right": ("ol{width:60px;text-align:right}", "<li>xxxx"),
    "justify": ("ol{width:60px;text-align:justify}", "<li>xxxx xx x"),
    "rtl": ("ol{width:60px;direction:rtl}", "<li>xxxx"),
    "indent": ("ol{width:60px;text-indent:10px}", "<li>xxx"),
    "indent-negative": ("ol{width:60px;text-indent:-10px}", "<li>xxxx"),
    "content-no-space": ("ol{width:60px}li::marker{content:'xxx'}", "<li>xxxx"),
    "content-space": ("ol{width:60px}li::marker{content:'xx '}", "<li>xxxx"),
    "content-picture": ("ol{width:60px}li::marker{content:%s}" % TALL, "<li>xxxx"),
    "string": ("ol{width:60px}li{list-style-type:'xxx'}", "<li>xxxx"),
    "disc": ("ol{width:45px}li{list-style-type:disc}", "<li>xxxx"),
    "image": ("ol{width:60px}li{list-style-image:%s}" % TALL, "<li>xxxx"),
    "image-fits": ("ol{width:80px}li{list-style-image:%s}" % TALL, "<li>xxxx"),
    "line-height": ("ol{width:60px;line-height:24px}", "<li>xxxx"),
    "clamp": ("ol{width:60px}li{overflow:hidden;text-overflow:ellipsis}", "<li>xxxx"),
    "block": ("ol{width:20px}", "<li><p>xxxx</p>"),
    "text-then-block": ("ol{width:60px}", "<li>xxxx<p>xx</p>"),
    "atomic-nowrap": ("ol{width:60px;white-space:nowrap}b{display:inline-block;width:40px;height:5px}",
                      "<li><b></b>"),
    "nowrap-inside": ("ol{width:60px}b{white-space:nowrap}", "<li><b>xx xx</b>"),
    "first-line": ("ol{width:60px}li::first-line{font-size:20px;line-height:20px}", "<li>xxxx"),
    "balance": ("ol{width:70px;text-wrap:balance}", "<li>xxxxx xx xx x"),
    "two-items": ("ol{width:60px}", "<li>xxxx<li>xxxx"),
}
# Boxes as wide as their content.
for name, rule in {"float": "li{float:left}", "min": "ol{width:min-content}", "max": "ol{width:max-content}",
                   "flex": "ol{display:flex}", "fit": "ol{width:fit-content}"}.items():
    for how, item in {"text": "<li>xxxx", "words": "<li>xx xxxx", "block": "<li><p>xxxx</p>",
                      "short-block": "<li><p>x</p>", "empty": "<li>", "break": "<li>x<br>xxxxx"}.items():
        INSIDE[f"{name}-{how}"] = (rule, item)
    INSIDE[f"{name}-image"] = (rule + "li{list-style-image:%s}" % TALL, "<li>xxxx")
    INSIDE[f"{name}-disc"] = (rule + "li{list-style-type:disc}", "<li>xxxx")
    INSIDE[f"{name}-outside"] = (rule + "li{list-style-position:outside}", "<li>xxxx")
    INSIDE[f"{name}-indent"] = (rule + "li{list-style:none;text-indent:15px}", "<li>xxxx")
    INSIDE[f"{name}-nowrap"] = (rule + "li{white-space:nowrap}", "<li>xx xxxx")
    INSIDE[f"{name}-negative-indent"] = (rule + "li{list-style:none;text-indent:-15px}", "<li>xxxx")
    INSIDE[f"{name}-hidden-indent"] = (rule + "li{list-style:none;text-indent:-999px}", "<li>xxxx")
    INSIDE[f"{name}-percent-indent"] = (rule + "li{list-style:none;text-indent:50%}", "<li>xxxx")
    INSIDE[f"{name}-indent-break"] = (rule + "li{list-style:none;text-indent:15px}", "<li>x<br>xxxx")
    INSIDE[f"{name}-indent-marker"] = (rule + "li{text-indent:15px}", "<li>xxxx")
    INSIDE[f"{name}-text-then-block"] = (rule, "<li>xxxx<p>xx</p>")
    INSIDE[f"{name}-block-then-text"] = (rule, "<li><p>xx</p>xxxx")
    INSIDE[f"{name}-string"] = (rule + "li{list-style-type:'xxx'}", "<li>xxxx")

UNDERLINE_BASE = ("*{margin:0;padding:0}body{color:transparent}"
                  "p{position:absolute;left:40px;top:40px;white-space:nowrap;font:20px/40px DejaVu;"
                  "text-decoration:underline red;text-decoration-skip-ink:none}")


def underline_cases() -> dict[str, tuple[str, str]]:
    cases = {}
    for position in ["auto", "under", "from-font", "left", "right", "under left"]:
        for font in ["13px/40px DejaVu", "16px/40px DejaVu", "20px/40px DejaVu", "37px/40px DejaVu",
                     "20px/normal DejaVu", "10px/40px Ahem", "20px/40px Ahem"]:
            for rule in ["", "text-decoration-thickness:1px", "text-decoration-thickness:5px",
                         "text-decoration-thickness:from-font", "text-underline-offset:3px",
                         "text-underline-offset:-2px", "text-underline-offset:25%"]:
                if position in ["left", "right", "under left"] and rule:
                    continue
                key = f"{position}|{font}|{rule}"
                cases[key] = (f"p{{font:{font};text-underline-position:{position};{rule}}}", "<p>xxxx")
        # Sizes that tell a font's em box from its ascent and descent.
        for size in ["12.5px", "25px", "29px", "42px"] if position == "under" else []:
            for rule in ["", "text-underline-offset:25%", "text-underline-offset:0.3px"]:
                cases[f"{position}|{size}/40px DejaVu|{rule}"] = (
                    f"p{{font:{size}/40px DejaVu;text-underline-position:{position};{rule}}}", "<p>xxxx")
        for style in ["double", "dotted", "dashed", "wavy"]:
            cases[f"{position}|{style}"] = (
                f"p{{text-decoration-style:{style};text-underline-position:{position}}}", "<p>xxxx")
        for mode in ["vertical-rl", "vertical-lr"]:
            for orientation in ["mixed", "upright"]:
                cases[f"{position}|{mode}-{orientation}"] = (
                    f"p{{writing-mode:{mode};text-orientation:{orientation};text-underline-position:{position}}}",
                    "<p>xxxx")
        cases[f"{position}|big-child"] = (
            f"p{{text-underline-position:{position}}}b{{font:40px/40px DejaVu}}", "<p>xx<b>xx</b>")
        cases[f"{position}|small-child"] = (
            f"p{{text-underline-position:{position}}}b{{font:10px/40px DejaVu}}", "<p><b>xxxx</b>")
        cases[f"{position}|raised-child"] = (
            f"p{{text-underline-position:{position}}}b{{font-weight:400;vertical-align:5px}}", "<p><b>xxxx</b>")
        cases[f"{position}|own-in-child"] = (
            f"b{{font-weight:400;text-underline-position:{position}}}", "<p><b>xxxx</b>")
    return cases


# `p` has the line, and `a` has it in the cases `link-*`.
RAISED_RULES = {
    "sub": "vertical-align:sub", "super": "vertical-align:super", "up": "vertical-align:5px",
    "down": "vertical-align:-5px", "percent": "vertical-align:25%", "middle": "vertical-align:middle",
    "text-top": "vertical-align:text-top", "text-bottom": "vertical-align:text-bottom",
    "top": "vertical-align:top", "bottom": "vertical-align:bottom",
    "sub-small": "vertical-align:sub;font-size:13px", "super-small": "vertical-align:super;font-size:13px",
    "middle-small": "vertical-align:middle;font-size:13px",
    "text-top-small": "vertical-align:text-top;font-size:13px",
    "small": "font-size:10px", "big": "font-size:32px",
    "top-short": "vertical-align:top;line-height:20px",
    "bottom-short": "vertical-align:bottom;line-height:20px",
    "top-tall": "vertical-align:top;line-height:60px",
    "bottom-tall": "vertical-align:bottom;line-height:60px",
    "top-padded": "vertical-align:top;padding:5px 0",
    "bottom-big": "vertical-align:bottom;font-size:32px;line-height:50px",
}


def raised_cases() -> dict[str, tuple[str, str]]:
    cases = {}
    for line in ["underline", "overline", "line-through"]:
        paragraph = f"p{{text-decoration-line:{line}}}"
        for name, rule in RAISED_RULES.items():
            style = f"{paragraph}b{{font-weight:400;{rule}}}"
            cases[f"{line}|{name}"] = (style, "<p>xx<b>xx</b>")
            cases[f"{line}|{name}-only"] = (style, "<p><b>xxxx</b>")
        cases[f"{line}|link-super"] = (
            f"p{{text-decoration:none}}a{{text-decoration:{line} red}}b{{font-weight:400;vertical-align:super}}",
            "<p>xx<a>xx<b>xx</b></a>")
        cases[f"{line}|super-link"] = (
            f"p{{text-decoration:none}}a{{text-decoration:{line} red}}b{{font-weight:400;vertical-align:super}}",
            "<p>xx<b>xx<a>xx</a></b>")
        cases[f"{line}|super-in-super"] = (
            f"{paragraph}b,i{{font-weight:400;font-style:normal;vertical-align:super}}", "<p>xx<b>xx<i>xx</i></b>")
    for position in ["under", "from-font"]:
        for name in ["sub", "super-small"]:
            cases[f"underline-{position}|{name}"] = (
                f"p{{text-underline-position:{position}}}b{{font-weight:400;{RAISED_RULES[name]}}}",
                "<p>xx<b>xx</b>")
    for style in ["double", "wavy"]:
        cases[f"underline-{style}|super"] = (
            f"p{{text-decoration-style:{style}}}b{{font-weight:400;vertical-align:super}}", "<p>xx<b>xx</b>")
    return cases


def vertical_cases() -> dict[str, tuple[str, str]]:
    cases = {}
    for position in ["auto", "under", "left", "right"]:
        for orientation in ["mixed", "upright"]:
            for font in ["16px/40px DejaVu", "37px/40px DejaVu", "20px/40px Ahem"]:
                for rule in ["", "text-decoration-thickness:1px", "text-decoration-thickness:5px",
                             "text-underline-offset:3px", "text-underline-offset:-2px"]:
                    cases[f"{position}|{orientation}|{font}|{rule}"] = (
                        f"p{{writing-mode:vertical-rl;text-orientation:{orientation};font:{font};"
                        f"text-underline-position:{position};{rule}}}", "<p>xxxx")
        for line in ["overline", "line-through"]:
            cases[f"{position}|{line}"] = (
                f"p{{writing-mode:vertical-rl;text-decoration-line:{line};text-underline-position:{position}}}",
                "<p>xxxx")
    return cases


SCALED_RAISED = ["|sub", "|super", "|middle", "|super-small", "|link-super"]
SCALED = ["|20px/40px DejaVu|", "|16px/40px DejaVu|", "|13px/40px DejaVu|text-underline-offset:3px", "|double"]

ELEMENT_BASE = ("*{margin:0;padding:0}body{color:transparent;font:10px/10px Ahem}"
                "main{display:block;position:absolute;left:100px;top:40px;width:100px}")
ELEMENTS = {
    "block": ("div{content:%s}" % SMALL, "<div>xx</div>"),
    "block-with-child": ("div{content:%s}" % SMALL, "<div><b>xx</b></div>"),
    "block-width": ("div{content:%s;width:30px}" % SMALL, "<div>xx</div>"),
    "block-height": ("div{content:%s;height:30px}" % SMALL, "<div>xx</div>"),
    "block-both": ("div{content:%s;width:30px;height:20px}" % SMALL, "<div>xx</div>"),
    "block-fit": ("div{content:%s;width:30px;height:20px;object-fit:contain}" % SMALL, "<div>xx</div>"),
    "block-padding": ("div{content:%s;padding:5px;border:2px solid blue}" % SMALL, "<div>xx</div>"),
    "block-unsized": ("div{content:%s}" % UNSIZED, "<div>xx</div>"),
    "block-missing": ("div{content:%s}" % MISSING, "<div><b>xx</b></div>"),
    "block-before": ("div{content:%s}div::before{content:'xxxx'}" % SMALL, "<div>xx</div>"),
    "block-alt": ("div{content:%s / 'words'}" % SMALL, "<div>xx</div>"),
    "block-two": ("div{content:%s %s}" % (SMALL, SMALL), "<div><b>xx</b></div>"),
    "block-text": ("div{content:'xxxx'}", "<div><b>xx</b></div>"),
    "block-picture-text": ("div{content:%s 'x'}" % SMALL, "<div><b>xx</b></div>"),
    "block-none": ("div{content:none}", "<div><b>xx</b></div>"),
    "block-gradient": ("div{content:linear-gradient(red,red)}", "<div><b>xx</b></div>"),
    "block-gradient-sized": ("div{content:linear-gradient(red,red);width:30px;height:20px}",
                             "<div><b>xx</b></div>"),
    "inline": ("span{content:%s}" % SMALL, "xx<span>xxx</span>"),
    "inline-width": ("span{content:%s;width:30px}" % SMALL, "xx<span>xxx</span>"),
    "flex": ("div{display:flex;content:%s}" % SMALL, "<div><b>xx</b></div>"),
    "flex-item": ("section{display:flex}div{content:%s}" % SMALL, "<section><div>xx</div></section>"),
    "heading": ("h1{content:%s}" % SMALL, "<h1>xx</h1>"),
    "img": ("img{content:%s}" % SMALL, "<img src='%s'>" % images.data(images.png(30, 20, (0, 0, 255)))),
    "img-alt": ("img{content:%s}" % SMALL,
                "<img alt='words' src='%s'>" % images.data(images.png(30, 20, (0, 0, 255)))),
    "img-sized": ("img{content:%s}" % SMALL,
                  "<img width=25 height=15 src='%s'>" % images.data(images.png(30, 20, (0, 0, 255)))),
    "img-no-source": ("img{content:%s}" % SMALL, "<img>"),
    "img-broken-source": ("img{content:%s}" % SMALL, "<img src='data:image/png;base64,AAAA'>"),
    "img-missing": ("img{content:%s}" % MISSING, "<img src='%s'>" % images.data(images.png(10, 10, RED))),
    "img-text": ("img{content:'xx'}", "<img src='%s'>" % images.data(images.png(10, 10, RED))),
    "button": ("button{content:%s}" % SMALL, "<button>xx</button>"),
}

PAGE = ("<!doctype html><meta charset=utf-8><style>@font-face{font-family:Ahem;src:url('%s')}"
        "@font-face{font-family:DejaVu;src:url('%s')}%s</style><body>%s")

RECTS = """(() => {
  const rect = box => [box.left, box.top, box.right, box.bottom];
  const box = document.querySelector(%s);
  const child = box.querySelector('b');
  const lines = [];
  const walker = document.createTreeWalker(box, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const range = document.createRange();
    range.selectNodeContents(node);
    lines.push(...[...range.getClientRects()].map(rect));
  }
  return {box: rect(box.getBoundingClientRect()),
          child: child && child.getClientRects().length ? rect(child.getBoundingClientRect()) : null,
          lines};
})()"""


# Puts each text in a `span` first.
ALL_RECTS = """(() => {
  const main = document.querySelector('main');
  const texts = [];
  const walker = document.createTreeWalker(main, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) texts.push(node);
  for (const text of texts) {
    const span = document.createElement('span');
    text.replaceWith(span);
    span.append(text);
  }
  return [...main.querySelectorAll('*')].map(element =>
    [element.localName, [...element.getClientRects()].map(box => [box.left, box.top, box.right, box.bottom])]);
})()"""


def red(browser) -> tuple[list[int] | None, list[int]]:
    """The bounds of what is red, and the first and last row of each stretch of
    red in the column in its middle."""
    clip = {"x": 0, "y": 0, "width": 300, "height": 160, "scale": 1}
    data = browser.client.command("Page.captureScreenshot", {"format": "png", "clip": clip})["data"]
    width, height, pixel = borders.read_png(base64.b64decode(data))
    found = [(x, y) for y in range(height) for x in range(width) if pixel(x, y) == RED]
    if not found:
        return None, []
    columns, rows = [x for x, _ in found], [y for _, y in found]
    bounds = [min(columns), min(rows), max(columns) + 1, max(rows) + 1]
    middle = (bounds[0] + bounds[2]) // 2
    # Red on white, by how much of the pixel is covered.
    shades = [255 - pixel(middle, y)[1] for y in range(height)]
    stretches = [[y, shade] for y, shade in enumerate(shades) if shade]
    return bounds, stretches


def nodes(browser) -> list[list[str]]:
    tree = browser.client.command("Accessibility.getFullAXTree")["nodes"]
    return [[node["role"]["value"], node.get("name", {}).get("value", "")] for node in tree
            if not node.get("ignored") and node["role"]["value"] not in ("RootWebArea", "InlineTextBox")]


def capture(chrome: Path, directory: Path) -> dict:
    fonts = [(ROOT / "crates/div-text/fonts" / name).as_uri() for name in ("Ahem.ttf", "DejaVuSans.ttf")]
    result = {"inside": {}, "underlines": {}, "scaled": {}, "raised": {}, "raised_scaled": {}, "vertical": {},
              "elements": {}, "boxes": {}}
    page = directory / "page.html"

    def load(browser, style: str, body: str) -> None:
        page.write_text(PAGE % (*fonts, style, body), encoding="utf-8")
        browser.load(page)
        browser.evaluate("document.fonts.ready.then(() => 0)", await_promise=True)

    def underline(browser, case) -> dict:
        load(browser, UNDERLINE_BASE + case[0], case[1])
        bounds, rows = red(browser)
        rects = browser.evaluate(RECTS % "'p'")
        return {"red": bounds, "rows": rows, "text": rects["lines"]}

    with offsets.LinuxChrome(chrome) as browser:
        browser.client.command("Accessibility.enable")
        for name, (style, body) in INSIDE.items():
            load(browser, INSIDE_BASE + style, f"<ol>{body}</ol>")
            rects = browser.evaluate(RECTS % "'li'")
            result["inside"][name] = {"item": rects["box"], "lines": rects["lines"],
                                      "child": rects["child"], "marker": red(browser)[0]}
        for name, case in underline_cases().items():
            result["underlines"][name] = underline(browser, case)
        for name, case in raised_cases().items():
            result["raised"][name] = underline(browser, case)
        for name, case in vertical_cases().items():
            result["vertical"][name] = underline(browser, case)
        for name, (style, body) in ELEMENTS.items():
            load(browser, ELEMENT_BASE + style, f"<main>{body}</main>")
            rects = browser.evaluate(RECTS % json.dumps(style.split("{")[0].split("}")[-1]
                                                        if name != "flex-item" else "div"))
            result["elements"][name] = {"box": rects["box"], "child": rects["child"],
                                        "picture": red(browser)[0], "tree": nodes(browser)}
        for name, (style, body) in boxes.CASES.items():
            load(browser, boxes.BASE + style, f"<main>{body}</main>")
            result["boxes"][name] = {"rects": browser.evaluate(ALL_RECTS), "red": red(browser)[0]}
    with offsets.LinuxChrome(chrome, scale=2.0) as browser:
        for name, case in underline_cases().items():
            if any(name.endswith(end) for end in SCALED):
                result["scaled"][name] = underline(browser, case)
        for name, case in raised_cases().items():
            if any(name.endswith(end) for end in SCALED_RAISED):
                result["raised_scaled"][name] = underline(browser, case)
    return result


def written(document: dict) -> str:
    """One line for each case."""
    def line(value) -> str:
        return json.dumps(value, ensure_ascii=False)

    parts = []
    for key, value in document.items():
        if isinstance(value, dict):
            cases = ",\n".join(f"  {line(name)}: {line(case)}" for name, case in value.items())
            value = f"{{\n{cases}\n }}"
        else:
            value = line(value)
        parts.append(f" {line(key)}: {value}")
    return "{\n" + ",\n".join(parts) + "\n}\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    arguments = parser.parse_args()
    runs = []
    for _ in range(2):
        with tempfile.TemporaryDirectory() as directory:
            runs.append(capture(arguments.chrome, Path(directory)))
    if runs[0] != runs[1]:
        raise SystemExit("two runs differ")
    document = {
        "chromium": "147.0.7727.50",
        "platform": offsets.mac_chrome.PLATFORM,
        "method": "headless CDP at 1x and 2x, no network; bundled Ahem and DejaVu Sans",
        "inside_base": INSIDE_BASE, "inside_cases": INSIDE,
        "underline_base": UNDERLINE_BASE, "underline_cases": underline_cases(),
        "raised_cases": raised_cases(), "vertical_cases": vertical_cases(),
        "box_base": boxes.BASE, "box_cases": boxes.CASES,
        "element_base": ELEMENT_BASE, "element_cases": ELEMENTS,
        **runs[0],
    }
    arguments.output.parent.mkdir(parents=True, exist_ok=True)
    arguments.output.write_text(written(document), encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
