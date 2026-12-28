#!/usr/bin/env python3
"""Capture what pinned Chromium 147 does with a `<video>` that gets raw frames.

A page makes RGBA frames with `VideoFrame` and feeds them to a `<video>`
through a `MediaStreamTrackGenerator`, so no decoder and no compression is
part of the result. `tests/fidelity/fixtures/video-frames-v1` gets
`chromium-linux.json`:

- `events`: the events one element fires, and what it says about itself, while
  its source starts, changes the size of its frames, ends and is replaced.
- `file`: the `ended` event of a short sound file.
- `callbacks`: the order of `requestVideoFrameCallback` and
  `requestAnimationFrame` callbacks in one frame, and their times.
- `drawn`: the pixels that `drawImage(video)` draws, by state.
- `boxes`: the size of the box, by style, attributes and state.
- `press`: what is selected after a click on a `<video>` and after a drag from
  it over text.
- `scenes`: the elements of the screenshots.

and `chromium-linux/<scene>-<scale>.png`, screenshots at real device scales.

The page comes from a server of this script on loopback, because the frame
interfaces need a trustworthy origin. Run it in a network namespace whose only
interface is loopback: `unshare --user --map-root-user --net`, then bring `lo`
up. Each part runs twice and must match. `crates/divui/tests/video_oracle.rs`
reads the files.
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
FIXTURES = ROOT / "tests/fidelity/fixtures/video-frames-v1"
WIDTH, HEIGHT = offsets.WIDTH, offsets.HEIGHT
SCALES = (1.0, 1.25, 1.5, 2.0)


def png(width: int, height: int, pixel) -> bytes:
    """An RGB PNG whose colours `pixel(x, y)` gives."""
    def chunk(kind: bytes, body: bytes) -> bytes:
        return (struct.pack(">I", len(body)) + kind + body
                + struct.pack(">I", zlib.crc32(kind + body)))
    rows = b"".join(b"\0" + b"".join(bytes(pixel(x, y)) for x in range(width))
                    for y in range(height))
    return (b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))


POSTER = "data:image/png;base64," + base64.b64encode(
    png(40, 20, lambda x, y: (x * 6, 90, y * 12))).decode()

# The frames of the page, by name: width and height. `fill` in SCRIPT, and in
# the test, has the colours.
FRAMES = {"wide": (16, 9), "tall": (6, 8), "large": (160, 90), "clear": (8, 8)}

SCRIPT = """
const FRAMES = %FRAMES%, POSTER = %POSTER%;
const fill = (name, width, height) => {
  const data = new Uint8Array(width * height * 4);
  for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
    const at = (y * width + x) * 4;
    data[at] = Math.floor(x * 255 / (width - 1));
    data[at + 1] = Math.floor(y * 255 / (height - 1));
    data[at + 2] = (x + y) % 2 * 255;
    data[at + 3] = name === 'clear' ? Math.floor(x * 255 / (width - 1)) : 255;
  }
  return data;
};
const feed = () => {
  const track = new MediaStreamTrackGenerator({kind: 'video'});
  const writer = track.writable.getWriter();
  let time = 0;
  return {
    stream: new MediaStream([track]),
    push: name => {
      const [codedWidth, codedHeight] = FRAMES[name];
      return writer.write(new VideoFrame(fill(name, codedWidth, codedHeight),
        {format: 'RGBA', codedWidth, codedHeight, timestamp: time++ * 40000}));
    },
  };
};
const sleep = time => new Promise(done => setTimeout(done, time));
const frames = async count => {
  while (count--) await new Promise(done => requestAnimationFrame(done));
};
const make = attributes => {
  const video = document.createElement('video');
  video.muted = video.autoplay = true;
  for (const [name, value] of Object.entries(attributes)) video.setAttribute(name, value);
  return video;
};
const show = async (video, name) => {
  const source = feed();
  video.srcObject = source.stream;
  let shown = false;
  video.requestVideoFrameCallback(() => { shown = true; });
  // A frame from before the element listens to the track is lost, and nothing
  // says when it does. Every try has the same picture.
  while (!shown) {
    await source.push(name);
    await sleep(50);
  }
  return source;
};
"""

EVENTS = """(async () => {
  const names = ['abort', 'emptied', 'loadstart', 'durationchange', 'resize', 'loadedmetadata',
    'loadeddata', 'canplay', 'canplaythrough', 'play', 'playing', 'pause', 'ended', 'error'];
  const video = make({}), log = [], steps = [], flags = {};
  for (const name of names) video.addEventListener(name, event => {
    flags[name] = {bubbles: event.bubbles, cancelable: event.cancelable};
    log.push(name);
  });
  document.body.append(video);
  const step = async (name, act) => {
    await act();
    await sleep(400);
    steps.push({name, events: log.splice(0), size: [video.videoWidth, video.videoHeight],
      has_frame: video.readyState >= 2, ended: video.ended, error: video.error?.code ?? 0,
      box: [video.clientWidth, video.clientHeight]});
  };
  let first = feed(), second = feed();
  await step('source', () => { video.srcObject = first.stream; });
  await step('frame', () => first.push('wide'));
  await step('same size', () => first.push('wide'));
  await step('other size', () => first.push('tall'));
  await step('replaced', () => { video.srcObject = second.stream; });
  await step('frame of the other', () => second.push('wide'));
  await step('none', () => { video.srcObject = null; });
  await step('no source of frames', () => { video.src = '/nothing'; });
  await step('src again', () => { video.src = '/nothing'; });
  await step('src removed', () => { video.removeAttribute('src'); });
  await step('load', () => { video.load(); });
  return {steps, flags};
})()"""

# A sound of a tenth of a second stands for a file that ends: Chromium does not
# end a stream of frames.
FILE = """(async () => {
  const count = 800, bytes = new ArrayBuffer(44 + count), data = new DataView(bytes);
  const text = (at, value) => {
    for (let i = 0; i < value.length; i++) data.setUint8(at + i, value.charCodeAt(i));
  };
  text(0, 'RIFF'); data.setUint32(4, 36 + count, true); text(8, 'WAVEfmt ');
  data.setUint32(16, 16, true); data.setUint16(20, 1, true); data.setUint16(22, 1, true);
  data.setUint32(24, 8000, true); data.setUint32(28, 8000, true);
  data.setUint16(32, 1, true); data.setUint16(34, 8, true);
  text(36, 'data'); data.setUint32(40, count, true);
  for (let i = 0; i < count; i++) data.setUint8(44 + i, 128);
  const video = make({}), events = [];
  const finished = new Promise(done => video.addEventListener('ended', event => {
    events.push({bubbles: event.bubbles, cancelable: event.cancelable, ended: video.ended});
    done();
  }));
  document.body.append(video);
  video.src = URL.createObjectURL(new Blob([bytes], {type: 'audio/wav'}));
  await finished;
  await sleep(200);
  return events;
})()"""

CALLBACKS = """(async () => {
  const video = make({}), source = feed(), log = [];
  document.body.append(video);
  video.srcObject = source.stream;
  await sleep(200);
  let done;
  const finished = new Promise(resolve => { done = resolve; });
  const frame = now => {
    log.push(['frame', now]);
    if (log.some(([name]) => name === 'video')) done(); else requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
  video.requestVideoFrameCallback((now, data) => {
    log.push(['video', now]);
    video.data = {width: data.width, height: data.height, presented: data.presentedFrames};
  });
  await source.push('wide');
  await finished;
  const at = log.findIndex(([name]) => name === 'video');
  return {order: log.slice(at).map(([name]) => name), same_time: log[at][1] === log[at + 1][1],
    ...video.data};
})()"""

DRAWN = """(async () => {
  const read = video => {
    const canvas = document.createElement('canvas');
    [canvas.width, canvas.height] = FRAMES.wide;
    const context = canvas.getContext('2d');
    context.fillStyle = 'rgb(1, 2, 3)';
    context.fillRect(0, 0, canvas.width, canvas.height);
    let error = '';
    try { context.drawImage(video, 0, 0); } catch (reason) { error = reason.name; }
    return {pixels: [...context.getImageData(0, 0, canvas.width, canvas.height).data], error};
  };
  const empty = make({}), poster = make({poster: POSTER}), shown = make({});
  // Each inside the viewport: a video that is not gets no frame callback.
  for (const video of [empty, poster, shown]) video.style.width = '40px';
  document.body.append(empty, poster, shown);
  await sleep(200);
  await show(shown, 'wide');
  await frames(2);
  return {empty: read(empty), poster: read(poster), frame: read(shown)};
})()"""

# (style of the parent, attributes, style of the video)
BLOCK = "position: absolute; left: 0; top: 0; width: 200px; height: 120px"
FLEX = BLOCK + "; display: flex"
BOXES = [
    (BLOCK, {}, "display: block"),
    (BLOCK, {}, "display: block; width: 100px"),
    (BLOCK, {}, "display: block; height: 60px"),
    (BLOCK, {}, "display: block; width: 90px; height: 70px"),
    (BLOCK, {}, "display: block; width: 50%"),
    (BLOCK, {}, "display: block; max-width: 100%"),
    (BLOCK, {}, "display: block; max-width: 80px; height: auto"),
    (BLOCK, {}, "display: block; max-height: 40px"),
    (BLOCK, {}, "display: block; min-width: 330px"),
    (BLOCK, {}, "display: block; width: 100px; aspect-ratio: 1"),
    (BLOCK, {}, "display: block; width: 100px; aspect-ratio: auto 1"),
    (BLOCK, {}, "display: block; width: 100px; padding: 5px; border: 2px solid; "
                "box-sizing: border-box"),
    (BLOCK, {"width": "120"}, "display: block"),
    (BLOCK, {"height": "50"}, "display: block"),
    (BLOCK, {"width": "120", "height": "50"}, "display: block"),
    (BLOCK, {"width": "120", "height": "50"}, "display: block; width: 60px; height: auto"),
    (BLOCK, {"width": "50%"}, "display: block"),
    (FLEX, {}, ""),
    (FLEX, {}, "flex: 1"),
    (FLEX, {}, "align-self: start; width: 100px"),
]

MEASURE = """(async boxes => {
  const videos = [];
  for (const state of ['empty', 'poster', 'frame'])
    for (const [parent, attributes, style] of boxes) {
      const box = document.createElement('div');
      box.style.cssText = parent;
      const video = make(state === 'empty' ? attributes : {...attributes, poster: POSTER});
      video.style.cssText = style;
      box.append(video);
      document.body.append(box);
      videos.push([state, video]);
    }
  await sleep(300);
  for (const [state, video] of videos) if (state === 'frame') await show(video, 'large');
  await frames(2);
  const sizes = {empty: [], poster: [], frame: []};
  for (const [state, video] of videos) {
    const {width, height} = video.getBoundingClientRect();
    sizes[state].push([width, height]);
  }
  return sizes;
})(%BOXES%)"""

# Each element of a scene: its style and frame. Without one it shows POSTER.
CELL = "position: absolute; width: 90px; height: 70px; left: {x}px; top: {y}px; "


def scene(cells) -> list:
    return [[CELL.format(x=10 + 97 * (index % 4), y=10 + 96 * (index // 4)) + style, name]
            for index, (style, name) in enumerate(cells)]


SCENES = {
    "fit": scene([
        ("", "wide"), ("", "tall"), ("object-fit: cover", "wide"), ("object-fit: cover", "tall"),
        ("object-fit: fill", "wide"), ("object-fit: none", "tall"),
        ("object-fit: scale-down", "large"), ("object-fit: none", "large"),
        ("object-position: 0 0", "wide"), ("object-position: right 7px bottom 3px", "wide"),
        ("object-fit: cover; object-position: 10% 90%", "large"),
        ("image-rendering: pixelated", "tall"),
    ]),
    "box": scene([
        ("border-radius: 12px", "wide"), ("border-radius: 12px; object-fit: cover", "large"),
        ("border-radius: 50%; object-fit: cover", "tall"),
        ("border-radius: 9px; border: 3px solid rgb(20, 90, 200); object-fit: cover", "wide"),
        ("background: rgb(0, 0, 0)", "wide"), ("background: rgb(250, 220, 90)", "tall"),
        ("padding: 6px 9px; background: rgb(200, 230, 200); box-sizing: border-box", "wide"),
        ("opacity: 0.5; background: rgb(0, 0, 0)", "wide"),
        ("object-fit: fill", "clear"), ("object-fit: fill; background: rgb(250, 220, 90)", "clear"),
        ("transform: translate(3px, 4px)", "wide"), ("border: 1px solid black", "large"),
    ]),
    "more": scene([
        ("object-fit: fill; background: rgb(0, 0, 0)", "wide"),
        ("object-fit: fill; background: rgb(0, 0, 0); border-radius: 12px; padding: 5px; "
         "box-sizing: border-box", "wide"),
        ("object-fit: fill; transform: rotate(8deg)", "wide"),
        ("transform: scale(0.75)", "wide"),
        ("object-fit: none; overflow: visible; width: 60px; height: 40px; margin: 20px", "large"),
        ("margin: 0.4px 0 0 0.4px", "wide"), ("object-fit: fill; margin: 0.7px 0 0 0.3px", "tall"),
        ("opacity: 0.5; object-fit: fill", "wide"),
        ("opacity: 0.5; object-fit: fill", "clear"),
        ("object-fit: fill; background: rgb(250, 220, 90); border-radius: 12px", "clear"),
        ("clip-path: circle(30px)", "wide"), ("outline: 2px solid rgb(200, 0, 0)", "wide"),
    ]),
    # A cover picture is wider ("wide") or higher ("tall") than these boxes.
    "clip": scene([(style + "; object-fit: cover; width: 40px; height: 40px; margin: 15px 25px", name)
                   for style, name in [
        ("overflow-x: visible; overflow-y: clip", "wide"),
        ("overflow-x: clip; overflow-y: visible", "wide"),
        ("overflow-x: clip; overflow-y: visible", "tall"),
        ("overflow-clip-margin: 5px", "wide"),
        ("overflow-clip-margin: content-box 5px; padding: 4px", "wide"),
        ("overflow-clip-margin: border-box; padding: 6px; border: 3px solid rgb(20, 90, 200); "
         "box-sizing: border-box", "wide"),
        ("overflow-clip-margin: padding-box; padding: 6px; background: rgb(250, 220, 90); "
         "box-sizing: border-box", "wide"),
        ("overflow-x: visible; overflow-y: clip; border-radius: 10px", "wide"),
        ("overflow-clip-margin: 5px; border-radius: 10px", "wide"),
        ("overflow: hidden", "wide"),
        ("overflow: hidden; border-radius: 10px; padding: 4px", "tall"),
        ("overflow-clip-margin: 3px", "tall"),
    ]]),
    # The other values of `overflow` and boxes with padding. Without a frame a
    # cell is a poster, which paints as an `<img>`.
    "margins": scene([(style + "; object-fit: cover; width: 40px; height: 40px; margin: 15px 25px", name)
                      for style, name in [
        ("overflow: hidden; overflow-clip-margin: 5px", "wide"),
        ("overflow: auto; overflow-clip-margin: 5px", "tall"),
        ("overflow-x: hidden; overflow-y: visible", "tall"),
        ("overflow-clip-margin: 5px; padding: 4px; background: rgb(250, 220, 90)", "wide"),
        ("overflow-clip-margin: border-box 2px; padding: 4px; border: 3px solid rgb(20, 90, 200); "
         "border-radius: 12px", "tall"),
        ("overflow-clip-margin: padding-box; padding: 6px; border: 3px solid rgb(20, 90, 200); "
         "border-radius: 12px; overflow: hidden", "wide"),
        ("overflow: visible; contain: paint", "wide"),
        ("overflow-clip-margin: 2.4px", "wide"),
        ("overflow-clip-margin: 5px", None),
        ("overflow-clip-margin: border-box; padding: 6px; background: rgb(250, 220, 90)", None),
        ("overflow-clip-margin: 5px; border-radius: 10px", None),
        ("overflow: hidden; overflow-clip-margin: 5px", None),
    ]]),
    # Clips whose edges are between two pixels.
    "edges": scene([("object-fit: cover; width: 40px; height: 40px; margin: 15px 25px; " + style, name)
                    for style, name in [
        ("margin-left: 25.3px; overflow-clip-margin: 5px", "wide"),
        ("margin-left: 25.3px", "wide"),
        ("margin-left: 25.5px; overflow-clip-margin: 2.4px", "wide"),
        ("overflow-clip-margin: 2.4px", "wide"),
        ("margin-left: 25.6px; overflow-clip-margin: 5px", "wide"),
        ("margin-left: 25.6px; overflow-clip-margin: 2.6px", "wide"),
        ("margin-top: 15.3px; overflow-clip-margin: 5px", "tall"),
        ("margin-top: 15.6px; overflow-clip-margin: 2.4px", "tall"),
        ("width: 40.7px; overflow-clip-margin: 3px", "wide"),
        ("margin-left: 25.3px; border-radius: 10px", "wide"),
        ("margin-left: 25.3px; border-radius: 10px; overflow-clip-margin: 5px", "wide"),
        ("margin-left: 25.6px; width: 40.7px", "wide"),
    ]]),
    "poster": scene([
        ("", None), ("object-fit: cover", None), ("object-fit: none", None),
        ("border-radius: 12px; object-fit: cover", None),
        ("background: rgb(0, 0, 0)", None), ("object-position: 0 100%", None),
    ]),
}

# A page to press on, by the state of its video, and what stays or becomes
# selected: after a click with a word selected, and after a drag from the
# video to the end of the text below it.
PRESS = """(async state => {
  document.body.style.margin = 0;
  const line = text => {
    const paragraph = document.createElement('p');
    paragraph.style.cssText = 'margin: 0; font: 20px/30px monospace';
    paragraph.textContent = text;
    document.body.append(paragraph);
    return paragraph;
  };
  const above = line('one two');
  const video = make(state === 'poster' ? {poster: POSTER} : {});
  video.style.cssText = 'display: block; width: 120px; height: 90px';
  document.body.append(video);
  line('three');
  await sleep(100);
  if (state === 'frame') await show(video, 'wide');
  getSelection().setBaseAndExtent(above.firstChild, 0, above.firstChild, 3);
  await frames(2);
})('%STATE%')"""

PAINT = """(async cells => {
  document.documentElement.style.background = 'white';
  document.body.style.margin = 0;
  const videos = cells.map(([style, name]) => {
    const video = make(name ? {} : {poster: POSTER});
    video.style.cssText = style;
    document.body.append(video);
    return [video, name];
  });
  await sleep(300);
  for (const [video, name] of videos) if (name) await show(video, name);
  await frames(4);
})(%CELLS%)"""


# The points of a press, a drag and a release on that page.
PRESSES = {"click": [(60, 75)], "drag": [(60, 75), (62, 90), (40, 130), (119, 135)]}


class Handler(BaseHTTPRequestHandler):
    """An empty page with the script of this file."""

    def do_GET(self) -> None:  # noqa: N802
        if self.path != "/page":
            self.send_error(404)
            return
        script = (SCRIPT.replace("%FRAMES%", json.dumps(FRAMES))
                  .replace("%POSTER%", json.dumps(POSTER)))
        body = f"<!DOCTYPE html><meta charset=utf-8><body><script>{script}</script>".encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_args) -> None:
        pass


class ScaledChrome(offsets.LinuxChrome):
    """The same browser at a real device scale."""

    def __init__(self, chrome: Path, scale: float):
        super().__init__(chrome)
        launch = self.harness.device_scale_launch
        self.harness.device_scale_launch = lambda width, height, _scale: launch(
            width, height, scale)


def twice(name: str, capture):
    first, second = capture(), capture()
    if first != second:
        raise RuntimeError(f"two runs of {name} differ")
    return first


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES)
    parser.add_argument("--scene", action="append", choices=sorted(SCENES),
                        help="record only this scene and keep the rest of the record in --output; "
                             "repeatable")
    parser.add_argument("--press", action="store_true",
                        help="record only `press` and the scenes of --scene, and keep the rest")
    args = parser.parse_args()
    (args.output / "chromium-linux").mkdir(parents=True, exist_ok=True)
    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    server.daemon_threads = True
    threading.Thread(target=server.serve_forever, daemon=True).start()
    origin = f"http://127.0.0.1:{server.server_port}"

    def open_page(browser) -> None:
        browser.client.command("Page.navigate", {"url": f"{origin}/page"})
        browser.evaluate(
            "new Promise(done => { const wait = () => document.readyState === 'complete' && "
            "location.pathname === '/page' ? done() : setTimeout(wait, 10); wait() })",
            await_promise=True)

    def fresh(expression: str, scale: float = 1.0, shot: bool = False):
        with ScaledChrome(args.chrome, scale) as browser:
            open_page(browser)
            if browser.evaluate("devicePixelRatio") != scale:
                raise RuntimeError(f"the device scale is not {scale}")
            value = browser.evaluate(expression, await_promise=True)
            if not shot:
                return value
            picture = browser.client.command("Page.captureScreenshot", {
                "format": "png", "captureBeyondViewport": False})
            return base64.b64decode(picture["data"])

    def press(state: str) -> dict:
        found = {}
        for name, points in PRESSES.items():
            with ScaledChrome(args.chrome, 1.0) as browser:
                open_page(browser)
                browser.evaluate(PRESS.replace("%STATE%", state), await_promise=True)
                for index, (x, y) in enumerate(points):
                    browser.client.command("Input.dispatchMouseEvent", {
                        "type": "mousePressed" if index == 0 else "mouseMoved", "x": x, "y": y,
                        "button": "left", "buttons": 1, "clickCount": 1 if index == 0 else 0})
                x, y = points[-1]
                browser.client.command("Input.dispatchMouseEvent", {
                    "type": "mouseReleased", "x": x, "y": y, "button": "left", "clickCount": 1})
                found[name] = browser.evaluate("getSelection().toString()")
        return found

    def presses() -> dict:
        return {"points": PRESSES, "selected": {
            state: twice(f"press on {state}", lambda: press(state))
            for state in ("empty", "poster", "frame")}}

    target = args.output / "chromium-linux.json"
    if args.scene or args.press:
        record = json.loads(target.read_text(encoding="utf-8"))
        known = [record["chromium"], record["viewport"], record["poster"], record["frames"]]
        if known != [offsets.CHROMIUM_VERSION, [WIDTH, HEIGHT], POSTER, json.loads(
                json.dumps(FRAMES))]:
            raise RuntimeError("the record is of another browser or page")
        record.pop("scenes")
        if args.press:
            record["press"] = presses()
        record["scenes"] = SCENES
    else:
        boxes = [list(box) for box in BOXES]
        record = {
            "chromium": offsets.CHROMIUM_VERSION, "platform": "linux",
            "viewport": [WIDTH, HEIGHT], "poster": POSTER, "frames": FRAMES,
            "events": twice("events", lambda: fresh(EVENTS)),
            "file": twice("file", lambda: fresh(FILE)),
            "callbacks": twice("callbacks", lambda: fresh(CALLBACKS)),
            "drawn": twice("drawn", lambda: fresh(DRAWN)),
            "boxes": {"cases": boxes, "sizes": twice("boxes", lambda: fresh(
                MEASURE.replace("%BOXES%", json.dumps(boxes))))},
            "press": presses(), "scenes": SCENES,
        }
    for name, cells in SCENES.items():
        if (args.scene or args.press) and name not in (args.scene or ()):
            continue
        for scale in SCALES:
            shot = twice(f"{name} at {scale:g}", lambda: fresh(
                PAINT.replace("%CELLS%", json.dumps(cells)), scale, True))
            (args.output / "chromium-linux" / f"{name}-{scale:g}.png").write_bytes(shot)
    text = "{\n" + ",\n".join(
        f" {json.dumps(name)}: {json.dumps(value)}" for name, value in record.items()) + "\n}\n"
    target.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
