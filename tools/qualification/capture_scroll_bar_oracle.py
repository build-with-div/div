#!/usr/bin/env python3
"""Record what the mouse does on the scroll bars of pinned Chromium 147.

The inputs are trusted ones, from the DevTools input domain
(`Input.dispatchMouseEvent`), to a headless browser. A scenario loads one of
the pages, sends its steps, and after each step waits until no scroll offset
changes any more. It records

- `scenarios`: the offsets, the events in their order (moves of the content
  are only listed as `scrolled`), what matches `:hover` and `:active`, the
  focus and the selected text after every step;
- `places`: where single presses of a page's bars take it, and drags;
- `let_go`: how far beside its bar a held thumb goes back to where it was
  pressed;
- `colours`: the pixels of a bar's parts while the pointer is on them or
  holds them;
- `times`: when a held part starts to repeat, how fast it then scrolls, and
  how long one step takes. They depend on the frames, so every value of
  `RUNS` runs is written down. Everything else must be the same in two runs.

At a scale other than 1 the browser runs with `--force-device-scale-factor`
(RFC 0010). The Linux browser runs in a network namespace with only loopback.
`crates/divui/tests/scroll_bar_oracle.rs` replays the record.

    python tools/qualification/capture_scroll_bar_oracle.py --chrome CHROME \\
        --profile-root FOLDER

Add --pointer-gaps to record only the supplementary selection and middle
button cases in pointer-gaps-PLATFORM.json, leaving the original files alone.
"""

from __future__ import annotations

import argparse
import base64
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import sys
from threading import Lock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import oracle_browser
import oracle_browsers
import pointer_gap_cases

FIXTURES = oracle_browser.ROOT / "tests/fidelity/fixtures/scroll-bar-v1"
WIDTH, HEIGHT = 640, 480
SCALES = (1.0, 1.5)
RUNS = 5

# A page is the children of `<body>`: `[tag, {attribute: value}, [children]]`,
# or a string of text. Every box is on whole pixels at both scales.
BOX = "position:absolute;left:20px;top:20px;width:215px;height:215px;overflow:scroll;"
CONTROL = BOX + "box-sizing:border-box;border:0;padding:0;margin:0;font:16px/20px sans-serif;"


def div(id_: str, style: str, *children, **attributes) -> list:
    return ["div", {"id": id_, "style": style, **attributes}, list(children)]


def content(width: int = 800, height: int = 800) -> list:
    return div("in", f"width:{width}px;height:{height}px")


def box(style: str = "", *children, **attributes) -> list:
    return div("box", BOX + style, *(children or (content(),)), **attributes)


LINES = "\n".join(f"line {n}" for n in range(60))
OPTIONS = [["option", {"id": f"o{n}", "style": "height:20px;min-height:0;padding:0"},
            [f"option {n}"]] for n in range(40)]
# Something to hold the focus and the selection.
FIELD = ["input", {"id": "field", "value": "text",
                   "style": "position:absolute;left:300px;top:20px;width:100px"}, []]
WORDS = ["p", {"id": "words", "style": "position:absolute;left:300px;top:60px;margin:0"},
         ["some words"]]

PAGES = {
    "box": [box()],
    "opaque": [box("background:white")],
    "rtl": [box("direction:rtl")],
    "vertical-rl": [box("writing-mode:vertical-rl")],
    "vertical-lr": [box("writing-mode:vertical-lr")],
    "bordered": [box("box-sizing:border-box;border:6px solid blue;padding:10px")],
    "thin": [box("scrollbar-width:thin")],
    "zoomed": [box("zoom:1.5")],
    "scaled": [box("transform:scale(1.5);transform-origin:0 0")],
    "turned": [box("transform:rotate(90deg)")],
    "mirrored": [box("transform:scaleX(-1)")],
    "nested": [box("", div("in", "width:800px;height:800px;box-sizing:border-box;padding:10px",
                           div("inner", "width:135px;height:135px;overflow:scroll",
                               div("deep", "width:400px;height:400px"))))],
    "text-area": [["textarea", {"id": "box", "style": CONTROL + "resize:none;white-space:pre"},
                   [LINES]]],
    "text-area-disabled": [["textarea", {
        "id": "box", "disabled": "", "style": CONTROL + "resize:none;white-space:pre"}, [LINES]]],
    "list": [["select", {"id": "box", "multiple": "", "style": CONTROL + "overflow:auto"},
              OPTIONS]],
    "list-disabled": [["select", {"id": "box", "multiple": "", "disabled": "",
                                  "style": CONTROL + "overflow:auto"}, OPTIONS]],
    "snap": [box("scroll-snap-type:y mandatory",
                 *(div(f"s{n}", "height:150px;scroll-snap-align:start") for n in range(8)))],
    "smooth": [box("scroll-behavior:smooth")],
    "short": [box("height:75px")],
    "no-thumb": [box("height:55px")],
    "nothing-to-scroll": [box("", content(20, 20))],
    "uneven": [box("height:218px", content(3000, 3000))],
    "page": [content(2000, 2000)],
    "popover": [box("margin:0;padding:0;border:0;right:auto;bottom:auto", popover="")],
    "inert": [box(inert="")],
    "no-pointer-events": [box("pointer-events:none")],
    "focusable": [box(tabindex="0")],
    "draggable": [div("around", "", box(), draggable="true")],
    "link": [["a", {"id": "a", "href": "#x"}, [box()]]],
}

SCRIPT = """
const PAGE = %(page)s;
const make = (parent, node) => {
  if (typeof node === 'string') { parent.append(node); return; }
  const [tag, attributes, children] = node;
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
  parent.append(element);
  for (const child of children) make(element, child);
};
for (const node of PAGE) make(document.body, node);
const box = document.getElementById('box'), inside = document.getElementById('in'),
  inner = document.getElementById('inner'), field = document.getElementById('field'),
  words = document.getElementById('words');
const name = t => t === document ? '#document' : t === window ? 'window' :
  t?.nodeType === Node.TEXT_NODE ? name(t.parentElement) + '/0' : t ? t.id || t.localName : '';
let events = [], scrolled = new Set(), frames = [];
for (const type of ['pointerover', 'pointerdown', 'pointermove', 'pointerup', 'pointercancel',
    'pointerout', 'gotpointercapture', 'lostpointercapture', 'mouseover', 'mousedown',
    'mousemove', 'mouseup', 'mouseout', 'click', 'auxclick', 'dblclick', 'contextmenu', 'focus',
    'blur', 'selectstart', 'input', 'change', 'dragstart', 'scrollend']) {
  window.addEventListener(type, e => {
    if (e.target === window) return;
    events.push(e instanceof MouseEvent ? `${type} ${name(e.target)} ${e.button} ${e.buttons}`
      : `${type} ${name(e.target)}`);
  }, true);
}
window.addEventListener('scroll', e => {
  scrolled.add(name(e.target));
  const top = e.target === document ? scrollY : e.target.scrollTop;
  frames.push([performance.now(), top]);
}, true);
const offsets = () => {
  const found = {};
  for (const id of ['box', 'inner']) {
    const e = document.getElementById(id);
    if (e) found[id] = [e.scrollLeft, e.scrollTop];
  }
  found.page = [scrollX, scrollY];
  return found;
};
const last = selector => name([...document.querySelectorAll(selector)].at(-1));
const report = () => {
  const result = {offsets: offsets(), events, scrolled: [...scrolled], hover: last(':hover'),
    active: last(':active'), focus: name(document.activeElement), selected: String(getSelection())};
  events = []; scrolled = new Set();
  return result;
};
"""

# What a scenario does besides inputs. The test of Div does the same by name.
SCRIPTS = {
    "focus-field": "field.focus()",
    "focus-box": "box.focus()",
    "select-words": "field.focus(); getSelection().selectAllChildren(words)",
    "scroll-300": "box.scrollTop = 300",
    "scroll-end": "box.scrollTop = 99999",
    "scroll-both": "box.scrollTop = 200; box.scrollLeft = 200",
    "scroll-inner-end": "inner.scrollTop = 99999",
    "taller": "inside.style.height = '1600px'",
    "remove": "box.remove()",
    "hide-overflow": "box.style.overflow = 'hidden'",
    "disable": "box.disabled = true",
    "show": "box.showPopover()",
    "prevent": "for (const t of ['pointerdown', 'mousedown'])"
               " box.addEventListener(t, e => e.preventDefault())",
    "prevent-pointer": "box.addEventListener('pointerdown', e => e.preventDefault())",
    "capture": "box.addEventListener('pointerdown', e => words.setPointerCapture(e.pointerId))",
}


def do(*names):
    return [("do", name) for name in names]


def drag(*points):
    """Move to the first point, press, move through the others, release."""
    first, *rest = points
    return [("move", *first), ("down", *first), *(("move", *p) for p in rest),
            ("up", *(rest[-1] if rest else first))]


THUMB, TRACK, ARROW, BACK = (227, 60), (227, 180), (227, 210), (227, 25)
AWAY = ("move", 101, 100)

# name: (page, steps)
SCENARIOS = {
    "drag": ("box", do("select-words") + drag(THUMB, (227, 61), (227, 80), (227, 97), (250, 97),
                                              (227, 400), (227, 900), (227, -300), (227, 90))
             + [AWAY]),
    "drag-opaque": ("opaque", drag(THUMB, (227, 61), (227, 80), (227, 90))),
    "drag-far": ("box", do("scroll-both") + drag((227, 100), (227, 110), (330, 110), (380, 110),
                                                 (639, 110), (900, 110), (227, 110), (110, 110),
                                                 (60, 110), (-200, 110), (227, 120))),
    "drag-far-along-x": ("box", do("scroll-both") + drag((100, 227), (110, 227), (110, 330),
                                                         (110, 380), (110, 700), (110, 110),
                                                         (110, 60), (900, 227), (110, 227))),
    "release-over-content": ("box", do("focus-field") + drag(THUMB, (100, 80)) + [AWAY]),
    "release-outside": ("box", do("focus-field") + drag(THUMB, (227, 80), (227, 700))),
    "there-and-back": ("box", drag(THUMB, (227, 80), THUMB)),
    "press-thumb": ("box", do("select-words") + drag(THUMB)),
    "click-arrow": ("box", do("select-words") + drag(ARROW)),
    "click-track": ("box", do("select-words") + drag(TRACK)),
    "two-buttons": ("box", [("move", *THUMB), ("down", *THUMB), ("down", *THUMB, 2),
                            ("up", *THUMB, 2), ("move", 227, 80), ("up", 227, 80)]),
    "secondary": ("box", do("focus-field") + [("move", *TRACK), ("down", *TRACK, 2),
                                              ("up", *TRACK, 2)]),
    "secondary-moved": ("box", [("move", *TRACK), ("down", *TRACK, 2), ("move", 100, 100),
                                ("up", 100, 100, 2)]),
    "press-content-release-on-bar": ("box", [("move", 100, 100), ("down", 100, 100),
                                             ("move", *THUMB), ("up", *THUMB)]),
    "corner": ("box", do("focus-field") + drag((228, 228))),
    "scrolled-while-held": ("box", drag(THUMB, (227, 80))[:-1] + do("scroll-300")
                            + [("move", 227, 81), ("move", 227, 85), ("up", 227, 85)]),
    "taller-while-held": ("box", drag(THUMB, (227, 80))[:-1] + do("taller")
                          + [("move", 227, 81), ("move", 227, 85), ("up", 227, 85)]),
    "removed-while-held": ("box", do("focus-field") + drag(THUMB, (227, 80))[:-1] + do("remove")
                           + [("move", 227, 81), ("move", 227, 85), ("up", 227, 85), AWAY]),
    "hidden-while-held": ("box", drag(THUMB, (227, 80))[:-1] + do("hide-overflow")
                          + [("move", 227, 81), ("move", 227, 85), ("up", 227, 85), AWAY]),
    "disabled-while-held": ("list", drag((227, 50), (227, 60))[:-1] + do("disable")
                            + [("move", 227, 70), ("up", 227, 70)]),
    "prevented": ("box", do("focus-field", "prevent") + drag(THUMB, (227, 80)) + drag(ARROW)),
    "pointer-prevented": ("box", do("focus-field", "prevent-pointer") + drag(THUMB, (227, 80))),
    "captured": ("box", do("capture") + drag(THUMB, (227, 80)) + [("move", 227, 90)]),
    "nothing-to-scroll": ("nothing-to-scroll", do("focus-field") + drag(THUMB, (227, 80))
                          + drag(ARROW)),
    "inert": ("inert", do("focus-field") + drag(THUMB, (227, 80))),
    "no-pointer-events": ("no-pointer-events", drag(THUMB, (227, 80))),
    "focusable": ("focusable", do("focus-field") + drag(THUMB, (227, 80))),
    "draggable": ("draggable", do("focus-field") + drag(THUMB, (227, 80), (100, 90))),
    "link": ("link", do("focus-field") + drag(THUMB, (227, 80)) + drag(TRACK)),
    "text-area": ("text-area", do("focus-field") + drag((227, 50), (227, 80)) + [AWAY]),
    "text-area-disabled": ("text-area-disabled", do("focus-field")
                           + drag((227, 50), (227, 80)) + [AWAY]),
    "list": ("list", do("focus-field") + drag((227, 50), (227, 80)) + [AWAY]),
    "list-disabled": ("list-disabled", do("focus-field") + drag((227, 50), (227, 80)) + [AWAY]),
    "page": ("page", do("select-words") + drag((632, 60), (632, 80)) + [AWAY]),
    "inner-at-end": ("nested", do("scroll-inner-end") + drag((157, 140))),
    "snap-drag": ("snap", drag(THUMB, (227, 71)) + drag((227, 70), (227, 71))),
    # Short presses: what a held part does here varies from run to run.
    "snap-arrow": ("snap", [("move", *ARROW), ("tap", *ARROW, 1), ("tap", *ARROW, 1),
                            ("move", *BACK), ("tap", *BACK, 1)]),
    "snap-track": ("snap", [("move", *TRACK), ("tap", *TRACK, 1), ("tap", *TRACK, 1)]),
    "smooth": ("smooth", drag(THUMB, (227, 80)) + drag(ARROW) + drag(TRACK)),
    "uneven": ("uneven", drag((227, 212)) + drag((227, 190)) + drag((227, 190)) + drag((227, 190))
               + drag((227, 41)) + do("scroll-end") + drag((227, 41)) + drag((227, 41))),
    "shift": ("box", [("move", 227, 150), ("down", 227, 150, 1, 8), ("move", 227, 160),
                      ("up", 227, 160)]),
    "shift-before-thumb": ("box", do("scroll-end") + [
        ("move", 227, 41), ("down", 227, 41, 1, 8), ("up", 227, 41)]),
    "shift-thumb": ("box", [("move", *THUMB), ("down", *THUMB, 1, 8), ("move", 227, 80),
                            ("up", 227, 80)]),
    "quick-arrows": ("box", [("move", *ARROW), ("tap", *ARROW, 3)]),
    "quick-tracks": ("box", [("move", *TRACK), ("tap", *TRACK, 2)]),
    "quick-there-and-back": ("box", [("move", *ARROW), ("tap", *ARROW, 2), ("tap", *BACK, 1)]),
}

# name: (page, what to do first, points to press, drags)
PLACES = {
    "box": ("box", [], [ARROW, TRACK, (227, 101), (227, 21), (210, 227), (180, 227)],
            [[THUMB, (227, 80)], [(60, 227), (80, 227)]]),
    "both-from-the-middle": ("box", ["scroll-both"], [BACK, (227, 45), ARROW, TRACK, (25, 227),
                                                      (45, 227), (210, 227), (190, 227)],
                             [[(227, 100), (227, 93)], [(100, 227), (93, 227)]]),
    "rtl": ("rtl", [], [(27, 210), (27, 180), (225, 227), (40, 227), (100, 227)],
            [[(27, 60), (27, 80)], [(205, 227), (180, 227)]]),
    "vertical-rl": ("vertical-rl", [], [(227, 210), (227, 180), (27, 227), (100, 227)],
                    [[(227, 60), (227, 80)], [(190, 227), (170, 227)]]),
    "vertical-lr": ("vertical-lr", [], [(227, 210), (210, 227)], [[(60, 227), (80, 227)]]),
    "bordered": ("bordered", [], [(221, 204), (221, 170), (204, 221)],
                 [[(221, 60), (221, 80)], [(60, 221), (80, 221)]]),
    "thin": ("thin", [], [(230, 218), (230, 180), (218, 230)], [[(230, 60), (230, 80)]]),
    "zoomed": ("zoomed", [], [(341, 320), (341, 250), (320, 341)], [[(341, 90), (341, 120)]]),
    "scaled": ("scaled", [], [(331, 310), (331, 250), (310, 331)], [[(331, 80), (331, 110)]]),
    "turned": ("turned", [], [(45, 227), (75, 227), (28, 210)], [[(195, 227), (175, 227)]]),
    "mirrored": ("mirrored", [], [(28, 210), (28, 180), (45, 227)], [[(28, 60), (28, 80)]]),
    "nested": ("nested", [], [(157, 140), (157, 120), (140, 157), (227, 210)],
               [[(157, 60), (157, 70)], [(227, 60), (227, 70)]]),
    # Focused before, or the caret comes into view while the step runs.
    "text-area": ("text-area", ["focus-box"], [(227, 210), (227, 180)], [[(227, 50), (227, 80)]]),
    "list": ("list", [], [(227, 225), (227, 180)], [[(227, 50), (227, 80)]]),
    "short": ("short", [], [(227, 70), (227, 58), (227, 50), (227, 45)],
              [[(227, 50), (227, 55)], [(60, 87), (80, 87)]]),
    "no-thumb": ("no-thumb", [], [(227, 55), (227, 42), (227, 40), (227, 38), (227, 25)], []),
    "page": ("page", [], [(632, 455), (632, 300), (615, 472), (300, 472)],
             [[(632, 60), (632, 80)], [(60, 472), (80, 472)]]),
    "popover": ("popover", ["show"], [ARROW, TRACK], [[THUMB, (227, 80)]]),
}

COLOUR_SCHEMES = {"light": "", "dark": "color-scheme:dark"}
# The parts of `box`, scrolled by one pixel, and a pixel of each.
PARTS = {"thumb": (227.5, 60), "track": (227.5, 170), "button-start": (222, 24),
         "arrow-start": (227.5, 30), "button-end": (222, 214), "arrow-end": (227.5, 212),
         "other-thumb": (60, 227.5)}


class Page:
    def __init__(self, browser, root):
        self.browser, self.root = browser, root
        self.held = 0

    def load(self, name: str, style: str = "") -> None:
        tree = json.loads(json.dumps(PAGES[name] + [FIELD, WORDS]))
        if style:
            tree[0][1]["style"] += style
        html = ("<!DOCTYPE html><html><head><meta charset=utf-8><style>body { margin: 0 }</style>"
                "</head><body><script>" + SCRIPT % {"page": json.dumps(tree)}
                + "</script></body></html>")
        # The page's own script element would be in `:hover` paths only if it had a box.
        path = self.root.page(f"{name}-{oracle_browsers.hashlib_sha(html)[:12]}.html", html)
        self.browser.load(path)
        self.browser.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
        self.held = 0
        self.settle()
        self.browser.evaluate("report()")

    def mouse(self, kind: str, x: float, y: float, bit: int = 1, modifiers: int = 0) -> None:
        if kind == "down":
            self.held |= bit
        elif kind == "up":
            self.held &= ~bit
        button = {1: "left", 2: "right", 4: "middle"}[bit]
        if kind == "move":
            button = next((name for mask, name in ((1, "left"), (2, "right"), (4, "middle"))
                           if self.held & mask), "none")
        self.browser.command("Input.dispatchMouseEvent", {
            "type": {"down": "mousePressed", "up": "mouseReleased", "move": "mouseMoved"}[kind],
            "x": x, "y": y, "button": button, "buttons": self.held, "modifiers": modifiers,
            **({} if kind == "move" else {"clickCount": 1})})

    def wait(self, ms: float) -> None:
        self.browser.evaluate(f"new Promise(r => setTimeout(r, {ms}))", await_promise=True)

    def settle(self) -> None:
        previous, same = None, 0
        while same < 4:
            self.wait(50)
            now = self.browser.evaluate("JSON.stringify(offsets())")
            same = same + 1 if now == previous else 0
            previous = now

    def step(self, step) -> None:
        kind, *rest = step
        if kind == "do":
            self.browser.evaluate(SCRIPTS[rest[0]])
        elif kind == "tap":
            for _ in range(rest[2]):
                self.mouse("down", *rest[:2])
                self.mouse("up", *rest[:2])
        else:
            self.mouse(kind, *rest)
        self.settle()


def scenarios(page: Page, extra=None) -> dict:
    result = {}
    for name, (tree, steps) in (extra or SCENARIOS).items():
        page.load(tree)
        records = []
        for step in steps:
            page.step(step)
            records.append({"input": list(step), **page.browser.evaluate("report()")})
            if extra is not None:
                records[-1]["selection"] = page.browser.evaluate(pointer_gap_cases.SELECTION)
        result[name] = {"page": tree, "steps": records}
    return result


def places(page: Page) -> dict:
    result = {}
    for name, (tree, first, presses, drags) in PLACES.items():
        page.load(tree)
        extent = page.browser.evaluate(
            "(e => [e.clientWidth, e.clientHeight, e.scrollWidth, e.scrollHeight])"
            "(document.getElementById('box') || document.scrollingElement)")
        records = []
        for points in [[p] for p in presses] + drags:
            page.load(tree)
            for script in first:
                page.step(("do", script))
            for step in drag(*points):
                page.step(step)
            records.append({"points": [list(p) for p in points],
                            "offsets": page.browser.evaluate("offsets()")})
        result[name] = {"page": tree, "first": first, "extent": extent, "places": records}
    return result


def let_go(page: Page) -> dict:
    """The farthest whole CSS pixel on each side of a bar that keeps the thumb, or null."""
    result = {}
    for name, horizontal in (("vertical", False), ("horizontal", True)):
        for side, far in (("before", -400), ("after", 900)):
            page.load("box")
            page.step(("do", "scroll-both"))

            def scrolled(across: int) -> bool:
                point = (110, across) if horizontal else (across, 110)
                page.mouse("move", *point)
                page.wait(60)
                x, y = page.browser.evaluate("offsets().box")
                return (x if horizontal else y) != 200

            start = (100, 227) if horizontal else (227, 100)
            page.mouse("move", *start)
            page.mouse("down", *start)
            near, limit = 227, far
            if scrolled(far):
                near = None
            else:
                while abs(limit - near) > 1:
                    middle = (near + limit) // 2
                    near, limit = (middle, limit) if scrolled(middle) else (near, middle)
            page.mouse("up", *start)
            result[f"{name}-{side}"] = near
    return result


def colours(page: Page) -> dict:
    scale = page.browser.scale
    points = [(int(x * scale), int(y * scale)) for x, y in PARTS.values()]

    def parts() -> dict:
        page.wait(250)
        png = base64.b64decode(page.browser.command("Page.captureScreenshot", {
            "format": "png", "fromSurface": True, "captureBeyondViewport": False})["data"])
        return dict(zip(PARTS, oracle_browsers.pixels(png, points)))

    result = {}
    for scheme, style in COLOUR_SCHEMES.items():
        page.load("box", style)
        page.browser.evaluate("box.scrollTop = 1")
        page.settle()
        states = {"none": parts()}
        for state, point in (("on-thumb", (227, 75)), ("on-track", (227, 170)),
                             ("on-arrow", ARROW)):
            page.mouse("move", *point)
            states[state] = parts()
        page.mouse("move", 227, 75)
        page.mouse("down", 227, 75)
        states["holds-thumb"] = parts()
        page.mouse("move", 300, 75)
        states["holds-thumb-beside"] = parts()
        page.mouse("up", 300, 75)
        states["released-beside"] = parts()
        page.browser.evaluate("box.scrollTop = 599")
        page.settle()
        page.mouse("move", *ARROW)
        page.mouse("down", *ARROW)
        states["holds-arrow"] = parts()
        page.mouse("up", *ARROW)
        result[scheme] = states
    return result


def times(page: Page) -> dict:
    """Frame times and offsets of held presses, `RUNS` of each."""
    holds = {"arrow": (ARROW, 700, None), "track": ((227, 190), 900, None),
             "track-near": ((227, 120), 900, None), "arrow-back": (BACK, 700, "scroll-end")}
    result = {}
    for name, (point, ms, first) in holds.items():
        runs = []
        for _ in range(RUNS):
            page.load("box")
            if first:
                page.step(("do", first))
            page.mouse("move", *point)
            page.browser.evaluate(
                "frames = []; var pressed = 0;"
                "addEventListener('mousedown', () => { pressed = performance.now(); }, true)")
            page.mouse("down", *point)
            page.wait(ms)
            page.mouse("up", *point)
            page.settle()
            runs.append(page.browser.evaluate(
                "frames.map(([time, top]) => [Math.round(time - pressed), top])"))
        result[name] = runs
    return result


def steps(page: Page) -> dict:
    """Frame times and offsets of one page step in boxes of each height,
    `RUNS` of each. The boxes are drawn small, so that all of them fit."""
    result = {}
    for height in (40, 100, 160, 240, 320, 400, 480, 560, 700, 1000, 2000):
        runs = []
        for _ in range(RUNS):
            page.load("box", f"height:{height + 15}px;width:115px;"
                             "transform:scale(.2);transform-origin:0 0")
            page.browser.evaluate("inside.style.height = '20000px'")
            page.settle()
            # In the track, just before the button.
            point = (20 + 107 / 5, 20 + (height - 20) / 5)
            page.mouse("move", *point)
            page.browser.evaluate("frames = []")
            page.mouse("down", *point)
            page.mouse("up", *point)
            page.settle()
            runs.append(page.browser.evaluate(
                "frames.map(([time, top]) => [Math.round(time - frames[0][0]), top])"))
        result[str(height)] = runs
    return result


def differences(first, second, path: str = "") -> list[str]:
    """Where two records differ."""
    if type(first) is type(second) and isinstance(first, (dict, list)) \
            and len(first) == len(second):
        keys = first if isinstance(first, dict) else range(len(first))
        if isinstance(first, list) or first.keys() == second.keys():
            return [found for key in keys
                    for found in differences(first[key], second[key], f"{path}/{key}")]
    return [] if first == second else [f"{path}: {first!r} and {second!r}"]


def capture(chrome: Path, root, scale: float, profile: Path, extra=None) -> dict:
    with oracle_browser.Browser(chrome, WIDTH, HEIGHT, scale, profile) as browser:
        page = Page(browser, root)
        if extra is not None:
            return {"scenarios": scenarios(page, extra)}
        return {"scenarios": scenarios(page), "places": places(page), "let_go": let_go(page),
                "colours": colours(page)}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--profile-root", type=Path, required=True,
                        help="a folder for pages and new browser profiles (run-N); kept")
    parser.add_argument("--output", type=Path, default=FIXTURES)
    probes = parser.add_mutually_exclusive_group()
    probes.add_argument("--pointer-gaps", action="store_true",
                        help="capture just the extra selection and middle button cases")
    probes.add_argument("--middle-pan", action="store_true",
                        help="probe how middle drags depend on distance and scale")
    args = parser.parse_args()
    root = oracle_browser.ProfileRoot(args.profile_root)
    profiles = Lock()
    extra = None
    if args.pointer_gaps:
        pages, extra = pointer_gap_cases.cases(div, box, drag, THUMB, TRACK, ARROW)
        PAGES.update(pages)
    elif args.middle_pan:
        extra = pointer_gap_cases.middle_pan(THUMB, TRACK)

    def run(scale: float, number: int) -> dict:
        with profiles:
            profile = root.profile()
        record = oracle_browser.round_trip(capture(args.chrome, root, scale, profile, extra))
        oracle_browser.write_json(profile / f"record-{scale:g}-{number}.json", record)
        return record

    with ThreadPoolExecutor(2 * len(SCALES)) as pool:
        runs = {scale: [pool.submit(run, scale, number) for number in (1, 2)]
                for scale in SCALES}
        scales = {f"{scale:g}": [run.result() for run in pair] for scale, pair in runs.items()}
    different = [f"{scale}{path}" for scale, pair in scales.items()
                 for path in differences(*pair)]
    if different:
        raise SystemExit("the two captures differ at\n" + "\n".join(different))
    scales = {scale: first for scale, (first, _) in scales.items()}
    cases = extra or SCENARIOS
    trees = {tree for tree, _ in cases.values()} if extra else PAGES
    document = {
        "chromium": oracle_browser.CHROMIUM_VERSION,
        "chrome_sha256": oracle_browser.sha256(args.chrome.read_bytes()),
        "platform": oracle_browser.host(),
        "viewport": [WIDTH, HEIGHT],
        "event": "type, target, button and buttons",
        "pages": {name: tree + [FIELD, WORDS] for name, tree in PAGES.items() if name in trees},
        "scales": scales,
    }
    if not extra:
        lengths = {}
        for scale in SCALES:
            with oracle_browser.Browser(args.chrome, WIDTH, HEIGHT, scale, root.profile()) as browser:
                lengths[f"{scale:g}"] = steps(Page(browser, root))
                if scale == 1:
                    measured = times(Page(browser, root))
        measured["steps"] = lengths
        document["times"] = measured
    prefix = "middle-pan" if args.middle_pan else "pointer-gaps" if extra else "chromium"
    path = args.output / f"{prefix}-{oracle_browser.host()}.json"
    write = pointer_gap_cases.write_record if extra else oracle_browser.write_json
    size = write(path, document)
    print(f"{path.name}: {len(cases)} scenarios, {0 if extra else len(PLACES)} places, {size} bytes")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
