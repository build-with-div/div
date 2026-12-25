#!/usr/bin/env python3
"""Record how pinned Chromium 147 limits and sizes text.

Five parts, all in `tests/fidelity/fixtures/text-limits-v1/chromium-linux.json`:

- `supports`: which values Chromium accepts for `-webkit-line-clamp`,
  `line-clamp`, `text-overflow`, `field-sizing` and `text-wrap`, and what they
  compute to;
- `layouts`: small documents with line clamps, ellipses and controls with
  `field-sizing: content`. For each it records the boxes of the elements that
  have an id, and where there is ink on the listed pixel rows or columns;
- `wraps`: paragraphs whose words are spans, and the first word of every line
  under each `text-wrap-style`;
- `textarea`: what a script reads from a `<textarea>` while its text, its value
  and its form change.

The text is set in Ahem, whose glyphs are filled squares, so a pixel row shows
exactly which characters and which ellipsis were painted. The paragraphs also
use DejaVu Sans. Both are the files under `crates/div-text/fonts`.

The native test `crates/divui/tests/text_limits_oracle.rs` builds the same
documents. Chromium is the oracle only: none of its source is read. The script
runs the pinned Linux Chromium (pass it with --chrome) the way
`capture_document_root_oracle.py` does.
"""

from __future__ import annotations

import argparse
import base64
import io
import json
import os
from pathlib import Path
import random
import sys
import tempfile

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_document_root_oracle as root_oracle  # noqa: E402

FIXTURES = root_oracle.ROOT / "tests/fidelity/fixtures/text-limits-v1"
FONTS = {"Ahem": "Ahem.ttf", "DejaVu Sans": "DejaVuSans.ttf"}
BODY = "margin: 0; font: 10px/10px Ahem; color: black; background: white"

SUPPORTS = [
    ("line-clamp", ["none", "3", "auto"]),
    ("-webkit-line-clamp", ["none", "3", "1", "0", "-1", "2.5", "auto", "calc(1 + 1)", "3 'x'"]),
    ("-webkit-box-orient", ["horizontal", "vertical", "inline-axis", "block-axis", "row"]),
    ("webkit-box-orient", ["vertical"]),
    ("display", ["-webkit-box", "-webkit-inline-box", "-webkit-flex", "-webkit-inline-flex"]),
    ("text-overflow", ["clip", "ellipsis", "clip ellipsis", "'-'", "fade"]),
    ("field-sizing", ["fixed", "content", "auto"]),
    ("text-wrap-style", ["auto", "balance", "pretty", "stable", "avoid-orphans"]),
    ("text-wrap-mode", ["wrap", "nowrap", "balance"]),
    ("text-wrap", ["wrap", "nowrap", "balance", "pretty", "stable", "nowrap balance"]),
]

LONG = "aaa bbb ccc ddd eee fff ggg hhh iii jjj kkk"
CLAMP = "display: -webkit-box; -webkit-box-orient: vertical; overflow: hidden; width: 100px; "
DOTS = "overflow: hidden; white-space: nowrap; text-overflow: ellipsis; "
CONTENT = "field-sizing: content; font: 10px/10px Ahem; "


def box(style: str, *children, tag: str = "div", id: str | None = "t", **attributes):
    """An element: [tag, attributes, children]; a string is a text node."""
    result = {"style": style} if style else {}
    if id:
        result["id"] = id
    result.update({name.replace("_", "-"): value for name, value in attributes.items()})
    return [tag, result, list(children)]


def span(style: str, *children, **attributes):
    return box(style, *children, tag="span", id=None, **attributes)


def layouts() -> dict[str, dict]:
    cases: dict[str, dict] = {}

    def add(name: str, *children, rows=(), columns=()):
        if name in cases:
            raise SystemExit(f"{name} repeats")
        cases[name] = {"children": list(children), "rows": list(rows), "columns": list(columns)}

    lines = [5, 15, 25, 35, 45, 55]
    after = box("height: 10px; background: black; width: 7px", id="after")
    for count in (1, 2, 3, 9):
        add(f"clamp-{count}", box(CLAMP + f"-webkit-line-clamp: {count}", LONG), after, rows=lines)
    add("clamp-none", box(CLAMP + "-webkit-line-clamp: none", LONG), after, rows=lines)
    add("clamp-exact", box(CLAMP + "-webkit-line-clamp: 2", "aaa bbb ccc ddd"), after, rows=lines)
    add("clamp-horizontal", box(CLAMP + "-webkit-box-orient: horizontal; -webkit-line-clamp: 2", LONG), after, rows=lines)
    add("clamp-block", box(CLAMP + "display: block; -webkit-line-clamp: 2", LONG), after, rows=lines)
    add("clamp-flow-root", box(CLAMP + "display: flow-root; -webkit-line-clamp: 2", LONG), after, rows=lines)
    add("clamp-flex", box(CLAMP + "display: flex; -webkit-line-clamp: 1", LONG), after, rows=lines)
    add("clamp-block-axis", box(CLAMP + "-webkit-box-orient: block-axis; -webkit-line-clamp: 2", LONG), after, rows=lines)
    add("clamp-inline-box", "xx", box(CLAMP + "display: -webkit-inline-box; -webkit-line-clamp: 2", LONG), "yy", rows=lines)
    add("clamp-visible", box(CLAMP + "overflow: visible; -webkit-line-clamp: 2", LONG), after, rows=lines)
    add("clamp-inline-children",
        box(CLAMP + "-webkit-line-clamp: 2", "aa ", span("color: rgb(40, 40, 40)", "bbb ccc ddd eee"), " fff ggg hhh"),
        after, rows=lines)
    add("clamp-block-children",
        box(CLAMP + "-webkit-line-clamp: 3", box("", "aaa bbb ccc ddd", id="p1"), box("", LONG, id="p2"), box("", "zzz", id="p3")),
        after, rows=lines)
    add("clamp-block-margins",
        box(CLAMP + "-webkit-line-clamp: 3", box("margin: 10px 0", "aaa bbb ccc ddd", id="p1"), box("margin: 10px 0", LONG, id="p2")),
        after, rows=lines + [65, 75])
    add("clamp-padding", box(CLAMP + "-webkit-line-clamp: 2; padding: 5px; border: 1px solid white", LONG), after, rows=[11, 21, 31])
    add("clamp-long-word", box(CLAMP + "-webkit-line-clamp: 2; overflow-wrap: break-word", "abcdefghijklmnopqrstuvwxyzabcdef"), after, rows=lines)
    add("clamp-break", box(CLAMP + "-webkit-line-clamp: 2", "aaa", ["br", {}, []], "bbb", ["br", {}, []], "ccc"), after, rows=lines)
    add("clamp-pre", box(CLAMP + "-webkit-line-clamp: 2; white-space: pre-wrap", "aa\nbb\ncc"), after, rows=lines)
    add("clamp-rtl", box(CLAMP + "-webkit-line-clamp: 2; direction: rtl", LONG), after, rows=lines)
    add("clamp-height", box(CLAMP + "-webkit-line-clamp: 3; height: 15px", LONG), after, rows=lines)
    add("clamp-min-height", box(CLAMP + "-webkit-line-clamp: 1; min-height: 16px", LONG), after, rows=lines)
    add("clamp-in-grid",
        box("display: grid; grid-template-columns: 20px 1fr; width: 120px",
            box("width: 20px; height: 5px", id="icon"),
            box("display: -webkit-box; -webkit-box-orient: vertical; overflow: hidden; -webkit-line-clamp: 1; grid-column-start: 2", LONG),
            box("grid-column-start: 2", "dd", id="after")),
        rows=lines)
    add("clamp-in-flex-column",
        box("display: flex; flex-direction: column; width: 100px",
            box("display: -webkit-box; -webkit-box-orient: vertical; overflow: hidden; -webkit-line-clamp: 2", LONG),
            box("", "dd", id="after"), id="flex"),
        rows=lines)
    add("clamp-in-flex-row",
        box("display: flex; width: 100px",
            box("display: -webkit-box; -webkit-box-orient: vertical; overflow: hidden; -webkit-line-clamp: 2; min-width: 0", LONG),
            box("flex: none", "dd", id="after"), id="flex"),
        rows=lines)
    add("clamp-nowrap", box(CLAMP + "-webkit-line-clamp: 1; white-space: nowrap; text-overflow: ellipsis", LONG), after, rows=lines)
    add("clamp-balance", box(CLAMP + "-webkit-line-clamp: 2; text-wrap: balance", "aaa bbb ccc ddd"), after, rows=lines)
    add("clamp-absolute", box("position: relative; height: 40px", box(CLAMP + "position: absolute; -webkit-line-clamp: 2", LONG), id="outer"), rows=lines)
    add("clamp-float", box(CLAMP + "float: left; -webkit-line-clamp: 2", LONG), box("", "zz", id="after"), rows=lines)
    add("box-vertical",
        box("display: -webkit-box; -webkit-box-orient: vertical; width: 100px", box("", "aa", id="p1"), box("", "bb", id="p2")), after, rows=lines)
    add("box-horizontal", box("display: -webkit-box; width: 100px", box("", "aa", id="p1"), box("", "bb", id="p2")), after, rows=lines)
    add("box-text", box("display: -webkit-box; width: 100px", LONG), after, rows=lines)
    add("box-inline", "xx", box("display: -webkit-inline-box", box("", "aa", id="p1"), box("", "bb", id="p2")), "yy", rows=lines)
    add("box-ignores-flex",
        box("display: -webkit-box; flex-direction: column; flex-wrap: wrap; width: 100px", box("", "aa", id="p1"), box("", "bb", id="p2")), after, rows=lines)

    word = "abcdefghijklmnop"
    add("dots-ltr", box(DOTS + "width: 75px", word), rows=[5])
    add("dots-exact", box(DOTS + "width: 160px", word), rows=[5])
    add("dots-one-less", box(DOTS + "width: 159px", word), rows=[5])
    add("dots-rtl", box(DOTS + "width: 75px; direction: rtl", word), rows=[5])
    add("dots-clip", box(DOTS + "width: 75px; overflow: clip", word), rows=[5])
    add("dots-visible", box(DOTS + "width: 75px; overflow: visible", word), rows=[5])
    add("dots-overflow-x", box(DOTS + "width: 75px; overflow: auto; height: 40px", word), rows=[5])
    for width in (4, 10, 14, 20):
        add(f"dots-narrow-{width}", box(DOTS + f"width: {width}px", word), rows=[5])
    add("dots-words", box(DOTS + "width: 75px", LONG), rows=[5])
    add("dots-word-end", box(DOTS + "width: 85px", LONG), rows=[5])
    add("dots-spans", box(DOTS + "width: 75px", "ab", span("color: rgb(40, 40, 40)", "cdef"), "ghijkl"), rows=[5])
    add("dots-span-padding", box(DOTS + "width: 75px", "ab", span("padding: 0 8px", "cdef"), "ghijkl"), rows=[5])
    add("dots-span-whole", box(DOTS + "width: 75px", span("", word)), rows=[5])
    add("dots-atomic", box(DOTS + "width: 75px", "abcd", box("display: inline-block; width: 40px; height: 10px; background: black", id="p1"), "ef"), rows=[2, 8])
    add("dots-atomic-first", box(DOTS + "width: 35px", box("display: inline-block; width: 40px; height: 10px; background: black", id="p1"), "ef"), rows=[2, 8])
    add("dots-padding", box(DOTS + "width: 75px; padding: 0 10px", word), rows=[5])
    add("dots-center", box(DOTS + "width: 75px; text-align: center", word), rows=[5])
    add("dots-right", box(DOTS + "width: 75px; text-align: right", word), rows=[5])
    add("dots-indent", box(DOTS + "width: 75px; text-indent: 12px", word), rows=[5])
    add("dots-pre", box(DOTS + "width: 75px; white-space: pre", word + "\nabc\n" + word), rows=[5, 15, 25])
    add("dots-normal", box(DOTS + "width: 75px; white-space: normal", "ab " + word + " cd"), rows=[5, 15, 25])
    add("dots-block-child", box(DOTS + "width: 75px", box("", word, id="p1")), rows=[5])
    add("dots-flex", box(DOTS + "width: 75px; display: flex", word), rows=[5])
    add("dots-flex-item", box("display: flex; width: 75px", box(DOTS + "min-width: 0", word, id="p1"), box("flex: none", "zz", id="p2")), rows=[5])
    add("dots-inline-block", "x", box(DOTS + "max-width: 75px; display: inline-block", word), "y", rows=[5, 10])
    add("dots-grid-item", box("display: grid; width: 75px", box(DOTS, word, id="p1")), rows=[5])
    for mode in ("vertical-rl", "vertical-lr", "sideways-rl", "sideways-lr"):
        for direction in ("ltr", "rtl"):
            add(f"dots-{mode}-{direction}", box(DOTS + f"height: 75px; width: 10px; writing-mode: {mode}; direction: {direction}", word), columns=[5])
    add("clamp-vertical-rl",
        box("display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; overflow: hidden; height: 100px; writing-mode: vertical-rl", LONG),
        columns=[5, 15, 25])
    add("dots-input", box(DOTS + "font: 10px/10px Ahem; width: 75px; padding: 0; border: 0", tag="input", value=word), rows=[5])
    add("dots-placeholder", box(DOTS + "font: 10px/10px Ahem; width: 75px; padding: 0; border: 0", tag="input", placeholder=word), rows=[5])
    add("dots-button", box(DOTS + "font: 10px/10px Ahem; width: 75px; padding: 0; border: 0", word, tag="button"), rows=[5])

    def field(name: str, style: str, tag: str = "input", text: str | None = None, **attributes):
        children = [] if text is None else [text]
        add(name, box("display: flex; align-items: flex-start; width: 300px", box(CONTENT + style, *children, tag=tag, **attributes), id="row"))

    bare = "padding: 0; border: 0; "
    field("field-input-empty", bare)
    field("field-input-value", bare, value="abcde")
    field("field-input-placeholder", bare, placeholder="abcdefgh")
    field("field-input-value-placeholder", bare, value="abc", placeholder="abcdefgh")
    field("field-input-size", bare, value="abc", size="30")
    field("field-input-padding", "padding: 4px 12px; border: 1px solid black", value="abcde")
    field("field-input-border-box", "padding: 4px 12px; border: 1px solid black; box-sizing: border-box", value="abcde")
    field("field-input-min", bare + "min-width: 80px", value="abc")
    field("field-input-max", bare + "max-width: 80px", value="abcdefghijklmnop")
    field("field-input-width", bare + "width: 100%", value="abc")
    field("field-input-password", bare, type="password", value="abcde")
    field("field-input-email", bare, type="email", value="abcde")
    field("field-input-number", bare, type="number", value="12345")
    field("field-input-spaces", bare, value="a  b ")
    field("field-textarea-empty", bare, "textarea")
    field("field-textarea-one", bare, "textarea", "abcde")
    field("field-textarea-lines", bare, "textarea", "abcde\nab\nabcdefg")
    field("field-textarea-last-newline", bare, "textarea", "abcde\n")
    field("field-textarea-placeholder", bare, "textarea", placeholder="abcdefgh")
    field("field-textarea-short-placeholder", bare, "textarea", "abc", placeholder="abcdefgh")
    field("field-textarea-rows", bare, "textarea", "abc", rows="4", cols="10")
    field("field-textarea-width", bare + "width: 100px", "textarea", LONG)
    field("field-textarea-max-width", bare + "max-width: 100px", "textarea", LONG)
    field("field-textarea-full", "width: 100%; min-height: 64px; padding: 8px 12px; border: 1px solid black; box-sizing: border-box", "textarea", "abc")
    field("field-textarea-grown", "width: 100%; min-height: 64px; padding: 8px 12px; border: 1px solid black; box-sizing: border-box", "textarea", "a\nb\nc\nd\ne\nf\ng")
    field("field-textarea-max-height", bare + "width: 100px; max-height: 35px", "textarea", LONG)
    field("field-textarea-height", bare + "width: 100px; height: 25px", "textarea", LONG)
    field("field-textarea-nowrap", bare, "textarea", "aaaa bbbb cccc dddd eeee ffff gggg hhhh iiii", wrap="off")
    add("field-block-input", box(CONTENT + "display: block; padding: 0; border: 0", tag="input", value="abcde"))
    add("field-block-textarea", box(CONTENT + "display: block; padding: 0; border: 0", "abcde\nabc", tag="textarea"))
    add("field-fixed-textarea", box("field-sizing: fixed; display: block; padding: 0; border: 0; font: 10px/10px Ahem", "abcde\nabc", tag="textarea", rows="3", cols="8"))
    return cases


def wraps() -> list[dict]:
    """Paragraphs of words with lengths from a fixed seed."""
    rng = random.Random(147)
    result = []
    letters = "etaoinshrdlucmfwypvbgk"

    def words(count: int, longest: int) -> list[str]:
        return ["".join(rng.choice(letters) for _ in range(rng.randint(1, longest))) for _ in range(count)]

    for index in range(40):
        size = rng.choice((10, 16))
        result.append({
            "font": f"{size}px/20px Ahem",
            "width": rng.choice((90, 120, 160, 205, 260, 331)),
            "style": "",
            "words": words(rng.randint(3, 26), rng.choice((4, 7, 10))),
        })
    for index in range(40):
        result.append({
            "font": f"{rng.choice((14, 16, 20))}px/24px DejaVu Sans",
            "width": rng.choice((110, 150, 200, 263, 320, 480)),
            "style": "",
            "words": words(rng.randint(3, 60), rng.choice((5, 8, 11))),
        })
    for style in ("text-align: center", "text-align: justify", "text-indent: 30px", "direction: rtl", "padding: 0 10px"):
        for _ in range(3):
            result.append({
                "font": "16px/24px DejaVu Sans",
                "width": rng.choice((150, 200, 263)),
                "style": style,
                "words": words(rng.randint(6, 24), 8),
            })
    for paragraph in result[-6:]:
        # A forced break: `null` is a `<br>`.
        breaks = dict(paragraph, style="", words=list(paragraph["words"]))
        breaks["words"].insert(len(breaks["words"]) // 2, None)
        result.append(breaks)
    return result


SETUP = """
(async () => {
  const fonts = %s;
  for (const [family, data] of Object.entries(fonts)) {
    const face = new FontFace(family, `url(data:font/ttf;base64,${data})`);
    document.fonts.add(await face.load());
  }
  window.build = (parent, node) => {
    if (typeof node === 'string') { parent.append(document.createTextNode(node)); return; }
    const [tag, attributes, children] = node;
    const element = document.createElement(tag);
    for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
    for (const child of children) build(element, child);
    parent.append(element);
  };
  document.body.setAttribute('style', %s);
  await document.fonts.ready;
})()
"""

SUPPORTS_SCRIPT = """
(() => JSON.stringify(%s.map(([name, values]) => [name, values.map((value) => {
  const element = document.createElement('div');
  element.setAttribute('style', `${name}: ${value}`);
  document.body.append(element);
  const computed = getComputedStyle(element).getPropertyValue(name);
  const accepted = element.style.length > 0;
  element.remove();
  return [value, accepted, accepted ? computed : null];
})])))()
"""

LAYOUT_SCRIPT = """
(() => {
  document.body.replaceChildren();
  for (const node of %s) build(document.body, node);
  const boxes = {};
  for (const element of document.querySelectorAll('[id]')) {
    const rect = element.getBoundingClientRect();
    boxes[element.id] = {
      rect: [rect.x, rect.y, rect.width, rect.height],
      client: [element.clientWidth, element.clientHeight],
      scroll: [element.scrollWidth, element.scrollHeight],
      display: getComputedStyle(element).display,
    };
  }
  return JSON.stringify(boxes);
})()
"""

WRAP_SCRIPT = """
(() => JSON.stringify(%s.map(({font, width, style, words}) => {
  const lines = {};
  for (const mode of ['auto', 'balance', 'pretty', 'stable']) {
    document.body.replaceChildren();
    const paragraph = document.createElement('div');
    paragraph.setAttribute('style', `font: ${font}; width: ${width}px; ${style}; text-wrap-style: ${mode}`);
    const spans = [];
    words.forEach((word, index) => {
      if (word === null) { paragraph.append(document.createElement('br')); return; }
      if (index > 0 && words[index - 1] !== null) paragraph.append(' ');
      const span = document.createElement('span');
      span.textContent = word;
      paragraph.append(span);
      spans.push(span);
    });
    document.body.append(paragraph);
    const starts = [];
    let top = null;
    spans.forEach((span, index) => {
      const y = span.getClientRects()[0].top;
      if (top === null || y > top + 1) { starts.push(index); top = y; }
    });
    lines[mode] = starts;
  }
  return lines;
})))()
"""

TEXTAREA_SCRIPT = """
(() => {
  document.body.replaceChildren();
  const form = document.createElement('form');
  const area = document.createElement('textarea');
  form.append(area);
  document.body.append(form);
  const log = [];
  const read = (step) => log.push([step, area.value, area.defaultValue, area.textLength]);
  read('empty');
  area.textContent = 'one';
  read('text one');
  area.append('\\ntwo');
  read('append newline two');
  area.setAttribute('value', 'attribute');
  read('value attribute');
  area.replaceChildren();
  read('no children');
  const inner = document.createElement('b');
  inner.append('bold');
  area.append('a', inner, 'c');
  read('element child');
  area.textContent = '\\nx\\r\\ny\\rz';
  read('line endings');
  area.value = 'typed';
  read('value typed');
  area.textContent = 'later';
  read('text later');
  form.reset();
  read('reset');
  area.textContent = 'after reset';
  read('text after reset');
  return JSON.stringify(log);
})()
"""


def spans(pixels: list[int]) -> list[list[int]]:
    """Runs of dark pixels as [start, end)."""
    result: list[list[int]] = []
    for index, value in enumerate(pixels):
        if value < 128:
            if result and result[-1][1] == index:
                result[-1][1] = index + 1
            else:
                result.append([index, index + 1])
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES / "chromium-linux.json")
    args = parser.parse_args()
    if os.name == "nt":
        raise SystemExit("Linux only")
    if args.output.exists():
        raise SystemExit(f"{args.output} exists")
    fonts = {
        family: base64.b64encode((root_oracle.ROOT / "crates/div-text/fonts" / name).read_bytes()).decode()
        for family, name in FONTS.items()
    }
    cases, paragraphs = layouts(), wraps()
    with tempfile.TemporaryDirectory(prefix="div-text-limits-oracle-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(root_oracle.PAGE, encoding="utf-8")
        with root_oracle.LinuxChrome(args.chrome) as chrome:
            chrome.load(page)
            supports = json.loads(chrome.evaluate(SUPPORTS_SCRIPT % json.dumps(SUPPORTS)))
            chrome.evaluate(SETUP % (json.dumps(fonts), json.dumps(BODY)), await_promise=True)
            for case in cases.values():
                case["boxes"] = json.loads(chrome.evaluate(LAYOUT_SCRIPT % json.dumps(case["children"])))
                chrome.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))", await_promise=True)
                shot = chrome.client.command("Page.captureScreenshot", {"format": "png"})
                image = Image.open(io.BytesIO(base64.b64decode(shot["data"]))).convert("L")
                if image.size != (root_oracle.WIDTH, root_oracle.HEIGHT):
                    raise SystemExit(f"screenshot is {image.size}")
                case["rows"] = [[y, spans([image.getpixel((x, y)) for x in range(image.width)])] for y in case["rows"]]
                case["columns"] = [[x, spans([image.getpixel((x, y)) for y in range(image.height)])] for x in case["columns"]]
            lines = json.loads(chrome.evaluate(WRAP_SCRIPT % json.dumps(paragraphs)))
            textarea = json.loads(chrome.evaluate(TEXTAREA_SCRIPT))
    row = lambda value: json.dumps(value, ensure_ascii=True)  # noqa: E731
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with open(args.output, "x", encoding="utf-8", newline="\n") as output:
        output.write("{\n")
        output.write(f' "chromium": "{root_oracle.CHROMIUM_VERSION}",\n "platform": "linux",\n "body": {row(BODY)},\n')
        output.write(' "supports": [\n' + ",\n".join(f"  {row(entry)}" for entry in supports) + "\n ],\n")
        output.write(' "layouts": {\n' + ",\n".join(f"  {row(name)}: {row(case)}" for name, case in cases.items()) + "\n },\n")
        output.write(' "wraps": [\n' + ",\n".join(
            f"  {row({**paragraph, 'lines': found})}" for paragraph, found in zip(paragraphs, lines)) + "\n ],\n")
        output.write(' "textarea": [\n' + ",\n".join(f"  {row(entry)}" for entry in textarea) + "\n ]\n}\n")
    print(f"{len(cases)} layouts, {len(paragraphs)} paragraphs, {len(textarea)} textarea steps")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
