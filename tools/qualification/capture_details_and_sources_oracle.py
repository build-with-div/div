"""Record pinned Chromium 147 on Windows for
`divui/tests/details_and_sources_oracle.rs`:

- `details`: what a click on each kind of element in a `summary` does, what
  Enter and Space do, the groups that `name` makes, and the `toggle` events;
- `sources`: the file an `img` takes from `srcset`, `sizes` and `picture` at
  several display scales, and its natural size and box;
- `lazy`: which images with `loading="lazy"` load at which distance;
- `output`: `value`, `defaultValue` and a form reset;
- `hidden`: the computed `display` of `<input type="hidden">`.

Trusted input goes through the DevTools input domain and the page is
emulated as focused. Windows only: the pinned Windows Chrome-for-Testing.
"""

from __future__ import annotations

import argparse
import html
import json
from pathlib import Path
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
  window.addEventListener(type, e => {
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
    "nothing": [["picture", {}, [["img", {}, []]]]],
    "empty_srcset": [["img", {"srcset": "", "src": "w100.png"}, []]],
    "empty_both": [["img", {"srcset": "", "src": ""}, []]],
    "scheme": [["picture", {}, [
        ["source", {"srcset": "w150.png", "media": "(prefers-color-scheme: dark)"}, []],
        ["img", {"src": "w100.png"}, []]]]],
}
WIDTHS = [50, 100, 150, 200, 300, 400]

OUTPUT_PAGE = [
    ["form", {"id": "form"}, [
        ["input", {"id": "field", "value": "1"}, []],
        ["output", {"id": "output"}, ["zero ", ["b", {}, ["bold"]]]]]],
    ["output", {"id": "outside", "form": "form"}, ["out"]],
]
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


KEYS = {"Enter": ("Enter", 13, "\r"), " ": ("Space", 32, " ")}


def capture(chrome: Path) -> dict:
    import windows_chrome

    results = {}
    with tempfile.TemporaryDirectory(prefix="div-details-sources-") as name:
        directory = Path(name)
        for width in WIDTHS:
            (directory / f"w{width}.png").write_bytes(png(width, width // 2))

        def open_page(browser, body):
            path = directory / "page.html"
            path.write_text(COMMON % body, encoding="utf-8")
            browser.load(path)
            browser.client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
            browser.evaluate("settle()", await_promise=True)

        with windows_chrome.WindowsChrome(chrome, *VIEWPORT, 1.0) as browser:
            command = browser.client.command

            def events():
                browser.evaluate("settle()", await_promise=True)
                return browser.evaluate("log.splice(0)")

            def click(id):
                x, y = browser.evaluate(
                    f"(r => [r.left + r.width / 2, r.top + r.height / 2])(by('{id}').getBoundingClientRect())")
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
                        browser.evaluate(f"by('{focus}').focus(); log = []")
                        if cancelled:
                            browser.evaluate(
                                f"window.addEventListener('{cancelled}', e => e.preventDefault())")
                        key("keyDown", key_)
                        down = {"events": events(), "open": browser.evaluate(f"by('{details}').open")}
                        key("keyUp", key_)
                        up = {"events": events(), "open": browser.evaluate(f"by('{details}').open")}
                        keys[f"{focus} {name_} {cancelled or 'plain'}"] = {
                            "down": down, "up": up, "scroll": browser.evaluate("scrollY > 0")}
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
            results["details"] = {"clicks": clicks, "keys": keys, "group": group,
                                  "inserted": inserted}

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
            rows = "".join(
                f'<img id="i{top}" src="w100.png?{top}" loading="lazy" '
                f'style="position: absolute; top: {top}px; left: 0; width: 10px; height: 10px">'
                for top in range(0, 6001, 50))
            box = ("<div style='position: absolute; left: 100px; top: 0; width: 100px; "
                   "height: 100px; overflow: auto'>" + "".join(
                       f'<img id="n{top}" src="w100.png?n{top}" loading="lazy" '
                       f'style="position: absolute; top: {top}px; width: 10px; height: 10px">'
                       for top in range(0, 6001, 50)) + "</div>")
            extra = ('<img id="none" src="w50.png?none" loading="lazy" style="display: none">'
                     '<img id="unsized" src="w50.png?unsized" loading="lazy">')
            open_page(browser, rows + box + extra)
            time.sleep(2.0)
            loaded = "[...document.images].filter(i => i.complete).map(i => i.id)"
            lazy = {"loaded": browser.evaluate(loaded)}
            browser.evaluate("by('i6000').loading = 'eager'; by('none').style.display = 'inline'")
            time.sleep(1.0)
            lazy["changed"] = browser.evaluate("[by('i6000').complete, by('none').complete]")
            results["lazy"] = lazy

        sources = {}
        for scale in SCALES:
            with windows_chrome.WindowsChrome(chrome, *VIEWPORT, scale) as browser:
                command = browser.client.command
                at_scale = {"ratio": browser.evaluate("devicePixelRatio")}
                for name_, rows in SOURCES.items():
                    open_page(browser, markup(rows))
                    browser.evaluate(
                        "Promise.all([...document.images].map(i => i.decode().catch(() => 0)))",
                        await_promise=True)
                    at_scale[name_] = browser.evaluate("""(i => {
                      const r = i.getBoundingClientRect();
                      return {source: i.currentSrc.split('/').pop(), natural: [i.naturalWidth, i.naturalHeight],
                              box: [r.width, r.height], complete: i.complete};
                    })(document.images[0])""")
                if scale == 1.0:
                    open_page(browser, markup(SOURCES["scheme"]))
                    browser.evaluate("document.images[0].id = 'image'; log = []")
                    command("Emulation.setEmulatedMedia", {
                        "features": [{"name": "prefers-color-scheme", "value": "dark"}]})
                    time.sleep(1.0)
                    results["scheme_change"] = {
                        "source": browser.evaluate("document.images[0].currentSrc.split('/').pop()"),
                        "events": browser.evaluate("log.splice(0)")}
                sources[str(scale)] = at_scale
        results["sources"] = sources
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
        "pages": {"summary": SUMMARY, "group": GROUP, "group_steps": GROUP_STEPS,
                  "sources": SOURCES, "output": OUTPUT_PAGE, "output_steps": OUTPUT_STEPS},
        "results": results,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(oracle, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(json.dumps(results["details"]["clicks"]), json.dumps(results["lazy"])[:400])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
