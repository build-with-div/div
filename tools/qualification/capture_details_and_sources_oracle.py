"""Record pinned Chromium 147 on Windows for
`divui/tests/details_and_sources_oracle.rs`:

- `details`: what a click on each kind of element in a `summary` does, what
  Enter and Space do, also in an editable element of the summary, the groups
  that `name` makes, and the `toggle` events;
- `sources`: the file an `img` takes from `srcset`, `sizes` and `picture` at
  several display scales, and its natural size and box;
- `densities`: the same for lists of densities, and the sizes of files of
  several shapes at several densities;
- `scheme_change` and `resized`: what a new answer to a media query and a new
  window size do;
- `lazy`: which images with `loading="lazy"` load at which distance;
- `types`: which `type` of a `source` lets the image take its file;
- `auto`: the size that `sizes="auto"` finds for a lazy image;
- `output`: `value`, `defaultValue` and a form reset, also of an `output`
  that code gave no value;
- `hidden`: the computed `display` of `<input type="hidden">`.

Trusted input goes through the DevTools input domain, the page is emulated as
focused and its color scheme as light. Each page names its files with a query
of its own: Chromium can take a larger file that it still has from another
page. Windows only: the pinned Windows Chrome-for-Testing.
"""

from __future__ import annotations

import argparse
import html
import json
from pathlib import Path
import re
import struct
import sys
import tempfile
import time
import zlib

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests/fidelity/fixtures/details-and-sources-v1/chromium-windows.json"
VIEWPORT = (800, 600)
SCALES = [1.0, 1.25, 1.5, 2.0, 3.0]

COMMON = """<!DOCTYPE html>
<html><head><style>
body { margin: 0; font: 16px/20px sans-serif; }
</style>
<script>
window.log = [];
for (const type of ['click', 'toggle', 'load', 'error', 'input', 'change', 'reset']) {
  // `load` stops at the document.
  document.addEventListener(type, e => {
    if (!e.target.id) return;
    log.push(type === 'toggle' ? [type, e.target.id, e.oldState, e.newState] : [type, e.target.id]);
  }, true);
}
window.by = id => document.getElementById(id);
window.settle = () => new Promise(resolve =>
  requestAnimationFrame(() => setTimeout(() => requestAnimationFrame(() => setTimeout(resolve, 0)), 0)));
</script>
</head><body>
%s
</body></html>
"""

# Rows of (tag, attributes, children); a string is text.
SUMMARY = [
    ["details", {"id": "details"}, [
        ["summary", {"id": "summary"}, [
            ["span", {"id": "span"}, ["span "]],
            ["button", {"id": "button", "type": "button"}, ["button"]],
            ["a", {"id": "link", "href": "#x"}, ["link"]],
            ["a", {"id": "plain"}, [" plain "]],
            ["label", {"id": "label"}, ["label "]],
            ["input", {"id": "field", "size": "4"}, []],
            ["input", {"id": "check", "type": "checkbox"}, []],
            ["select", {"id": "select"}, [["option", {}, ["one"]]]],
            ["textarea", {"id": "area", "cols": "4", "rows": "1"}, []],
            ["span", {"id": "tab", "tabindex": "0"}, [" tab "]],
        ]],
        ["p", {"id": "content"}, ["content"]],
    ]],
    ["details", {"id": "bare"}, ["content"]],
    ["div", {"style": "height: 3000px"}, []],
]
CLICKED = ["summary", "span", "button", "link", "plain", "label", "field", "check", "area", "tab"]

EDITABLE = [
    ["details", {"id": "details"}, [
        ["summary", {}, [["span", {"id": "host", "contenteditable": ""}, ["ab"]]]], "content"]],
]

GROUP = [
    ["details", {"id": "a", "name": "g", "open": ""}, [["summary", {}, ["a"]], "one"]],
    ["div", {"id": "between"}, [
        ["details", {"id": "b", "name": "g", "open": ""}, [["summary", {}, ["b"]], "two"]],
    ]],
    ["details", {"id": "c", "name": "G", "open": ""}, [["summary", {}, ["c"]], "three"]],
    ["details", {"id": "d", "open": ""}, [["summary", {}, ["d"]], "four"]],
    ["details", {"id": "e", "name": "g"}, [["summary", {}, ["e"]], "five"]],
]
# (id, attribute, value or null to remove it); "append" moves an element.
GROUP_STEPS = [
    [["b", "open", ""]],
    [["e", "open", ""], ["a", "open", ""]],
    [["c", "name", "g"]],
    [["d", "name", "g"]],
    [["a", "open", None], ["a", "open", ""]],
    [["a", "open", None], ["a", "open", ""], ["a", "open", None]],
    [["d", "name", ""], ["d", "open", ""], ["b", "open", ""]],
]

SOURCES = {
    "src": [["img", {"src": "w100.png"}, []]],
    "one_and_two": [["img", {"src": "w100.png", "srcset": "w200.png 2x"}, []]],
    "dense": [["img", {"srcset": "w100.png 1x, w150.png 1.5x, w200.png 2x, w300.png 3x"}, []]],
    "only_two": [["img", {"srcset": "w200.png 2x"}, []]],
    "below_one": [["img", {"srcset": "w50.png 0.5x, w100.png 0.75x"}, []]],
    "same_density": [["img", {"srcset": "w100.png, w150.png 1x", "src": "w200.png"}, []]],
    "error_entry": [["img", {"srcset": "w200.png 2x 3x, w150.png", "src": "w100.png"}, []]],
    "widths": [["img", {"srcset": "w100.png 100w, w200.png 200w, w300.png 300w, w400.png 400w",
                        "sizes": "100px"}, []]],
    "widths_calc": [["img", {"srcset": "w100.png 100w, w200.png 200w, w300.png 300w, w400.png 400w",
                             "sizes": "(min-width: 700px) calc(25vw - 2rem), 100vw"}, []]],
    "widths_default": [["img", {"srcset": "w100.png 100w, w400.png 400w"}, []]],
    "widths_and_src": [["img", {"srcset": "w200.png 200w", "src": "w100.png", "sizes": "50px"}, []]],
    "bad_sizes": [["img", {"srcset": "w100.png 100w, w400.png 400w",
                           "sizes": "screen 10px, 50%, 120px"}, []]],
    "source_first": [["picture", {}, [
        ["source", {"srcset": "w150.png"}, []],
        ["img", {"src": "w100.png"}, []]]]],
    "source_media": [["picture", {}, [
        ["source", {"srcset": "w150.png", "media": "(max-width: 400px)"}, []],
        ["source", {"srcset": "w200.png", "media": "(min-width: 500px)"}, []],
        ["img", {"src": "w100.png"}, []]]]],
    "source_type": [["picture", {}, [
        ["source", {"srcset": "w150.png", "type": "image/unknown"}, []],
        ["source", {"srcset": "w200.png", "type": "IMAGE/PNG; x=y"}, []],
        ["img", {"src": "w100.png"}, []]]]],
    "source_no_srcset": [["picture", {}, [
        ["source", {"src": "w150.png"}, []], ["source", {"srcset": " , "}, []],
        ["img", {"src": "w100.png"}, []]]]],
    "source_after": [["picture", {}, [
        ["img", {"src": "w100.png"}, []], ["source", {"srcset": "w150.png"}, []]]]],
    "source_deep": [["picture", {}, [
        ["source", {"srcset": "w150.png"}, []],
        ["span", {}, [["img", {"src": "w100.png"}, []]]]]]],
    "source_size": [["picture", {}, [
        ["source", {"srcset": "w200.png", "width": "60", "height": "30"}, []],
        ["img", {"src": "w100.png", "width": "90", "height": "90"}, []]]]],
    "source_one_size": [["picture", {}, [
        ["source", {"srcset": "w200.png", "width": "60"}, []],
        ["img", {"src": "w100.png", "width": "90", "height": "90"}, []]]]],
    "svg_two": [["img", {"srcset": "v100.svg 2x"}, []]],
    "svg_ratio": [["img", {"src": "b100.svg", "style": "display: block"}, []]],
    "svg_ratio_two": [["img", {"srcset": "b100.svg 2x", "style": "display: block"}, []]],
    "largest": [["img", {"srcset": "w100.png 1e-30x", "style": "display: block"}, []]],
    "no_size": [["img", {"srcset": "w100.png 100w", "sizes": "0px"}, []]],
    "nothing": [["picture", {}, [["img", {}, []]]]],
    "empty_srcset": [["img", {"srcset": "", "src": "w100.png"}, []]],
    "empty_both": [["img", {"srcset": "", "src": ""}, []]],
    "scheme": [["picture", {}, [
        ["source", {"srcset": "w150.png", "media": "(prefers-color-scheme: dark)"}, []],
        ["img", {"src": "w100.png"}, []]]]],
}
TYPES = ["", " ", ";", "image/png", "IMAGE/PNG; x=y", "image/x-png", "image/apng", "image/jpeg",
         "image/jpg", "image/pjpeg", "image/gif", "image/svg+xml", "image/svg", "image/tiff", "png"]
# Styles of a lazy image whose content box is 100px wide.
AUTO = ["", "padding: 100px", "border: 100px solid", "transform: scale(3)",
        "box-sizing: border-box; padding: 0 30px; width: 160px"]
# Images that depend on the window's width, and the widths it gets in turn.
RESIZED = [
    ["img", {"id": "size", "srcset": "w100.png?a 100w, w400.png?a 400w, w800.png?a 800w",
             "sizes": "50vw"}, []],
    ["img", {"id": "sizes", "srcset": "w100.png?b 100w, w200.png?b 200w, w400.png?b 400w",
             "sizes": "(min-width: 500px) 100px, 200px"}, []],
    ["picture", {}, [
        ["source", {"srcset": "w150.png?c", "media": "(min-width: 500px)"}, []],
        ["img", {"id": "media", "src": "w100.png?c"}, []]]],
]
RESIZED_WIDTHS = [400, 1600, 800, 400]
WIDTHS = [50, 100, 150, 200, 300, 400, 800]
SVG = {
    "v100": '<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"/>',
    "b100": '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50"/>',
}
DENSITIES = [[1, 1.5], [1, 1.5, 2, 3], [1.5, 2], [2, 3], [1, 4], [0.5, 0.9], [0.5, 1.5, 2.5],
             [1.2, 1.6], [1, 1.25, 2], [1, 1.2, 1.4, 1.6, 1.8, 2, 2.5, 3, 3.5, 4]]
# Files as [width, height], each at every density.
SIZES = {"files": [[100, 50], [90, 70], [101, 67], [33, 97], [640, 427]],
         "densities": [0.7, 0.75, 1.3, 1.5, 1.7, 2, 3, 7]}
# Boxes of lazy images: the style of the element around them, the side they
# are moved along, their size, and ranges of places in pixels.
AROUND = "position: absolute; left: 0; top: 0; width: 100px; height: 100px; "
LAZY = {
    "page_down": ["", "top", [10, 10], [[0, 3000, 50], [1840, 1860, 1]]],
    "page_right": ["", "left", [10, 10], [[0, 3000, 50], [1415, 1435, 1]]],
    "no_width": ["", "top", [0, 10], [[1840, 1860, 1]]],
    "no_height": ["", "top", [10, 0], [[1840, 1860, 1]]],
    "auto_down": [AROUND + "overflow: auto", "top", [10, 10], [[0, 2000, 50], [1340, 1360, 1]]],
    "auto_right": [AROUND + "overflow: auto", "left", [10, 10], [[0, 2000, 50], [715, 735, 1]]],
    "hidden_right": [AROUND + "overflow: hidden", "left", [10, 10], [[0, 2000, 50], [715, 735, 1]]],
    "clip_down": [AROUND + "overflow: clip", "top", [10, 10], [[80, 120, 1], [0, 2000, 50]]],
    "clip_down_only": [AROUND + "overflow-y: clip", "left", [10, 10], [[0, 2000, 50]]],
    "clip_margin": [AROUND + "overflow: clip; overflow-clip-margin: 20px", "top", [10, 10],
                    [[90, 140, 1]]],
    "low_scroller": [AROUND + "top: 1000px; overflow: auto", "top", [10, 10],
                     [[0, 2000, 50], [840, 860, 1]]],
    "far_scroller": [AROUND + "top: 3000px; overflow: auto", "top", [10, 10], [[0, 2000, 50]]],
    "not_around": ["width: 100px; height: 100px; overflow: hidden", "top", [10, 10],
                   [[0, 3000, 50], [1840, 1860, 1]]],
    "moved_up": [AROUND + "transform: translateY(-2000px)", "top", [10, 10],
                 [[0, 2000, 50], [730, 750, 1]]],
    "unseen": [AROUND + "visibility: hidden", "top", [10, 10], [[0, 200, 50]]],
    "none": [AROUND + "display: none", "top", [10, 10], [[0, 200, 50]]],
}

OUTPUT_PAGE = [
    ["form", {"id": "form"}, [
        ["input", {"id": "field", "value": "1"}, []],
        ["output", {"id": "output"}, ["zero ", ["b", {}, ["bold"]]]]]],
    ["output", {"id": "outside", "form": "form"}, ["out"]],
]
# An `output` that code gives no value.
OUTPUT_KEPT = [["form", {"id": "form"}, [["output", {"id": "output"}, ["zero ", ["b", {}, ["bold"]]]]]]]
OUTPUT_STEPS = [
    "by('output').value = 'one'",
    "by('output').defaultValue = 'default'",
    "by('output').value = 'two'",
    "by('form').reset()",
    "by('output').defaultValue = 'shown'",
    "by('outside').textContent = 'typed'",
    "by('form').reset()",
    "by('outside').value = ''",
    "by('form').reset()",
]


def png(width: int, height: int) -> bytes:
    def chunk(kind: bytes, data: bytes) -> bytes:
        return (struct.pack(">I", len(data)) + kind + data
                + struct.pack(">I", zlib.crc32(kind + data)))
    rows = (b"\0" + b"\x00\x80\x00" * width) * height
    return (b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))


def markup(rows) -> str:
    parts = []
    for row in rows:
        if isinstance(row, str):
            parts.append(html.escape(row))
            continue
        tag, attributes, children = row
        text = "".join(f' {name}="{html.escape(value)}"' for name, value in attributes.items())
        parts.append(f"<{tag}{text}>")
        if tag not in ("img", "input", "source"):
            parts.append(f"{markup(children)}</{tag}>")
    return "".join(parts)


def lazy_rows(case) -> list:
    around, side, (width, height), ranges = case
    other = "left" if side == "top" else "top"
    images = [["img", {"id": f"i{at}", "src": f"w100.png?{at}", "loading": "lazy", "style":
                       f"position: absolute; {side}: {at}px; {other}: 0; "
                       f"width: {width}px; height: {height}px"}, []]
              for at in sorted({at for limits in ranges for at in range(*limits)})]
    return [["div", {"style": around}, images]]


KEYS = {"Enter": ("Enter", 13, "\r"), " ": ("Space", 32, " "), "Tab": ("Tab", 9, "")}


def capture(chrome: Path) -> dict:
    import windows_chrome

    results = {}
    with tempfile.TemporaryDirectory(prefix="div-details-sources-") as name:
        directory = Path(name)
        for width in WIDTHS:
            (directory / f"w{width}.png").write_bytes(png(width, width // 2))
        for file, text in SVG.items():
            (directory / f"{file}.svg").write_text(text, encoding="utf-8")
        for width, height in SIZES["files"]:
            (directory / f"p{width}x{height}.png").write_bytes(png(width, height))

        def set_scheme(browser, scheme):
            browser.client.command("Emulation.setEmulatedMedia", {
                "features": [{"name": "prefers-color-scheme", "value": scheme}]})

        def open_page(browser, body):
            path = directory / "page.html"
            path.write_text(COMMON % body, encoding="utf-8")
            browser.load(path)
            browser.client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
            browser.evaluate("settle()", await_promise=True)

        with windows_chrome.WindowsChrome(chrome, *VIEWPORT, 1.0) as browser:
            command = browser.client.command
            set_scheme(browser, "light")

            def events():
                browser.evaluate("settle()", await_promise=True)
                return browser.evaluate("log.splice(0)")

            def click(id):
                # On the summary itself: its marker.
                x, y = browser.evaluate(
                    f"(r => ['{id}' === 'summary' ? 4 : r.left + r.width / 2, r.top + r.height / 2])"
                    f"(by('{id}').getBoundingClientRect())")
                for kind in ["mouseMoved", "mousePressed", "mouseReleased"]:
                    command("Input.dispatchMouseEvent", {
                        "type": kind, "x": x, "y": y, "clickCount": 1,
                        "button": "none" if kind == "mouseMoved" else "left",
                        "buttons": 1 if kind == "mousePressed" else 0})

            def key(kind, key):
                code, number, text = KEYS[key]
                params = {"type": kind, "key": key, "code": code, "windowsVirtualKeyCode": number}
                if kind == "keyDown":
                    params["text"] = text
                command("Input.dispatchKeyEvent", params)

            clicks = {}
            for id in CLICKED:
                open_page(browser, markup(SUMMARY))
                browser.evaluate("log = []")
                click(id)
                clicks[id] = {"events": events(), "open": browser.evaluate("by('details').open")}
            keys = {}
            for focus in ["summary", "tab", "button", "bare"]:
                for name_, key_ in [("enter", "Enter"), ("space", " ")]:
                    for cancelled in [None, "keydown", "keypress", "keyup", "click"]:
                        open_page(browser, markup(SUMMARY))
                        details = "bare" if focus == "bare" else "details"
                        if focus == "bare":
                            # The line it shows takes the focus, not the element.
                            browser.evaluate("by('tab').focus()")
                            key("keyDown", "Tab")
                            key("keyUp", "Tab")
                        else:
                            browser.evaluate(f"by('{focus}').focus()")
                        if browser.evaluate("document.activeElement.id") != focus:
                            raise RuntimeError(f"{focus} has no focus")
                        browser.evaluate("log = []")
                        if cancelled:
                            browser.evaluate(
                                f"window.addEventListener('{cancelled}', e => e.preventDefault())")
                        key("keyDown", key_)
                        down = {"events": events(), "open": browser.evaluate(f"by('{details}').open")}
                        key("keyUp", key_)
                        up = {"events": events(), "open": browser.evaluate(f"by('{details}').open")}
                        keys[f"{focus} {name_} {cancelled or 'plain'}"] = {
                            "down": down, "up": up, "scroll": browser.evaluate("scrollY > 0")}
            editable = {}
            for name_, key_ in [("enter", "Enter"), ("space", " ")]:
                open_page(browser, markup(EDITABLE))
                browser.evaluate("by('host').focus()")
                key("keyDown", key_)
                key("keyUp", key_)
                editable[name_] = browser.evaluate(
                    "({open: by('details').open, edited: by('host').innerHTML !== 'ab'})")
            open_page(browser, markup(GROUP))
            state = "['a', 'b', 'c', 'd', 'e'].filter(id => by(id).open)"
            group = [{"events": events(), "open": browser.evaluate(state)}]
            for step in GROUP_STEPS:
                # Every change of a step is in one task.
                browser.evaluate("; ".join(
                    f"by('{id}').removeAttribute('{attribute}')" if value is None
                    else f"by('{id}').setAttribute('{attribute}', {json.dumps(value)})"
                    for id, attribute, value in step))
                group.append({"events": events(), "open": browser.evaluate(state)})
            browser.evaluate("""(() => {
              const inserted = document.createElement('details');
              inserted.id = 'inserted'; inserted.name = 'g'; inserted.open = true;
              document.body.append(inserted);
            })()""")
            inserted = {"events": events(), "open": browser.evaluate("by('inserted').open")}
            results["details"] = {"clicks": clicks, "keys": keys, "editable": editable,
                                  "group": group, "inserted": inserted}

            # output
            open_page(browser, markup(OUTPUT_PAGE))
            read = ("['output', 'outside'].map(id => [by(id).textContent, by(id).value, "
                    "by(id).defaultValue])")
            steps = [browser.evaluate(read)]
            for step in OUTPUT_STEPS:
                browser.evaluate(step)
                steps.append(browser.evaluate(read))
            results["output"] = {
                "steps": steps,
                "data": browser.evaluate("[...new FormData(by('form'))]"),
                "display": browser.evaluate("getComputedStyle(by('output')).display"),
                "form": browser.evaluate("by('outside').form.id"),
            }
            open_page(browser, markup(OUTPUT_KEPT))
            browser.evaluate("by('form').reset()")
            results["output"]["kept"] = browser.evaluate(
                "[...by('output').childNodes].map(node => node.nodeName.toLowerCase())")

            # types
            types = {}
            for type_ in TYPES:
                open_page(browser, markup([["picture", {}, [
                    ["source", {"srcset": "w200.png", "type": type_}, []],
                    ["img", {"src": "w100.png"}, []]]]]))
                types[type_] = browser.evaluate("document.images[0].currentSrc.endsWith('w200.png')")
            results["types"] = types

            # auto
            auto = []
            for index, style in enumerate(AUTO):
                files = ", ".join(f"w{width}.png?auto{index} {width}w" for width in [100, 200, 300, 400])
                open_page(browser, markup([["img", {
                    "loading": "lazy", "sizes": "auto", "srcset": files,
                    "style": f"width: 100px; height: 50px; {style}"}, []]]))
                time.sleep(0.5)
                auto.append(browser.evaluate("(i => [i.currentSrc.split('/').pop().split('?')[0], "
                                             "i.naturalWidth])(document.images[0])"))
            results["auto"] = auto

            # hidden
            hidden = {}
            for name_, style in [("plain", ""), ("block", "display: block"),
                                 ("important", "display: block !important")]:
                open_page(browser, markup([["input", {"id": "field", "type": "hidden",
                                                      "style": style}, []]]))
                hidden[name_] = browser.evaluate("getComputedStyle(by('field')).display")
                browser.evaluate("by('field').type = 'text'")
                hidden[name_ + "_text"] = browser.evaluate("getComputedStyle(by('field')).display")
            results["hidden"] = hidden

            # lazy
            loaded = "[...document.images].filter(i => i.complete).map(i => +i.id.slice(1))"
            lazy = {}
            for name_, case in LAZY.items():
                open_page(browser, markup(lazy_rows(case)))
                time.sleep(0.5)
                lazy[name_] = browser.evaluate(loaded)
            open_page(browser, markup(lazy_rows(["", "top", [10, 10], [[0, 9000, 100]]])))
            time.sleep(0.5)
            browser.evaluate("scrollTo(0, 5000)")
            time.sleep(0.5)
            lazy["scrolled"] = browser.evaluate(loaded)
            browser.evaluate("by('i8900').loading = 'eager'")
            time.sleep(0.5)
            lazy["eager"] = browser.evaluate("by('i8900').complete")
            open_page(browser, '<img id="i0" src="w50.png" loading="lazy" style="display: none">'
                               '<img id="i1" src="w100.png" loading="lazy">')
            time.sleep(0.5)
            lazy["unsized"] = browser.evaluate(loaded)
            browser.evaluate("by('i0').style.display = 'inline'")
            time.sleep(0.5)
            lazy["shown"] = browser.evaluate(loaded)
            results["lazy"] = lazy

        sources = {}
        densities_at = {}
        for scale in SCALES:
            with windows_chrome.WindowsChrome(chrome, *VIEWPORT, scale) as browser:
                set_scheme(browser, "light")

                def images(rows):
                    open_page(browser, rows)
                    browser.evaluate(
                        "Promise.all([...document.images].map(i => i.decode().catch(() => 0)))",
                        await_promise=True)
                    return browser.evaluate("""[...document.images].map(i => {
                      const r = i.getBoundingClientRect();
                      return {source: i.currentSrc.split('/').pop().split('?')[0],
                              natural: [i.naturalWidth, i.naturalHeight],
                              box: [r.width, r.height], complete: i.complete,
                              density: +i.currentSrc.split('=')[1]};
                    })""")

                def own(rows, name_):
                    """The rows, with a query of this page behind each file."""
                    return re.sub(r"(\w+\.(?:png|svg))", rf"\1?{name_}=0", markup(rows))

                at_scale = {}
                for name_, rows in SOURCES.items():
                    at_scale[name_] = images(own(rows, name_))[0]
                    del at_scale[name_]["density"]
                chosen = images("".join(
                    '<img srcset="' + ", ".join(f"w100.png?{index}={density} {density}x"
                                                for density in densities) + '">'
                    for index, densities in enumerate(DENSITIES)))
                sizes = images("".join(
                    f'<img srcset="p{width}x{height}.png?{density} {density}x" style="display: block">'
                    for width, height in SIZES["files"] for density in SIZES["densities"]))
                densities_at[str(scale)] = {
                    "chosen": [image["density"] for image in chosen],
                    "sizes": [[image["natural"], image["box"]] for image in sizes]}
                if scale == 1.0:
                    images(own(SOURCES["scheme"], "change"))
                    browser.evaluate("document.images[0].id = 'image'; log = []")
                    changes = []
                    for source in ["w150.png", "missing.png"]:
                        browser.evaluate("document.querySelector('source').srcset = "
                                         + json.dumps(f"{source}?change=0"))
                        time.sleep(0.3)
                        for scheme in ["dark", "light"]:
                            browser.evaluate("log = []")
                            set_scheme(browser, scheme)
                            time.sleep(0.5)
                            changes.append(browser.evaluate("""(i => ({
                              source: i.currentSrc.split('/').pop().split('?')[0],
                              natural: [i.naturalWidth, i.naturalHeight],
                              complete: i.complete, events: log.splice(0)}))(document.images[0])"""))
                    results["scheme_change"] = changes
                    open_page(browser, markup(RESIZED))
                    time.sleep(0.3)
                    resized = []
                    for width in [VIEWPORT[0], *RESIZED_WIDTHS]:
                        browser.evaluate("log = []")
                        browser.client.command("Emulation.setDeviceMetricsOverride", {
                            "width": width, "height": VIEWPORT[1], "deviceScaleFactor": 1,
                            "mobile": False})
                        time.sleep(0.5)
                        # The order of the events is that of the files' arrival.
                        resized.append(browser.evaluate("""({events: log.splice(0).sort(),
                          images: [...document.images].map(i => [
                            i.currentSrc.split('/').pop().split('?')[0], i.naturalWidth,
                            i.naturalHeight])})"""))
                    results["resized"] = resized
                sources[str(scale)] = at_scale
        results["sources"] = sources
        results["densities"] = densities_at
    return results


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import windows_chrome

    chrome = args.chrome or windows_chrome.DEFAULT_CHROME
    results = capture(chrome)
    if capture(chrome) != results:
        print("two runs differ", file=sys.stderr)
        return 1
    oracle = {
        "chromium": windows_chrome.CHROMIUM_VERSION,
        "platform": "windows",
        "viewport": VIEWPORT,
        "pages": {"summary": SUMMARY, "editable": EDITABLE, "group": GROUP,
                  "group_steps": GROUP_STEPS, "auto": AUTO,
                  "sources": SOURCES, "densities": DENSITIES, "sizes": SIZES, "lazy": LAZY,
                  "resized": RESIZED, "resized_widths": RESIZED_WIDTHS,
                  "output": OUTPUT_PAGE, "output_steps": OUTPUT_STEPS,
                  "output_kept": OUTPUT_KEPT},
        "results": results,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(oracle, separators=(",", ":")).replace("},", "},\n") + "\n",
                           encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
