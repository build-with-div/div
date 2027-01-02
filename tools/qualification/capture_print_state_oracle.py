#!/usr/bin/env python3
"""Record what pinned Chromium 147 prints of a page in use: the user's colours
and preferences, boxes with an anchor, the top layer and scroll timelines.

The cases have the shape of `capture_print_oracle.py`, with more in `options`:
`media` has the emulated media features, `shown` the ids of the popovers and
modal dialogs that are open, in their order, and `scroll` how far a box (`""`
for the page) is scrolled before the page is printed. The pages are recorded as
there. `after` names an element, its pseudo-element and whether its effects are
finished first: `before` and `after` in the recording say what running
transitions and animations it has before and after printing, and which events
it got in between. `closed` are popovers that close again. `places` is where
the `shown` are in the window. That window has no focus, so nothing matches
`:focus-visible`; `window` is its size, and `palettes` has the system colours
of the emulated contrast themes.

The native test is `crates/divui/tests/print_oracle.rs`.

    python3 tools/qualification/capture_print_state_oracle.py --chrome <pinned chrome>

Everything is recorded twice and must repeat.
"""
from __future__ import annotations

import argparse
import base64
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).parent))
import capture_print_oracle as pages  # noqa: E402

OUTPUT = pages.ROOT / "tests/fidelity/fixtures/print-state-v1/chromium-linux.json"
SMALL = "@page { size: 300px 200px; margin: 40px }\n"
CASES: dict[str, dict] = {}

DARK = {"prefers-color-scheme": "dark"}
MEDIA = {
    "plain": {},
    "dark": DARK,
    "forced-light": {"forced-colors": "active", "prefers-color-scheme": "light"},
    "forced-dark": {"forced-colors": "active", **DARK},
}


def add(name: str, css: str, *body, **options) -> None:
    if name in CASES:
        raise SystemExit(f"two cases {name}")
    CASES[name] = {"css": css, "body": list(body), "options": options}


def add_in_all_media(name: str, css: str, *body, **options) -> None:
    for media, features in MEDIA.items():
        add(f"{name}-{media}", css, *body, **options, media=features)


def box(css: str, *children, tag: str = "div") -> list:
    return [tag, css, *children]


# The user's colours and colour scheme.
add_in_all_media(
    "colors", SMALL + "body { color: #c80000 } p { margin: 0; background: #00c800; height: 30px }"
    ".b { height: 20px; background: #0000c8; border: 5px solid #c0a000 } .o { height: 10px; margin: 8px;"
    "outline: 3px solid #a000c0 }", ["p", "", "cc"], box("", tag="div.b"), box("", tag="div.o"))
SYSTEM = ("Canvas", "CanvasText", "ButtonFace", "ButtonText", "Field", "FieldText", "LinkText",
          "VisitedText", "GrayText", "HighlightText", "Mark", "MarkText")
add_in_all_media("system-colors", SMALL.replace("200px", "300px"),
                 *(box(f"height: 10px; background: {color}") for color in SYSTEM))
SCHEMES = {"unset": "", "both": ":root { color-scheme: light dark }", "dark-one": ":root { color-scheme: dark }",
           "only-dark": ":root { color-scheme: only dark }", "only-light": ":root { color-scheme: only light }"}
SCHEME_PAGE = (box("height: 20px; background: Canvas; border: 5px solid"),
               box("height: 20px; background: light-dark(#006300, #000063)"),
               ["p", "margin: 0", "ab"],
               box("color-scheme: dark", box("height: 10px; background: light-dark(#630000, #636300)"),
                   box("height: 10px; background: CanvasText")),
               box("color-scheme: light dark; height: 10px; background: light-dark(#00c0c0, #c000c0)"))
for scheme, rule in SCHEMES.items():
    add_in_all_media(f"scheme-{scheme}", SMALL + rule + " body { color: CanvasText }", *SCHEME_PAGE)
add_in_all_media("scheme-of-the-print-rule", SMALL + "@media print { :root { color-scheme: dark } }", *SCHEME_PAGE)
add_in_all_media("scheme-and-initial-color", SMALL + SCHEMES["both"], ["p", "margin: 0", "ab"],
                 ["p", "margin: 0; color: initial", "cd"], ["p", "margin: 0; color: #00c800", "ef"])
add_in_all_media("initial-color", SMALL + "p { margin: 0; color: initial }", ["p", "", "ab"],
                 ["p", "color-scheme: dark; background: #808080", "cd"],
                 ["p", "color-scheme: light dark; background: #808080", "ef"])
for scheme in ("unset", "both", "dark-one"):
    add_in_all_media(f"scheme-{scheme}-without-a-color", SMALL + SCHEMES[scheme] + " body { color: unset }",
                     ["p", "margin: 0; background: #808080", "ab"])
add_in_all_media("page-box", "@page { size: 300px 200px; margin: 40px; background: #ffff00; border: 5px solid "
                 "light-dark(#006300, #000063); @top-left { content: 'ab'; font: 20px Ahem; "
                 "background: light-dark(#00c0c0, #c000c0) } } :root { color-scheme: light dark }",
                 box("height: 30px; background: #0000c8"))
add_in_all_media("root-background", SMALL + SCHEMES["both"] + " html { background: light-dark(#e0e0ff, #202040) }",
                 box("height: 30px; background: #0000c8"))
add_in_all_media(
    "features", SMALL + "p { margin: 0; display: none; height: 10px }"
    "@media (forced-colors: active) { .a { display: block; background: #c00000 } }"
    "@media (forced-colors: none) { .b { display: block; background: #00c000 } }"
    "@media (prefers-color-scheme: dark) { .c { display: block; background: #0000c0 } }"
    "@media (prefers-color-scheme: light) { .d { display: block; background: #c0c000 } }",
    *(["p." + name, ""] for name in "abcd"))
add_in_all_media("adjust-none", SMALL + "p { margin: 0; color: #c80000; background: #00c800 }",
                 ["p", "forced-color-adjust: none", "ab"], ["p", "", "cd"],
                 ["p", "forced-color-adjust: preserve-parent-color", "ef"])
add_in_all_media("elements", SMALL + "a, mark { font: 20px/1 Ahem; text-decoration: none }",
                 ["div", "", ["a", {"href": "https://example.com/"}, "ab"]], ["div", "", ["mark", "", "cd"]],
                 ["div", "width: 60px; border: 3px solid ButtonBorder; background: ButtonFace; color: ButtonText", "ef"])
add_in_all_media("modal", SMALL + "dialog { border: 4px solid #c00000; padding: 0; width: 80px; height: 40px;"
                 "background: #ffff00 } dialog::backdrop { background: #80c0ff }",
                 box("height: 60px; background: #00c800"), ["dialog", {"id": "d"}, "ab"], shown=["d"])

# Boxes with an anchor. The pages are 220 pixels wide and 120 high.
ANCHOR = SMALL + ("#b { anchor-name: --b; width: 40px; height: 20px; margin-left: 30px; background: #0000c8 }"
                  "#m { width: 60px; height: 16px; margin: 0; border: 0; padding: 0; background: #c80000; "
                  "position: absolute; position-anchor: --b; ")
B, M = ["div", {"id": "b"}], ["div", {"id": "m"}]
POPOVER = ["div", {"id": "m", "popover": "manual"}]


def after(height: int) -> list:
    return box(f"height: {height}px; background: #e0e0e0")


PLACES = {
    "function": "inset: auto; top: anchor(bottom); left: anchor(left) }",
    "area": "inset: auto; position-area: bottom span-right }",
    "flip": "inset: auto; position-area: top span-right; position-try-fallbacks: flip-block }",
    "always": "inset: auto; top: anchor(bottom); left: anchor(left); position-visibility: always }",
    "no-overflow": "inset: auto; top: anchor(bottom); left: anchor(left); position-visibility: no-overflow }",
}
for place, rule in PLACES.items():
    for page, height in {"first": 30, "second": 150, "third": 270}.items():
        add(f"anchor-{place}-{page}-page", ANCHOR + rule, after(height), B, M, after(60))
    add(f"anchor-{place}-popover-second-page", ANCHOR + rule, after(150), B, POPOVER, after(60), shown=["m"])
    add(f"anchor-{place}-scrolled", ANCHOR + rule, after(150), B, M, after(2000), scroll=["", 130])
    add(f"anchor-{place}-at-the-end-of-a-page", ANCHOR + rule, after(95), B, M, after(60))
    add(f"anchor-{place}-fixed", ANCHOR + "position: fixed; " + rule, after(30), B, M, after(150))
add("anchor-moved-by-a-break", ANCHOR + PLACES["function"], after(90), box("break-before: page", B), M, after(60))
add("anchor-in-a-relative-box", ANCHOR + PLACES["function"], after(130),
    box("position: relative; padding: 10px", B, M), after(60))
add("anchor-on-a-page-of-its-own", ANCHOR + "}", after(150), B, ["div", {"id": "m", "style": "left: 5px"}])
SCROLLER = "width: 120px; height: 50px; overflow: hidden; border: 2px solid #101010"
for scroller, (before, top) in {"shows": (150, 0), "hides": (150, 60), "shows-on-the-first-page": (20, 0),
                                "hides-on-the-first-page": (20, 60)}.items():
    add(f"anchor-in-a-scroller-that-{scroller}", ANCHOR + PLACES["function"], after(before),
        box(SCROLLER, box(f"height: {top}px"), B, box("height: 200px")), M, after(30))
add("anchor-in-a-body-that-scrolls", ANCHOR + PLACES["function"] + " html { overflow: hidden } body { overflow: hidden;"
    " height: 60px }", after(100), B, M, after(60))
for tag in ("html", "body"):
    add(f"anchor-with-overflow-on-{tag}", ANCHOR + PLACES["function"] + f" {tag} {{ overflow: auto }}",
        after(150), B, M, after(60))

# A page area with a height that is not a whole number.
for height in ("200.2", "200.5", "200.8"):
    add(f"page-of-{height}", f"@page {{ size: 300px {height}px; margin: 40px }}", after(300),
        box("height: 20px; background: #c80000"), after(100))
add("page-of-200.3-for-a-wide-box", "@page { size: 300px 200.3px; margin: 40px }",
    box("width: 253px; height: 400px; background: #e0e0e0"), box("height: 20px; background: #c80000"))

# The top layer without an anchor.
TOP = SMALL + "#m { width: 60px; height: 16px; border: 0; padding: 0; background: #c80000; "
for name, rule in {"static": "inset: auto; margin: 0 }", "default": "}", "bottom": "inset: auto 0 0 auto; margin: 0 }",
                   "absolute": "position: absolute; inset: auto; margin: 0 }",
                   "absolute-top": "position: absolute; inset: 10px auto auto 20px; margin: 0 }",
                   "static-margin": "inset: auto; margin: 7px }", "static-left": "inset: auto auto auto 20px; margin: 0 }",
                   "static-top": "inset: 10px auto auto auto; margin: 0 }"}.items():
    for page, height in {"first": 30, "second": 150}.items():
        add(f"popover-{name}-{page}-page", TOP + rule, after(height), POPOVER, after(60), shown=["m"])
add("popover-static-in-a-relative-box", TOP + "inset: auto; margin: 0 }", after(20),
    box("position: relative; padding: 10px 15px", POPOVER), after(130), shown=["m"])
add("popover-static-scrolled", TOP + "inset: auto; margin: 0 }", after(150), POPOVER, after(2000), shown=["m"],
    scroll=["", 130])
for name, rule in {"static": "position: fixed; inset: auto; margin: 0 }", "static-absolute": "position: absolute; "
                   "inset: auto; margin: 0 }"}.items():
    for page, height in {"first": 30, "second": 150}.items():
        add(f"{name}-box-{page}-page", TOP + rule, after(height), M, after(60))
add("popover-static-rtl", TOP + "inset: auto; margin: 0 } html { direction: rtl }", after(30), POPOVER, shown=["m"])
add("popover-static-rtl-body", TOP + "inset: auto; margin: 0 } body { direction: rtl }", after(30), POPOVER, shown=["m"])
add("popover-static-in-centred-text", TOP + "inset: auto; margin: 0 }", after(30),
    box("text-align: center", POPOVER), box("display: flex; justify-content: flex-end", "ab"), shown=["m"])
add("popover-static-in-a-flex-box", TOP + "inset: auto; margin: 0 }", after(30),
    box("display: flex; justify-content: flex-end; align-items: center; height: 60px", POPOVER), shown=["m"])
FIXED = TOP + "position: fixed; margin: 0; "
for name, rule in {"static": "}", "static-left": "left: 20px }", "top-10": "top: 10px }", "top-110": "top: 110px }",
                   "top-150": "top: 150px }", "top-270": "top: 270px }", "bottom": "bottom: 10px }",
                   "bottom-below": "bottom: -30px }", "bottom-150-below": "bottom: -150px }"}.items():
    add(f"fixed-{name}-on-four-pages", FIXED + rule, after(150), M, after(300))
add("fixed-static-after-a-break", FIXED + "}", after(50), box("break-before: page", M), after(200))

# Scroll timelines.
BAR = SMALL + ("@keyframes grow { from { width: 10px } to { width: 200px } }"
               "#m { height: 16px; background: #c80000; animation: grow linear both; ")
ROOT = BAR + "animation-timeline: scroll(root) }"
for scroll in (0, 100, 700):
    add(f"timeline-root-scrolled-{scroll}", ROOT, M, after(1500), scroll=["", scroll])
add("timeline-root-one-page", ROOT, M, after(40))
add("timeline-root-second-page", ROOT, after(150), M, after(300), scroll=["", 0])
LETTER = BAR.replace(SMALL, "")
for name, rule in {"width": "animation-timeline: scroll(root) }", "fixed": "position: fixed; width: 100%; "
                   "animation-timeline: scroll(root) }", "view": "animation-timeline: view() }"}.items():
    for scroll in (0, 100, 300, 700):
        for height in (1300, 3000):
            add(f"timeline-{name}-on-letter-paper-{height}-scrolled-{scroll}", LETTER + rule, M, after(height),
                scroll=["", scroll])
for scroll in (0, 100):
    add(f"timeline-scroller-scrolled-{scroll}", BAR + "animation-timeline: scroll() }",
        ["div", {"id": "s", "style": SCROLLER}, M, box("height: 250px")], scroll=["s", scroll])
    add(f"timeline-view-in-a-scroller-scrolled-{scroll}", BAR + "animation-timeline: view() }",
        ["div", {"id": "s", "style": SCROLLER}, box("height: 90px"), M, box("height: 250px")], scroll=["s", scroll])
    add(f"timeline-view-scrolled-{scroll}", BAR + "animation-timeline: view() }",
        after(50), M, after(900), scroll=["", scroll])

# A colour that keyframes name.
for scheme in ("both", "dark-one"):
    add_in_all_media(f"scheme-{scheme}-in-keyframes", SMALL + SCHEMES[scheme] + "@keyframes hold { from, to { "
                     "background-color: light-dark(#006300, #000063); border-color: CanvasText } }"
                     "p { margin: 0; height: 20px; border: 5px solid; animation: hold 1s both paused }", ["p", ""])
add_in_all_media("page-box-system-colors", "@page { size: 300px 200px; margin: 40px; border: 5px solid CanvasText;"
                 "@top-left { content: 'ab'; font: 20px Ahem; color: ButtonText; background: ButtonFace } }",
                 box("height: 30px; background: #0000c8"))

# What runs in the window after the page was printed.
WATCH = SMALL + ("@keyframes enter { from { background-color: #ff0000 } to { background-color: #0000ff } }"
                 "@media print { .hidden { display: none } } ")
MOVES = {
    "transition": "background: #0000ff; transition: background-color 1000s linear }} @starting-style {{ {0} "
                  "{{ background: #ff0000 }} }}",
    "animation": "background: #0000ff; animation: enter 1000s linear both }}",
}
for move, rule in MOVES.items():
    for paper, name in {"hidden": "div.hidden", "shown": "div"}.items():
        for state, ends in {"finished": True, "running": False}.items():
            what = f"after-a-{state}-{move}-of"
            add(f"{what}-a-{paper}-box", WATCH + "#t { height: 20px; " + rule.format("#t"),
                [name, {"id": "t"}], after=["t", "", ends])
            add(f"{what}-a-box-in-a-{paper}-box", WATCH + "#t { height: 20px; " + rule.format("#t"),
                [name, "", ["p", {"id": "t"}]], after=["t", "", ends])
            add(f"{what}-the-backdrop-of-a-{paper}-dialog", WATCH + "#t::backdrop { " + rule.format("#t::backdrop"),
                [name.replace("div", "dialog"), {"id": "t"}, "ab"], shown=["t"], after=["t", "::backdrop", ends])
            add(f"{what}-the-backdrop-of-a-{paper}-popover", WATCH + "#t::backdrop { " + rule.format("#t::backdrop"),
                [name, {"id": "t", "popover": "manual"}, "ab"], shown=["t"], after=["t", "::backdrop", ends])
            add(f"{what}-before-in-a-{paper}-box", WATCH + "#t::before { content: 'ab'; " + rule.format("#t::before"),
                [name, {"id": "t"}], after=["t", "::before", ends])

# A popover that is leaving.
LEAVE = WATCH + ("#t { width: 60px; height: 16px; border: 0; padding: 0; margin: 0; inset: 0 auto auto 0; "
                 "background: #0000ff; transition: background-color 1000s linear, display 1000s allow-discrete, "
                 "overlay 1000s allow-discrete } #t:not(:popover-open) { background: #ff0000 }")
for paper, name in {"hidden": "div.hidden", "shown": "div"}.items():
    add(f"after-a-running-exit-of-a-{paper}-popover", LEAVE, [name, {"id": "t", "popover": "manual"}], after(30),
        shown=["t"], closed=["t"], after=["t", "", False])

SHOW = """((ids, scroll) => {
  for (const id of ids) {
    const element = document.getElementById(id);
    if (element.tagName === 'DIALOG') element.showModal(); else element.showPopover();
  }
  if (scroll) {
    const [id, top] = scroll;
    (id ? document.getElementById(id) : document.documentElement).scrollTo({top, behavior: 'instant'});
  }
})(%s, %s)"""
FRAMES = """(async () => { for (let i = 0; i < 4; i++) await new Promise(done => requestAnimationFrame(done)) })()"""
WATCHED = """((id, pseudo) => {
  const element = document.getElementById(id);
  window.seen = [];
  for (const name of ['animationstart', 'animationcancel', 'animationend', 'transitionrun', 'transitionstart',
                      'transitioncancel', 'transitionend'])
    element.addEventListener(name, event => { if (event.pseudoElement === pseudo) window.seen.push(name) });
  window.running = () => document.getAnimations().filter(one => one.effect.target === element
      && (one.effect.pseudoElement ?? '') === pseudo && one.playState === 'running').length;
})(%s, %s)"""
FINISH = "for (const one of document.getAnimations()) one.finish()"
LOOK = """((id, pseudo) => ({color: getComputedStyle(document.getElementById(id), pseudo || null).backgroundColor,
  running: window.running(), events: window.seen.splice(0)}))(%s, %s)"""


PLACE = """(id => {
  const {x, y, width, height} = document.getElementById(id).getBoundingClientRect();
  return [x, y, width, height];
})(%s)"""
PALETTE = """Object.fromEntries(%s.map(name => {
  const element = document.createElement('div');
  element.style.color = name;
  document.body.append(element);
  const color = getComputedStyle(element).color.match(/[0-9.]+/g).slice(0, 3).map(Number);
  element.remove();
  return [name, color];
}))"""
PALETTE_NAMES = ["Canvas", "CanvasText", "LinkText", "GrayText", "Highlight", "HighlightText", "ButtonFace", "ButtonText"]


def capture(base, chrome_path: Path, only: str | None) -> tuple[dict, dict, list[str]]:
    ahem = base64.b64encode((pages.ROOT / "crates/div-text/fonts/Ahem.ttf").read_bytes()).decode()
    face = f"@font-face {{ font-family: Ahem; src: url(data:font/ttf;base64,{ahem}) }}"
    shared, results, problems = {"palettes": {}}, {}, []
    with tempfile.TemporaryDirectory(prefix="div-print-state-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(f"<!DOCTYPE html><html><head><style>{face}</style></head><body></body></html>",
                        encoding="utf-8")
        with base.LinuxChrome(chrome_path) as chrome:
            for name, case in CASES.items():
                if only and not name.startswith(only):
                    continue
                options = case["options"]
                features = [{"name": key, "value": value} for key, value in options.get("media", {}).items()]
                chrome.client.command("Emulation.setEmulatedMedia", {"features": features})
                chrome.load(page)
                css = json.dumps(pages.RESET + case["css"])
                if chrome.evaluate(pages.BUILD % (css, json.dumps(case["body"])), await_promise=True) != 1:
                    raise SystemExit("Ahem is not there")
                watched = tuple(json.dumps(part) for part in options.get("after", [])[:2])
                if watched:
                    chrome.evaluate(WATCHED % watched)
                chrome.evaluate(SHOW % (json.dumps(options.get("shown", [])), json.dumps(options.get("scroll"))))
                chrome.evaluate(FRAMES, await_promise=True)
                for one in options.get("closed", []):
                    chrome.evaluate(f"document.getElementById({json.dumps(one)}).hidePopover()")
                    chrome.evaluate(FRAMES, await_promise=True)
                shared["window"] = chrome.evaluate("[innerWidth, innerHeight]")
                if features and features[0]["name"] == "forced-colors":
                    scheme = features[1]["value"]
                    shared["palettes"][scheme] = chrome.evaluate(PALETTE % json.dumps(PALETTE_NAMES))
                looks = {}
                if options.get("shown"):
                    looks["places"] = [chrome.evaluate(PLACE % json.dumps(one)) for one in options["shown"]]
                if watched:
                    if options["after"][2]:
                        chrome.evaluate(FINISH)
                    chrome.evaluate(FRAMES, await_promise=True)
                    looks["before"] = chrome.evaluate(LOOK % watched)
                printed = chrome.client.command("Page.printToPDF", {
                    "printBackground": True, "preferCSSPageSize": True, "paperWidth": 8.5, "paperHeight": 11,
                    "generateTaggedPDF": False})
                if watched:
                    chrome.evaluate(FRAMES, await_promise=True)
                    looks["after"] = chrome.evaluate(LOOK % watched)
                try:
                    read = pages.read(base64.b64decode(printed["data"]))
                except SystemExit as problem:
                    problems.append(f"{name}: {problem}")
                    continue
                results[name] = {"css": pages.RESET + case["css"], "body": case["body"], "options": options,
                                 "pages": read, **looks}
    return shared, results, problems


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    parser.add_argument("--only", help="record only the cases whose names start so")
    args = parser.parse_args()
    if os.name == "nt":
        raise SystemExit("Linux only")
    if args.output.exists():
        raise SystemExit(f"{args.output} exists")
    spec = importlib.util.spec_from_file_location("capture_document_root_oracle", pages.BASE)
    base = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(base)
    shared, results, problems = capture(base, args.chrome, args.only)
    if capture(base, args.chrome, args.only) != (shared, results, problems):
        raise SystemExit("the two runs differ")
    for problem in problems:
        print(problem, file=sys.stderr)
    rows = [f" {json.dumps(name)}: {json.dumps(value, separators=(',', ':'))}" for name, value in results.items()]
    head = json.dumps({"chromium": base.CHROMIUM_VERSION, "platform": "macos" if sys.platform == "darwin" else "linux", **shared,
                       "chrome_sha256": hashlib.sha256(args.chrome.read_bytes()).hexdigest()})[:-1]
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with open(args.output, "x", encoding="utf-8", newline="\n") as output:
        output.write(f"{head}, \"cases\": {{\n" + ",\n".join(rows) + "\n}}\n")
    print(f"{len(results)} cases")
    return 1 if problems else 0


if __name__ == "__main__":
    raise SystemExit(main())
