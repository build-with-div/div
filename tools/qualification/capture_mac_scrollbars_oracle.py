#!/usr/bin/env python3
"""Record the scrollbars of pinned Chromium 147 on a Mac.

macOS lets its user choose between bars that always show and take room
("classic") and bars that lie over the content, show while it scrolls and then
fade ("overlay"). Chrome reads the choice from `-AppleShowScrollBars`, an
argument that macOS gives precedence over the user's own setting.

For both kinds, at scales 1 and 2, this records:

- the room the bars take (`room`);
- the pixels of the bars of boxes of several lengths, contents, widths,
  grounds, colours and directions, at rest (`still`), and under the mouse and
  pressed (`used`). A picture is a list of `[count, row]`, and a row a list of
  `[count, colour]`, from the top left of the box;
- what a press on the track and a drag of the thumb scroll (`scrolls`).

Times, read off repeated pictures, are in the test that uses the recording,
`crates/divui/tests/mac_scrollbars_oracle.rs`.

With `--grips` it records only the grips of resizable boxes without bars, at
GRIP_SCALES, into `grips.json`.

Every page is loaded twice and both recordings must agree.
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import platform
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).parent))

import capture_mac_accent_oracle as mac  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
ARGUMENTS = {
    "classic": ["-AppleShowScrollBars", "Always"],
    "overlay": ["-AppleShowScrollBars", "WhenScrolling"],
}
SCALES = [1, 2]
# A box: its size, its own style, and the size of its content.
LENGTHS = [
    *[(20, height, "", 1, 400) for height in range(18, 42, 2)],
    *[(20, 100, "", 1, content) for content in (101, 110, 150, 200, 250, 380, 400, 5000)],
    (20, 60, "", 1, 120), (20, 99, "", 1, 173), (20, 200, "", 1, 401), (20, 280, "", 1, 3000),
    *[(20, height, "scrollbar-width:thin", 1, 400) for height in range(18, 42, 2)],
    *[(20, 100, "scrollbar-width:thin", 1, content) for content in (101, 200, 400, 5000)],
]
LOOKS = [
    (60, 100, "", 200, 200),
    (60, 100, "", 1, 200),
    (60, 100, "", 200, 1),
    (60, 100, "scrollbar-width:thin", 200, 200),
    (60, 100, "scrollbar-width:none", 200, 200),
    (60, 100, "direction:rtl", 200, 200),
    (60, 100, "overflow:scroll", 1, 200),
    (60, 100, "overflow:scroll", 1, 1),
    (60, 100, "scrollbar-color:red blue", 200, 200),
    (60, 100, "background:#000", 200, 200),
    (60, 100, "background:#333", 200, 200),
    (60, 100, "background:#ccc", 200, 200),
    (60, 100, "background:#7f7f7f", 200, 200),
    (60, 100, "background:#808080", 200, 200),
    (60, 100, "background:#0f0", 200, 200),
    (60, 100, "background:rgba(0,0,0,.1)", 200, 200),
    (60, 100, "color-scheme:dark", 200, 200),
    (60, 100, "color-scheme:dark;background:#333", 200, 200),
    (60, 100, "color-scheme:dark;background:#fff", 200, 200),
    (60, 100, "border:3px solid #080;padding:5px", 200, 200),
    (60, 100, "direction:rtl;scrollbar-width:thin", 200, 200),
    (60, 100, "resize:both", 200, 200),
    (60, 100, "resize:both", 1, 200),
    (60, 100, "resize:both;direction:rtl", 1, 200),
]
# Boxes with one bar of another length, to see all of its track.
TRACKS = [
    (60, 40, "background:#000", 1, 200), (60, 200, "background:#000", 1, 600), (200, 60, "background:#000", 600, 1),
    (60, 300, "background:#000", 1, 600), (200, 60, "", 600, 1), (60, 200, "", 1, 600),
]
# Text areas with empty lines, which have a resizer: their own style.
AREAS = ["", "resize:none", "scrollbar-width:thin", "overflow:scroll", "overflow:hidden",
         "overflow:hidden;scrollbar-width:thin"]
# Pages 2000 px high: the style of `html` and that of `body`.
PAGES = [["", ""], ["background:#000", ""], ["", "background:#000"], ["background:#fff", "background:#000"],
         ["color-scheme:dark", ""], ["", "color-scheme:dark"], ["", "width:2000px"]]
# Every edge of the grips' box is a whole device pixel at these.
GRIP_SCALES = [1, 1.1, 1.25, 1.5, 1.75, 2]
GRIP_BOX = (40, 40)
WIDTH, HEIGHT = 900, 420
OFFSETS = [1, 7, 21, 50, 1000]


def places(boxes: list) -> list[tuple[int, int]]:
    """Where the boxes are: in rows, from the left."""
    found, left, top, tallest = [], 10, 10, 0
    for width, height, *_ in boxes:
        if left + width + 10 > WIDTH:
            left, top, tallest = 10, top + tallest + 10, 0
        found.append((left, top))
        left, tallest = left + width + 10, max(tallest, height)
    return found


def page(boxes: list) -> str:
    parts = ['<!DOCTYPE html><body style="margin:0;background:#fff">']
    for (width, height, style, *content), (left, top) in zip(boxes, places(boxes)):
        parts.append(f'<div class=b style="position:absolute;box-sizing:border-box;left:{left}px;top:{top}px;'
                     f'width:{width}px;height:{height}px;overflow:auto;{style}">'
                     f'<div style="width:{content[0]}px;height:{content[1]}px"></div></div>')
    return "".join(parts)


def runs(values: list) -> list:
    found: list = []
    for value in values:
        if found and found[-1][1] == value:
            found[-1][0] += 1
        else:
            found.append([1, value])
    return found


def crop(picture, box: tuple, place: tuple[int, int], scale: float) -> list:
    (width, height), (left, top) = box[:2], place
    pixels = picture.load()
    return runs([runs(["%02x%02x%02x" % pixels[x, y] for x in range(round(left * scale), round((left + width) * scale))])
                 for y in range(round(top * scale), round((top + height) * scale))])


def opened(chrome: Path, kind: str, content: str, scale: float):
    mac.WIDTH, mac.HEIGHT = WIDTH, HEIGHT
    # The scale of the screen: with DevTools' own emulation of one, Chrome
    # draws the track of an overlay bar now at scale 1 and now at 2.
    arguments = [*ARGUMENTS[kind], f"--force-device-scale-factor={scale}"]
    return Page(mac.opened(chrome, arguments, content))


class Page:
    def __init__(self, manager):
        self.manager = manager

    def __enter__(self):
        self.browser, self.picture = self.manager.__enter__()
        self.call = self.browser.client.command
        # The harness emulates scale 1; 0 is the browser's own.
        self.call("Emulation.setDeviceMetricsOverride",
                  {"width": WIDTH, "height": HEIGHT, "deviceScaleFactor": 0, "mobile": False})
        # Until the mouse moves, Chrome takes it to be on every bar that is on
        # the left.
        self.mouse("mouseMoved", WIDTH - 1, HEIGHT - 1)
        self.picture()
        return self

    def __exit__(self, *error):
        return self.manager.__exit__(*error)

    def mouse(self, kind: str, x: float, y: float, pressed: bool = False):
        button = {} if kind == "mouseMoved" and not pressed else {"button": "left", "clickCount": 1}
        self.call("Input.dispatchMouseEvent", {"type": kind, "x": x, "y": y, "buttons": int(pressed), **button})

    def settled(self, look):
        """What `look` finds once it stays the same for 0.15 seconds."""
        before, since, start = look(), time.monotonic(), time.monotonic()
        while time.monotonic() - since < 0.15 and time.monotonic() - start < 3:
            time.sleep(0.02)
            now = look()
            if now != before:
                before, since = now, time.monotonic()
        return before

    def scroll(self, which: str, left: int, top: int):
        self.browser.evaluate(
            f"(document.querySelectorAll('.b').forEach((e,i)=>{{if({which})"
            f"e.scrollTo(getComputedStyle(e).direction=='rtl'?-{left}:{left},{top})}}),0)")


def still(chrome: Path, kind: str, scale: int, name: str) -> dict:
    """The bars right after a scroll."""
    boxes = {"lengths": LENGTHS, "looks": LOOKS}[name]
    with opened(chrome, kind, page(boxes), scale) as one:
        room = json.loads(one.browser.evaluate(
            "JSON.stringify([...document.querySelectorAll('.b')].map("
            "e=>[e.offsetWidth-e.clientWidth,e.offsetHeight-e.clientHeight]))"))
        found = {"room": room, "pictures": {}}
        for offset in OFFSETS if name == "lengths" else [21]:
            one.scroll("true", 0, 0)
            one.picture()
            one.scroll("true", offset, offset)
            picture = one.picture()
            found["pictures"][str(offset)] = [
                crop(picture, box, place, scale) for box, place in zip(boxes, places(boxes))]
        return found


def used(chrome: Path, kind: str, scale: int, boxes: list) -> dict:
    """A bar of each box with the mouse on its thumb, and pressed: the vertical one if there is one."""
    found = {}
    with opened(chrome, kind, page(boxes), scale) as one:
        for index, (box, (left, top)) in enumerate(zip(boxes, places(boxes))):
            if box[4] == 1 and box[3] > 1:
                x, y = left + 15, top + box[1] - 5
            else:
                x, y = left + (5 if "rtl" in box[2] else box[0] - 5 - 3 * ("border" in box[2])), top + min(31, box[1] // 2)
            one.mouse("mouseMoved", x - 1, y - 1)
            one.scroll(f"i=={index}", 21, 21)
            one.picture()
            one.mouse("mouseMoved", x, y)
            look = lambda: crop(one.picture(), box, (left, top), scale)
            # The other bar of an overlay box fades in the meantime.
            time.sleep(0.9 if kind == "overlay" else 0.1)
            hovered = one.settled(look)
            one.mouse("mousePressed", x, y, True)
            pressed = one.settled(look)
            one.mouse("mouseReleased", x, y)
            one.mouse("mouseMoved", 1, 1)
            found[str(index)] = {"hovered": hovered, "pressed": pressed}
    return found


def scrolls(chrome: Path, kind: str, scale: int) -> dict:
    """How far presses and drags on the bar of a box 100 px high scroll it."""
    boxes = [(60, 100, "", 1, content) for content in (150, 200, 400, 5000)]
    found = {}
    with opened(chrome, kind, page(boxes), scale) as one:
        value = lambda index: one.browser.evaluate(f"document.querySelectorAll('.b')[{index}].scrollTop")
        for index, (box, (left, top)) in enumerate(zip(boxes, places(boxes))):
            x, rows = left + 52, {}
            for name, moves in {
                "track": [(0, 95)], "beside the thin thumb": [(-6, 95)],
                "drag": [(0, 8), (0, 18), (0, 28), (0, 200)], "far beside": [(0, 8), (0, 28), (-400, 28)],
            }.items():
                one.scroll(f"i=={index}", 0, 0)
                one.picture()
                one.scroll(f"i=={index}", 0, 5)
                one.picture()
                seen = []
                one.mouse("mousePressed", x + moves[0][0], top + moves[0][1], True)
                for dx, dy in moves[1:]:
                    one.mouse("mouseMoved", x + dx, top + dy, True)
                    seen.append(one.settled(lambda: (one.picture(), value(index))[1]))
                one.mouse("mouseReleased", x + moves[-1][0], top + moves[-1][1])
                if len(moves) == 1:
                    time.sleep(0.1)
                    seen.append(one.settled(lambda: (one.picture(), value(index))[1]))
                rows[name] = {"moves": [[move[0] + 52, move[1]] for move in moves], "offsets": seen}
            found[str(box[4])] = rows
    return found


def areas(chrome: Path, kind: str, scale: int) -> dict:
    """Text areas: their size, and their bars."""
    parts = ['<!DOCTYPE html><body style="margin:0;background:#fff">']
    for index, style in enumerate(AREAS):
        parts.append(f'<textarea class=b style="position:absolute;left:{10 + 130 * index}px;top:10px;width:120px;'
                     f'height:80px;box-sizing:border-box;margin:0;{style}">{chr(10) * 30}</textarea>')
    with opened(chrome, kind, "".join(parts), scale) as one:
        one.scroll("true", 0, 21)
        picture = one.picture()
        return {"pictures": [crop(picture, (120, 80), (10 + 130 * index, 10), scale) for index in range(len(AREAS))]}


def pages(chrome: Path, kind: str, scale: int) -> dict:
    """The right and lower edge of scrolled pages."""
    found = []
    for html, body in PAGES:
        content = (f'<!DOCTYPE html><html style="{html}"><body style="margin:0;height:2000px;{body}">')
        with opened(chrome, kind, content, scale) as one:
            one.mouse("mouseMoved", WIDTH / 2, HEIGHT / 2)
            one.browser.evaluate("(scrollTo(30,40),0)")
            found.append(crop(one.picture(), (60, 100), (WIDTH - 60, HEIGHT - 100), scale))
            room = json.loads(one.browser.evaluate("JSON.stringify([innerWidth-document.documentElement.clientWidth])"))
            found[-1] = {"room": room[0], "end": found[-1]}
            found[-1]["start"] = crop(one.picture(), (60, 60), (WIDTH - 60, 0), scale)
    return {"pictures": found}


def grips(chrome: Path, kind: str, scale: float) -> dict:
    """The grips of boxes without bars, from the left and from the right."""
    parts, found = ['<!DOCTYPE html><body style="margin:0;background:#fff">'], {}
    width, height = GRIP_BOX
    spots = {"ltr": (40, 40), "rtl": (120, 40)}
    for direction, (left, top) in spots.items():
        parts.append(f'<div style="position:absolute;left:{left}px;top:{top}px;width:{width}px;height:{height}px;'
                     f'background:#eee;overflow:hidden;resize:both;direction:{direction}"></div>')
    with opened(chrome, kind, "".join(parts), scale) as one:
        picture = one.picture()
        for direction, place in spots.items():
            found[direction] = crop(picture, GRIP_BOX, place, scale)
    return found


JOBS = {"grips": grips, "areas": areas, "pages": pages, "lengths": lambda chrome, kind, scale: still(chrome, kind, scale, "lengths"),
        "looks": lambda chrome, kind, scale: still(chrome, kind, scale, "looks"), "used": lambda chrome, kind, scale: used(chrome, kind, scale, LOOKS),
        "tracks": lambda chrome, kind, scale: used(chrome, kind, scale, TRACKS), "scrolls": scrolls}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=ROOT / "tests/fidelity/fixtures/mac-scrollbars-v1")
    parser.add_argument("--grips", action="store_true", help="record only the grips")
    parser.add_argument("--one", nargs=3, help=argparse.SUPPRESS)
    options = parser.parse_args()
    if options.one:
        name, kind, scale = options.one
        print(json.dumps(JOBS[name](options.chrome, kind, json.loads(scale)), separators=(",", ":")))
        return

    def one(job: tuple) -> dict:
        command = [sys.executable, __file__, "--chrome", str(options.chrome), "--one", *map(str, job)]
        output = subprocess.run(command, check=True, capture_output=True, text=True, timeout=150).stdout
        return json.loads(output)

    if options.grips:
        jobs = [("grips", kind, scale) for kind in ARGUMENTS for scale in GRIP_SCALES]
    else:
        jobs = [(name, kind, scale) for name in JOBS if name != "grips" for kind in ARGUMENTS for scale in SCALES]
    with ThreadPoolExecutor(4) as pool:
        both = list(pool.map(one, jobs * 2))
    first, second = both[:len(jobs)], both[len(jobs):]
    unstable = [job for job, a, b in zip(jobs, first, second) if a != b]
    if unstable:
        raise SystemExit(f"not the same twice: {unstable}")
    version = subprocess.run([str(options.chrome), "--version"], check=True, capture_output=True, text=True).stdout
    recorded = {
        "recorded": {"browser": version.strip().replace("Google Chrome for Testing", "Chrome"),
                     "macos": platform.mac_ver()[0]},
    }
    if options.grips:
        recorded["box"] = list(GRIP_BOX)
    else:
        recorded |= {
            "lengths": [list(box) for box in LENGTHS], "looks": [list(box) for box in LOOKS],
            "areas": AREAS, "pages": PAGES, "tracks": [list(box) for box in TRACKS],
            "width": WIDTH, "height": HEIGHT,
        }
    for (name, kind, scale), found in zip(jobs, first):
        recorded.setdefault(kind, {}).setdefault(str(scale), {})[name] = found
    file = "grips.json" if options.grips else "chromium.json"
    options.output.mkdir(parents=True, exist_ok=True)
    (options.output / file).write_text(json.dumps(recorded, separators=(",", ":")) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
