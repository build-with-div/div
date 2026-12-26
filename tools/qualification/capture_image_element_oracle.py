#!/usr/bin/env python3
"""Capture pinned Chromium 147 for the `<img>` element.

- `events-linux.json`: the `load` and `error` events of an image, with
  `complete`, `naturalWidth`, `naturalHeight` and `currentSrc` right after
  each step and when each event fires, and how `decode()` settles.
- `layout-linux.json`: the boxes of images that are loading, loaded, broken,
  without a source and with an empty one, for sizes from attributes and CSS.
- `*-without-sign-linux.png` and `sign-boxes-linux.json`: the painted
  fallback pages with the browser's broken-image sign hidden without reflow,
  and the corresponding sign bounds in device pixels. `loading-linux.png`
  has no sign.

The images come from a server of this script on loopback. Run it in a network
namespace whose only interface is loopback: `unshare --user --map-root-user
--net`, then bring `lo` up. Each part runs twice and must match.
`crates/divui/tests/image_element.rs` reads the files.
"""

from __future__ import annotations

import argparse
import base64
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import struct
import sys
import threading
import zlib

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fidelity/fixtures/image-element-v1"
AHEM = ROOT / "crates/div-text/fonts/Ahem.ttf"


def png(width: int, height: int, color: tuple[int, int, int]) -> bytes:
    def chunk(kind: bytes, data: bytes) -> bytes:
        return (struct.pack(">I", len(data)) + kind + data
                + struct.pack(">I", zlib.crc32(kind + data)))
    rows = (b"\0" + bytes(color) * width) * height
    return (b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))


GREEN = png(40, 20, (0, 128, 0))
BLUE = png(30, 60, (0, 0, 255))
SVG = "<svg xmlns='http://www.w3.org/2000/svg' {}><rect width='100%' height='100%' fill='red'/></svg>"

# Path: status, type, body.
FILES = {
    "/green.png": (200, "image/png", GREEN),
    "/blue.png": (200, "image/png", BLUE),
    "/no-type.png": (200, "application/octet-stream", GREEN),
    "/not-found-image.png": (404, "image/png", GREEN),
    "/text.png": (200, "text/plain", b"hello"),
    "/empty.png": (200, "image/png", b""),
    "/header-only.png": (200, "image/png", GREEN[:33]),
    "/truncated.png": (200, "image/png", GREEN[:-20]),
    "/sized.svg": (200, "image/svg+xml", SVG.format("width='50' height='25'").encode()),
    "/view-box.svg": (200, "image/svg+xml", SVG.format("viewBox='0 0 40 10'").encode()),
    "/width-only.svg": (200, "image/svg+xml", SVG.format("width='50'").encode()),
    "/width-view-box.svg": (200, "image/svg+xml",
                            SVG.format("width='50' viewBox='0 0 40 10'").encode()),
    "/bare.svg": (200, "image/svg+xml", SVG.format("").encode()),
}


class Handler(BaseHTTPRequestHandler):
    held = threading.Event()

    def do_GET(self):  # noqa: N802
        path = self.path.split("?")[0]
        if path == "/release":
            Handler.held.set()
            status, kind, body = 200, "text/plain", b""
        elif path == "/hold":
            Handler.held.clear()
            status, kind, body = 200, "text/plain", b""
        else:
            if path.startswith("/slow-"):
                Handler.held.wait(60)
                path = "/" + path[len("/slow-"):]
            status, kind, body = PAGES.get(path) or FILES.get(path) or (404, "text/html", b"no")
        try:
            self.send_response(status)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        except OSError:
            pass

    def log_message(self, *_arguments):
        pass


def data(body: bytes, kind: str = "image/png") -> str:
    return f"data:{kind};base64," + base64.b64encode(body).decode()


# Steps: ["src", image, url], ["remove", image], ["append", image],
# ["detach", image], ["decode", image], ["task"] ends the task and waits for
# everything that is not held, ["release"] lets the held images through.
EVENTS = {
    "nothing": [["task"]],
    "green": [["src", "a", "green.png"], ["task"]],
    "data": [["src", "a", data(GREEN)], ["task"]],
    "broken_data": [["src", "a", "data:image/png;base64,AAAA"], ["task"]],
    "not_found": [["src", "a", "none.png"], ["task"]],
    "not_found_image": [["src", "a", "not-found-image.png"], ["task"]],
    "no_type": [["src", "a", "no-type.png"], ["task"]],
    "text": [["src", "a", "text.png"], ["task"]],
    "empty_body": [["src", "a", "empty.png"], ["task"]],
    "header_only": [["src", "a", "header-only.png"], ["task"]],
    "truncated": [["src", "a", "truncated.png"], ["task"]],
    "empty_source": [["src", "a", ""], ["task"]],
    "removed_source": [["src", "a", "green.png"], ["task"], ["remove", "a"], ["task"]],
    "emptied_source": [["src", "a", "green.png"], ["task"], ["src", "a", ""], ["task"]],
    "same_source_again": [["src", "a", "green.png"], ["task"], ["src", "a", "green.png"], ["task"]],
    "two_images_one_source": [["src", "a", "green.png"], ["task"], ["src", "b", "green.png"],
                              ["task"]],
    "two_images_at_once": [["src", "b", "green.png"], ["src", "a", "green.png"], ["task"]],
    "two_sources_in_one_task": [["src", "a", "green.png"], ["src", "a", "blue.png"], ["task"]],
    "data_then_broken_data_in_one_task": [["src", "a", data(GREEN)],
                                          ["src", "a", "data:image/png;base64,AAAA"], ["task"]],
    "broken_then_good_in_one_task": [["src", "a", "data:image/png;base64,AAAA"],
                                     ["src", "a", data(GREEN)], ["task"]],
    "removed_in_the_same_task": [["src", "a", data(GREEN)], ["remove", "a"], ["task"]],
    "loading": [["src", "a", "slow-green.png"], ["task"], ["release"], ["task"]],
    "changed_while_loading": [["src", "a", "slow-green.png"], ["task"], ["src", "a", "blue.png"],
                              ["task"], ["release"], ["task"]],
    "removed_while_loading": [["src", "a", "slow-green.png"], ["task"], ["remove", "a"], ["task"],
                              ["release"], ["task"]],
    "the_old_image_stays_while_loading": [["src", "a", "green.png"], ["task"],
                                          ["src", "a", "slow-blue.png"], ["task"], ["release"],
                                          ["task"]],
    "the_old_image_goes_when_the_new_one_fails": [
        ["src", "a", "green.png"], ["task"], ["src", "a", "slow-none.png"], ["task"], ["release"],
        ["task"]],
    "broken_then_loading": [["src", "a", "none.png"], ["task"], ["src", "a", "slow-green.png"],
                            ["task"], ["release"], ["task"]],
    "detached_while_loading": [["append", "a"], ["src", "a", "slow-green.png"], ["task"],
                               ["detach", "a"], ["release"], ["task"]],
    "sized_svg": [["src", "a", "sized.svg"], ["task"]],
    "view_box_svg": [["src", "a", "view-box.svg"], ["task"]],
    "width_only_svg": [["src", "a", "width-only.svg"], ["task"]],
    "width_view_box_svg": [["src", "a", "width-view-box.svg"], ["task"]],
    "bare_svg": [["src", "a", "bare.svg"], ["task"]],
    "decode_loaded": [["src", "a", "green.png"], ["task"], ["decode", "a"], ["task"]],
    "decode_at_once": [["src", "a", "green.png"], ["decode", "a"], ["task"]],
    "decode_while_loading": [["src", "a", "slow-green.png"], ["decode", "a"], ["task"],
                             ["release"], ["task"]],
    "decode_nothing": [["decode", "a"], ["task"]],
    "decode_empty_source": [["src", "a", ""], ["decode", "a"], ["task"]],
    "decode_broken": [["src", "a", "none.png"], ["decode", "a"], ["task"]],
    "decode_known_broken": [["src", "a", "none.png"], ["task"], ["decode", "a"], ["task"]],
    "decode_changed": [["src", "a", "slow-green.png"], ["decode", "a"], ["task"],
                       ["src", "a", "blue.png"], ["task"], ["release"], ["task"]],
    "decode_changed_in_one_task": [["src", "a", "green.png"], ["decode", "a"],
                                   ["src", "a", "blue.png"], ["task"]],
    "decode_removed": [["src", "a", "slow-green.png"], ["decode", "a"], ["task"], ["remove", "a"],
                       ["task"], ["release"], ["task"]],
    "decode_svg": [["src", "a", "view-box.svg"], ["decode", "a"], ["task"]],
}

EVENT_SCRIPT = """
(async (scenarios) => {
  const pause = ms => new Promise(done => setTimeout(done, ms));
  const out = {};
  let round = 0, released = false;
  for (const [name, steps] of Object.entries(scenarios)) {
    await fetch("/hold");
    released = false;
    round += 1;
    const images = {}, log = [];
    // A query of its own keeps each scenario away from the others' cache.
    const url = src => /^(data:|$)/.test(src) ? src : `${src}?${round}`;
    const short = src => src.startsWith("data:") ? "data:" : src.split("/").pop().split("?")[0];
    const state = image => ({complete: image.complete, naturalWidth: image.naturalWidth,
      naturalHeight: image.naturalHeight, currentSrc: short(image.currentSrc)});
    for (const id of ["a", "b"]) {
      const image = images[id] = new Image();
      for (const type of ["load", "error", "loadstart", "loadend", "progress", "abort"])
        image.addEventListener(type, event => log.push({type, image: id, bubbles: event.bubbles,
          cancelable: event.cancelable, ...state(image)}));
    }
    out[name] = [];
    for (const [action, id, src] of steps) {
      const image = images[id];
      if (action === "src") image.src = url(src);
      else if (action === "remove") image.removeAttribute("src");
      else if (action === "append") document.body.append(image);
      else if (action === "detach") image.remove();
      else if (action === "decode") image.decode().then(
        () => log.push({type: "decoded", image: id}),
        error => log.push({type: "decode failed", image: id, name: error.name}));
      else if (action === "release") { await fetch("/release"); released = true; }
      else if (action === "task") {
        // Everything that can finish does, then what follows from it.
        const waits = i => !i.complete && (released || !i.src.includes("/slow-"));
        for (let n = 0; n < 1000 && (n === 0 || Object.values(images).some(waits)); n += 1)
          await pause(10);
        await pause(250);
      }
      else throw new Error(action);
      out[name].push({events: log.splice(0),
        states: Object.fromEntries(Object.entries(images).map(([id, i]) => [id, state(i)]))});
    }
    await fetch("/release");
    for (const image of Object.values(images)) image.remove();
  }
  return out;
})(SCENARIOS)
"""

STATES = {"loaded": "green.png", "loading": "slow-green.png", "broken": "none.png",
          "empty": "", "absent": None}
# Attributes of the image, its style, and the width of the block around it,
# then more style for that block.
BOXES = {
    "plain": ("", "", 300),
    "alt": ("alt='XXX X'", "", 300),
    "empty_alt": ("alt=''", "", 300),
    "long_alt": ("alt='XXX XXXX XX XXXXX'", "", 90),
    "attributes": ("width=100 height=60", "", 300),
    "attributes_alt": ("width=100 height=60 alt='XXX XXXX XX'", "", 300),
    "attributes_empty_alt": ("width=100 height=60 alt=''", "", 300),
    "attributes_long_alt": ("width=60 height=40 alt='XXX XXXX XX XXXXX XXX'", "", 300),
    "width_attribute": ("width=100", "", 300),
    "width_attribute_alt": ("width=100 alt='XXX X'", "", 300),
    "height_attribute": ("height=60", "", 300),
    "responsive": ("width=200 height=100", "max-width:100%;height:auto", 80),
    "responsive_alt": ("width=200 height=100 alt='XX'", "max-width:100%;height:auto", 80),
    "attributes_auto_width": ("width=200 height=100", "width:auto;height:50px", 300),
    "percent_attribute": ("width=50% height=30", "", 300),
    "css_size": ("", "width:100px;height:60px", 300),
    "css_size_alt": ("alt='XXX'", "width:100px;height:60px", 300),
    "css_width": ("", "width:100px", 300),
    "css_width_alt": ("alt='XXX'", "width:100px", 300),
    "css_height": ("", "height:60px", 300),
    "ratio_width": ("", "width:120px;aspect-ratio:3/2", 300),
    "ratio_width_alt": ("alt='XX'", "width:120px;aspect-ratio:3/2", 300),
    "ratio_height": ("", "height:60px;aspect-ratio:3/2", 300),
    "auto_ratio": ("", "width:120px;aspect-ratio:auto 3/2", 300),
    "ratio_full": ("alt=''", "width:100%;aspect-ratio:16/9;object-fit:cover", 160),
    "square": ("alt='X'", "aspect-ratio:1/1;width:100%;height:100%", 40),
    "block": ("", "display:block", 300),
    "block_alt": ("alt='XXX X'", "display:block", 300),
    "small": ("alt='XX'", "width:12px;height:12px", 300),
    "edges": ("", "padding:3px;border:2px solid;margin:4px", 300),
    "edges_alt": ("alt='XX'", "padding:3px;border:2px solid;margin:4px", 300),
    "min_size": ("", "min-width:50px;min-height:30px", 300),
    "max_size_alt": ("alt='XXXXXXXX'", "max-width:50px;max-height:14px", 300),
    "block_size": ("", "display:block;width:100px;height:40px", 300),
    "block_size_alt": ("alt='XXX XXXX XX'", "display:block;width:100px;height:40px", 300),
    "block_attributes_alt": ("width=100 height=40 alt='XXX XXXX XXXX XXX'", "display:block", 300),
    "block_width_alt": ("alt='XXX XXXX XX'", "display:block;width:80px", 300),
    "block_small_alt": ("alt='XXX'", "display:block;width:12px;height:12px", 300),
    "block_long_alt": ("alt='XXX XXXX XX XXXXX'", "display:block", 90),
    "inline_block_size_alt": ("alt='XXX XXXX XX'", "display:inline-block;width:100px;height:40px",
                              300),
    "absolute_size_alt": ("alt='XXX XXXX XX'", "position:absolute;left:0;width:100px;height:40px",
                          300),
    "flex_alt": ("alt='XXX X'", "", 200, "display:flex"),
    "flex": ("", "", 200, "display:flex"),
    "flex_size_alt": ("alt='XXX XXXX XX'", "width:100px;height:40px", 200, "display:flex"),
    "flex_attributes": ("width=100 height=40", "", 200, "display:flex"),
    "avatar": ("alt='XX'", "aspect-ratio:1/1;width:100%;height:100%", 40,
               "display:flex;height:40px;overflow:hidden;border-radius:20px"),
    "top_alt": ("alt='XX'", "vertical-align:top", 300),
    "large_text_alt": ("alt='XX X'", "font-size:30px;line-height:40px", 300),
    "color_alt": ("alt='XX'", "color:red;background:yellow;border-radius:4px", 300),
    "word_alt": ("alt='XXXXXXXXXXXX'", "", 80),
    "spaces_alt": ("alt='  XX   XX  '", "", 300),
    "space_alt": ("alt=' '", "", 300),
    "frame_17": ("", "width:17px;height:17px", 300),
    "frame_18": ("", "width:18px;height:18px", 300),
    "frame_short": ("", "width:100px;height:12px", 300),
    "frame_narrow": ("", "width:12px;height:40px", 300),
    "block_ratio_alt": ("alt='XX'", "display:block;width:90px;aspect-ratio:3/2", 300),
    "rtl_alt": ("alt='XX X'", "direction:rtl", 300),
    "block_rtl_alt": ("alt='XX X'", "display:block;direction:rtl", 100),
    "frame_percent_small": ("width=10% height=30", "", 300),
    "frame_edges": ("", "width:60px;height:40px;padding:3px;border:2px solid;box-sizing:border-box",
                    300),
    "frame_rounded": ("", "width:60px;height:40px;border-radius:10px;background:yellow", 300),
    "float_alt": ("alt='XX X'", "float:left", 300),
    "keyword_width": ("", "width:fit-content;height:40px", 300),
}

# The size of the painted page, which holds every box.
PAINTED = (1180, 1020)

STYLE = """
@font-face { font-family: Ahem; src: url(Ahem.ttf) }
body { margin: 0; font: 10px/12px Ahem; color: #00f; background: #fff }
.box { position: absolute }
"""


def layout_page(state: str, before_reveal: str = "") -> str:
    source = STATES[state]
    source = "" if source is None else f"src='{source}'"
    boxes = []
    for name, (attributes, style, width, *more) in BOXES.items():
        column, row = divmod(len(boxes), 14)
        boxes.append(
            f"<div class=box id='{name}' style='left:{column * 215 + 5}px;top:{row * 72 + 5}px;"
            f"width:{width}px;{''.join(more)}'>X<img {source} {attributes} style='{style}'>X</div>")
    return (f"<!DOCTYPE html><html><head>{before_reveal}<style>{STYLE}</style></head><body>"
            + "\n".join(boxes) + "</body></html>")


LAYOUT_SCRIPT = """
(async () => {
  await document.fonts.load("10px Ahem");
  await new Promise(done => setTimeout(done, 200));
  await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
  return Object.fromEntries(Array.from(document.querySelectorAll(".box"), box => {
    const outer = box.getBoundingClientRect(), image = box.querySelector("img");
    const inner = image.getBoundingClientRect();
    const range = document.createRange();
    range.selectNodeContents(box.lastChild);
    const after = range.getBoundingClientRect();
    return [box.id, {image: [inner.left - outer.left, inner.top - outer.top, inner.width, inner.height],
      after: [after.left - outer.left, after.top - outer.top], box_height: outer.height, aspect_ratio: getComputedStyle(image).aspectRatio,
      display: getComputedStyle(image).display, overflow: getComputedStyle(image).overflowX}];
  }));
})()
"""

PAGES = {"/events.html": (200, "text/html", b"<!DOCTYPE html><body></body>"),
         "/Ahem.ttf": (200, "font/ttf", AHEM.read_bytes())}
for _state in STATES:
    PAGES[f"/layout-{_state}.html"] = (200, "text/html", layout_page(_state).encode())

    PAGES[f"/paint-{_state}.html"] = (200, "text/html", layout_page(
        _state, '<style id="before-reveal">html { opacity: 0 !important }</style>'
    ).encode())


def hide_signs(browser) -> list[list[int]]:
    """Leave the fallback layout, frame and alt text intact in the capture."""
    command = browser.client.command
    root = command("DOM.getDocument", {"depth": -1, "pierce": True})["root"]
    query = command("DOM.querySelectorAll", {"nodeId": root["nodeId"], "selector": ".box > img"})
    hosts = set(query["nodeIds"])
    if len(hosts) != len(BOXES):
        raise RuntimeError("unexpected number of image hosts")

    def descendants(node):
        for child in node.get("children", []):
            yield child
            yield from descendants(child)

    box_script = """function () {
        const {left, top, right, bottom, width, height} = this.getBoundingClientRect();
        this.style.setProperty('visibility', 'hidden', 'important');
        if (getComputedStyle(this).visibility !== 'hidden') throw new Error('sign not hidden');
        return width && height ? [Math.floor(left), Math.floor(top),
                                  Math.ceil(right), Math.ceil(bottom)] : null;
    }"""
    boxes = []
    for node in descendants(root):
        if node["nodeId"] not in hosts:
            continue
        for shadow in node.get("shadowRoots", []):
            for sign in descendants(shadow):
                if sign["nodeName"] != "IMG":
                    continue
                obj = command("DOM.resolveNode", {"nodeId": sign["nodeId"]})["object"]["objectId"]
                reply = command("Runtime.callFunctionOn", {"objectId": obj,
                                "functionDeclaration": box_script, "returnByValue": True})
                if "exceptionDetails" in reply:
                    raise RuntimeError("could not hide fallback sign")
                if box := reply["result"].get("value"):
                    boxes.append(box)
    return sorted(boxes)


def twice(capture):
    first, second = capture(), capture()
    if first != second:
        for name in first if isinstance(first, dict) else ():
            if first[name] != second[name]:
                print(name, json.dumps(first[name]), json.dumps(second[name]), sep="\n",
                      file=sys.stderr)
        raise RuntimeError("the two captures differ")
    return first


def visit(browser, url: str) -> None:
    browser.client.command("Page.navigate", {"url": url})
    # A page with held images does not finish loading.
    browser.evaluate("new Promise(done => { const wait = () => document.readyState !== 'loading' "
                     f"&& location.href === {json.dumps(url)} ? done() : setTimeout(wait, 10); wait() }})",
                     await_promise=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES)
    parser.add_argument("--paint-only", action="store_true")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    server.daemon_threads = True
    threading.Thread(target=server.serve_forever, daemon=True).start()
    origin = f"http://127.0.0.1:{server.server_port}"

    def events() -> dict:
        with offsets.LinuxChrome(args.chrome) as browser:
            visit(browser, f"{origin}/events.html")
            return browser.evaluate(EVENT_SCRIPT.replace("SCENARIOS", json.dumps(EVENTS)),
                                    await_promise=True)

    def layout() -> dict:
        Handler.held.clear()
        records = {}
        for state in STATES:
            with offsets.LinuxChrome(args.chrome) as browser:
                visit(browser, f"{origin}/layout-{state}.html")
                records[state] = browser.evaluate(LAYOUT_SCRIPT, await_promise=True)
        Handler.held.set()
        return records

    def painted(state: str) -> tuple[bytes, list[list[int]]]:
        Handler.held.clear()
        with offsets.LinuxChrome(args.chrome) as browser:
            browser.client.command("Emulation.setDeviceMetricsOverride", {
                "width": PAINTED[0], "height": PAINTED[1], "deviceScaleFactor": 1, "mobile": False})
            visit(browser, f"{origin}/paint-{state}.html")
            browser.evaluate(LAYOUT_SCRIPT, await_promise=True)
            boxes = hide_signs(browser)
            if bool(boxes) != (state != "loading"):
                raise RuntimeError(f"unexpected fallback sign presence in {state}")
            browser.evaluate("document.getElementById('before-reveal').remove()")
            shot = browser.client.command("Page.captureScreenshot", {
                "format": "png", "captureBeyondViewport": False})
            return base64.b64decode(shot["data"]), boxes

    def write(name: str, content: dict) -> None:
        path = args.output / f"{name}-linux.json"
        document = {"chromium": offsets.CHROMIUM_VERSION, "platform": "linux", **content}
        text = json.dumps(document, separators=(",", ":"), ensure_ascii=False)
        # One scenario to a line.
        text = text.replace('},"', '},\n"') + "\n"
        path.write_text(text, encoding="utf-8", newline="\n")
        print(f"wrote {path}")

    if not args.paint_only:
        records = twice(events)
        write("events", {"scenarios": {name: {"steps": EVENTS[name], "records": records[name]}
                                       for name in EVENTS}})
        write("layout", {"font": "10px/12px Ahem", "viewport": [offsets.WIDTH, offsets.HEIGHT],
                         "painted": PAINTED,
                         "boxes": {name: {"attributes": a, "style": s, "width": w,
                                          "box_style": "".join(more)}
                                   for name, (a, s, w, *more) in BOXES.items()},
                         "states": twice(layout)})
    sign_boxes = {}
    for state in ("broken", "empty", "absent", "loading"):
        screenshot, sign_boxes[state] = twice(lambda state=state: painted(state))
        name = state if state == "loading" else f"{state}-without-sign"
        (args.output / f"{name}-linux.png").write_bytes(screenshot)
    write("sign-boxes", {"states": sign_boxes})
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
