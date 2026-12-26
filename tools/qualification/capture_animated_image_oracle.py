#!/usr/bin/env python3
"""Capture how pinned Chromium 147 plays animated GIFs.

`tests/fidelity/fixtures/animated-image-v1` gets the GIFs, which this script
makes, and `chromium-linux.json`:

- `frames`: what the page's `ImageDecoder` says of each file: its size, its
  repetition count and, for every frame, the duration and the composed pixels.
- `delays`: how long a frame with each delay is shown by an `img`, to 10 ms,
  measured over many loops of a two-frame file in a screencast.
- `plays`: how often a file with each loop extension is played.
- `timelines`: the frame an element shows some time after a change to the
  page, read from a screenshot in the middle of a frame.

The files come from a server of this script on loopback. Run it in a network
namespace whose only interface is loopback: `unshare --user --map-root-user
--net`, then bring `lo` up. Each part runs twice and must match.
`crates/divui/tests/animated_image.rs` reads the files.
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
import time
import zlib

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fidelity/fixtures/animated-image-v1"

# Ten colours a screenshot tells apart, then spare entries.
PALETTE = [(255, 0, 0), (0, 128, 0), (0, 0, 255), (255, 255, 0), (255, 0, 255), (0, 255, 255),
           (255, 255, 255), (0, 0, 0), (128, 128, 128), (255, 128, 0)] + [(1, 2, 3)] * 6


def lzw(indices: bytes, bits: int) -> bytes:
    """The GIF form of LZW, in sub-blocks."""
    clear, end = 1 << bits, (1 << bits) + 1
    out, buffer, filled = bytearray(), 0, 0

    def emit(code: int, size: int) -> None:
        nonlocal buffer, filled
        buffer |= code << filled
        filled += size
        while filled >= 8:
            out.append(buffer & 255)
            buffer >>= 8
            filled -= 8

    table = {bytes([i]): i for i in range(clear)}
    size, following, prefix = bits + 1, end + 1, b""
    emit(clear, size)
    for index in indices:
        word = prefix + bytes([index])
        if word in table:
            prefix = word
            continue
        emit(table[prefix], size)
        if following < 4096:
            table[word] = following
            if following == 1 << size and size < 12:
                size += 1
            following += 1
        else:
            emit(clear, size)
            table = {bytes([i]): i for i in range(clear)}
            size, following = bits + 1, end + 1
        prefix = bytes([index])
    if prefix:
        emit(table[prefix], size)
    emit(end, size)
    if filled:
        out.append(buffer & 255)
    blocks = b"".join(bytes([len(out[i:i + 255])]) + bytes(out[i:i + 255])
                      for i in range(0, len(out), 255))
    return bytes([bits]) + blocks + b"\0"


def frame(delay: int, indices, *, box=(0, 0, 8, 8), dispose: int = 0, clear=None,
          palette=None, interlaced: bool = False) -> bytes:
    """One frame: `indices` is a palette index for every pixel, or one for
    all; `delay` is in hundredths of a second; `clear` is the index that is
    transparent."""
    x, y, width, height = box
    pixels = bytes([indices] * (width * height)) if isinstance(indices, int) else bytes(indices)
    assert len(pixels) == width * height
    if interlaced:
        rows = [pixels[r * width:(r + 1) * width] for r in range(height)]
        order = [*range(0, height, 8), *range(4, height, 8), *range(2, height, 4),
                 *range(1, height, 2)]
        pixels = b"".join(rows[r] for r in order)
    control = struct.pack("<BBBBHBB", 0x21, 0xF9, 4, dispose << 2 | (clear is not None),
                          delay, clear or 0, 0)
    flags = (0x80 | 3 if palette else 0) | (0x40 if interlaced else 0)
    local = b"".join(bytes(color) for color in palette) if palette else b""
    return (control + struct.pack("<BHHHHB", 0x2C, x, y, width, height, flags) + local
            + lzw(pixels, 4))


def gif(frames: list[bytes], *, loop=0, size=(8, 8), background: int = 0) -> bytes:
    """`loop` is the count in the NETSCAPE2.0 extension, or None for none."""
    header = b"GIF89a" + struct.pack("<HHBBB", *size, 0x80 | 0x70 | 3, background, 0)
    header += b"".join(bytes(color) for color in PALETTE)
    if loop is not None:
        header += b"\x21\xff\x0bNETSCAPE2.0\x03\x01" + struct.pack("<H", loop) + b"\0"
    return header + b"".join(frames) + b";"


CHECKER = [(x + y) % 2 * 2 for y in range(4) for x in range(4)]
HOLED = [15 if 2 <= x < 6 and 2 <= y < 6 else 3 for y in range(8) for x in range(8)]
STRIPES = [y % 8 for y in range(8) for _ in range(8)]
OTHER = [(10, 20, 30), (200, 100, 50)] + [(9, 9, 9)] * 14

COMPOSED = {
    "whole": gif([frame(10, 0), frame(20, 1), frame(30, 2)]),
    "kept": gif([frame(10, 0, dispose=1), frame(10, 1, box=(1, 1, 3, 3), dispose=1),
                 frame(10, 2, box=(3, 3, 4, 4), dispose=0), frame(10, 4, box=(6, 0, 2, 2))]),
    "cleared": gif([frame(10, 0, dispose=1), frame(10, 1, box=(1, 1, 4, 4), dispose=2),
                    frame(10, 2, box=(3, 3, 4, 4), dispose=2), frame(10, 4, box=(6, 0, 2, 2))]),
    "restored": gif([frame(10, 0, dispose=1), frame(10, 1, box=(1, 1, 4, 4), dispose=3),
                     frame(10, 2, box=(3, 3, 4, 4), dispose=3), frame(10, 4, box=(6, 0, 2, 2))]),
    "transparent": gif([frame(10, HOLED, clear=15, dispose=1),
                        frame(10, CHECKER, box=(2, 2, 4, 4), clear=2, dispose=1),
                        frame(10, CHECKER, box=(3, 2, 4, 4), clear=0, dispose=2),
                        frame(10, HOLED, clear=3)]),
    "small-first": gif([frame(10, 1, box=(2, 2, 3, 3), dispose=1),
                        frame(10, 2, box=(4, 4, 3, 3), dispose=2),
                        frame(10, 3, box=(0, 0, 2, 2))], background=4),
    "cleared-first": gif([frame(10, HOLED, clear=15, dispose=2),
                          frame(10, 1, box=(1, 1, 2, 2))], background=4),
    "restored-first": gif([frame(10, 0, dispose=3), frame(10, 1, box=(1, 1, 2, 2))]),
    "palettes": gif([frame(10, 0, dispose=1),
                     frame(10, [n % 2 for n in range(16)], box=(0, 0, 4, 4), palette=OTHER)]),
    "interlaced": gif([frame(10, STRIPES, interlaced=True), frame(10, 1, box=(0, 0, 8, 3))]),
    "past-the-edge": gif([frame(10, 0), frame(10, 1, box=(5, 5, 6, 6))]),
    "wide-first": gif([frame(10, 0, box=(0, 0, 10, 9)), frame(10, 1, box=(5, 5, 3, 3))]),
    "play-once": gif([frame(10, 0), frame(10, 1)], loop=None),
    "play-3": gif([frame(10, 0), frame(10, 1)], loop=2),
    "one-frame": gif([frame(10, 5)]),
}
COMPOSED["cut-short"] = COMPOSED["whole"][:-30]

DELAYS = [0, 1, 2, 3, 4, 5, 6, 8, 10, 11, 15]
DELAY_FILES = {f"delay-{n}": gif([frame(40, 0), frame(n, 1)]) for n in DELAYS}
LOOPS = {"none": None, "1": 1, "2": 2, "4": 4}
LOOP_FILES = {f"loop-{name}": gif([frame(20, 0), frame(20, 1)], loop=loop)
              for name, loop in LOOPS.items()}
# Ten frames of 400 ms, each a colour of its own.
CLOCK = gif([frame(40, n) for n in range(10)])
ONCE = gif([frame(20, n) for n in range(4)], loop=None)

FILES = {**COMPOSED, **DELAY_FILES, **LOOP_FILES, "clock": CLOCK, "once": ONCE}


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):  # noqa: N802
        path = self.path.split("?")[0]
        name = path.strip("/").removesuffix(".gif")
        if name in FILES:
            kind, body = "image/gif", FILES[name]
        else:
            kind, body = "text/html", (
                b"<!DOCTYPE html><style>body{margin:0;background:#c0c0c0}img,div.box{position:absolute;"
                b"width:20px;height:20px;top:0}</style><body>")
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_arguments):
        pass


DECODE = """
(async (names) => {
  const files = {};
  for (const name of names) {
    const data = await (await fetch(`/${name}.gif`)).arrayBuffer();
    const decoder = new ImageDecoder({data, type: 'image/gif'});
    await decoder.tracks.ready;
    await decoder.completed.catch(() => {});
    const track = decoder.tracks.selectedTrack;
    const file = {frame_count: track.frameCount, frames: []};
    file.repeats = track.repetitionCount === Infinity ? 'infinite' : track.repetitionCount;
    const image = new Image();
    image.src = `/${name}.gif`;
    await new Promise(done => { image.onload = image.onerror = done; });
    file.natural = [image.naturalWidth, image.naturalHeight];
    for (let index = 0; index < track.frameCount; index++) {
      try {
        const {image: shown, complete} = await decoder.decode({frameIndex: index});
        const [width, height] = [shown.displayWidth, shown.displayHeight];
        const pixels = new Uint8Array(width * height * 4);
        await shown.copyTo(pixels, {format: 'RGBA'});
        const hex = [];
        for (let at = 0; at < pixels.length; at += 4)
          hex.push([...pixels.subarray(at, at + 4)].map(v => v.toString(16).padStart(2, '0')).join(''));
        const colors = [...new Set(hex)];
        const rows = [];
        for (let y = 0; y < height; y++)
          rows.push(hex.slice(y * width, (y + 1) * width)
            .map(color => colors.indexOf(color).toString(36)).join(''));
        file.frames.push({duration_ms: shown.duration / 1000, complete, size: [width, height],
                          colors, rows});
        shown.close();
      } catch (error) {
        file.frames.push({error: error.name});
      }
    }
    files[name] = file;
  }
  return files;
})
"""


def picture_colors(png: bytes, points) -> list[tuple[int, int, int]]:
    """The colours of an 8-bit RGB or RGBA PNG at `points`."""
    position, compressed = 8, b""
    while position < len(png):
        length, kind = struct.unpack(">I4s", png[position:position + 8])
        body = png[position + 8:position + 8 + length]
        if kind == b"IHDR":
            width, height, depth, color = struct.unpack(">IIBB", body[:10])
            if depth != 8 or color not in (2, 6):
                raise RuntimeError("unexpected PNG form")
            size = 3 if color == 2 else 4
        elif kind == b"IDAT":
            compressed += body
        position += 12 + length
    data, stride = zlib.decompress(compressed), width * size
    previous, rows = bytearray(stride), []
    for y in range(max(point[1] for point in points) + 1):
        start = y * (stride + 1)
        method, row = data[start], bytearray(data[start + 1:start + 1 + stride])
        for i in range(stride):
            left = row[i - size] if i >= size else 0
            up, corner = previous[i], previous[i - size] if i >= size else 0
            if method == 1:
                row[i] = (row[i] + left) & 255
            elif method == 2:
                row[i] = (row[i] + up) & 255
            elif method == 3:
                row[i] = (row[i] + (left + up) // 2) & 255
            elif method == 4:
                guess = left + up - corner
                near = min((left, up, corner), key=lambda v: abs(guess - v))
                row[i] = (row[i] + near) & 255
        rows.append(row)
        previous = row
    return [tuple(rows[y][x * size:x * size + 3]) for x, y in points]


def screencast(browser, names: list[str], seconds: float) -> dict[str, list[tuple[float, int]]]:
    """Each file's changes of colour: when, and to which palette entry."""
    client = browser.client
    markup = "".join(f'<img src="/{name}.gif" style="left:{20 * n}px">'
                     for n, name in enumerate(names))
    def send(method: str, params: dict) -> None:
        # Not `client.command`, which drops the events before its reply.
        request = {"id": client.next_id, "method": method, "params": params}
        client.next_id += 1
        client._send_frame(json.dumps(request).encode())

    points = [(20 * n + 10, 10) for n in range(len(names))]
    changes: dict[str, list[tuple[float, int]]] = {name: [] for name in names}
    until = time.monotonic() + seconds
    # One more change on the page every second ends each wait for an event.
    send("Page.startScreencast", {"format": "png", "everyNthFrame": 1})
    send("Runtime.evaluate", {"expression": f"document.body.innerHTML = {json.dumps(markup)};"
         "const tick = document.createElement('p'); document.body.append(tick);"
         "tick.style.marginTop = '100px';"
         "setInterval(() => { tick.textContent += '.'; }, 1000); 0"})
    while time.monotonic() < until:
        message = json.loads(client._read_message())
        if message.get("method") != "Page.screencastFrame":
            continue
        event = message["params"]
        send("Page.screencastFrameAck", {"sessionId": event["sessionId"]})
        at = event["metadata"]["timestamp"]
        for name, color in zip(names, picture_colors(base64.b64decode(event["data"]), points)):
            if color not in PALETTE[:6]:
                continue
            index = PALETTE.index(color)
            if not changes[name] or changes[name][-1][1] != index:
                changes[name].append((at, index))
    client.command("Page.stopScreencast")
    return changes


def delays(browser) -> dict[str, int]:
    shown = {}
    changes = screencast(browser, list(DELAY_FILES), 9)
    for delay, name in zip(DELAYS, DELAY_FILES):
        starts = [at for at, index in changes[name] if index == 0]
        if len(starts) < 8:
            raise RuntimeError(f"{name} was seen {len(starts)} times")
        # The screencast can miss a short frame, so a gap may be several loops.
        gaps = [after - before for before, after in zip(starts[1:], starts[2:])]
        usual = sorted(gaps)[len(gaps) // 4]
        period = sum(gaps) / sum(round(gap / usual) for gap in gaps) * 1000
        print(name, round(period - 400, 2), len(starts), file=sys.stderr)
        shown[str(delay)] = round((period - 400) / 10) * 10
    return shown


def plays(browser) -> dict[str, dict]:
    changes = screencast(browser, list(LOOP_FILES), 5)
    return {name: {"plays": sum(index == 0 for _, index in changes[f"loop-{name}"]),
                   "ends_on": changes[f"loop-{name}"][-1][1]} for name in LOOPS}


# Steps at a time in ms after the first image was there; `read` lists what is
# read of the elements by their left edge.
TIMELINES = {
    "a second element joins": [
        [0, "add('a', '/clock.gif')"], [1200, "add('b', '/clock.gif')"], [2200, "read"]],
    "another URL has its own time": [
        [0, "add('a', '/clock.gif')"], [1200, "add('b', '/clock.gif?2')"], [2200, "read"]],
    "a background joins": [
        [0, "add('a', '/clock.gif')"],
        [1200, "box('b').style.backgroundImage = 'url(/clock.gif)'"], [2200, "read"]],
    "a background alone": [
        [0, "box('a').style.backgroundImage = 'url(/clock.gif)'"], [2200, "read"]],
    "removed and added": [
        [0, "add('a', '/clock.gif')"], [1200, "get('a').remove()"],
        [2400, "add('b', '/clock.gif')"], [2600, "read"]],
    "src set again": [
        [0, "add('a', '/clock.gif')"], [1200, "get('a').src = '/clock.gif'"], [2200, "read"]],
    "src set to another and back": [
        [0, "add('a', '/clock.gif')"], [600, "get('a').src = '/one-frame.gif'"],
        [1600, "get('a').src = '/clock.gif'"], [2200, "read"]],
    "display none for a while": [
        [0, "add('a', '/clock.gif')"], [1200, "get('a').style.display = 'none'"],
        [2400, "get('a').style.display = ''"], [2600, "read"]],
    "hidden for a while": [
        [0, "add('a', '/clock.gif')"], [1200, "get('a').style.visibility = 'hidden'"],
        [2400, "get('a').style.visibility = ''"], [2600, "read"]],
    "below the page for a while": [
        [0, "add('a', '/clock.gif')"], [1200, "get('a').style.top = '9000px'"],
        [2400, "get('a').style.top = '0'"], [2600, "read"]],
    "first shown late": [
        [0, "add('a', '/clock.gif').style.display = 'none'"],
        [1200, "get('a').style.display = ''"], [2200, "read"]],
    "a second element after the end": [
        [0, "add('a', '/once.gif')"], [1500, "add('b', '/once.gif')"], [1800, "read"],
        [2600, "read"]],
    "added again after the end": [
        [0, "add('a', '/once.gif')"], [1500, "get('a').remove()"],
        [1700, "add('b', '/once.gif')"], [2000, "read"], [2900, "read"]],
}

PAGE_SCRIPT = """
window.get = id => document.getElementById(id);
window.place = (element, id) => {
  element.id = id;
  element.style.left = id === 'a' ? '0' : '20px';
  document.body.append(element);
  return element;
};
window.add = (id, src) => {
  const image = new Image();
  image.src = src;
  return place(image, id);
};
window.box = id => {
  const element = document.createElement('div');
  element.className = 'box';
  element.style.backgroundSize = '100% 100%';
  return place(element, id);
};
Promise.all(['/clock.gif', '/clock.gif?2', '/once.gif', '/one-frame.gif'].map(url => fetch(url)))
"""


def timeline(browser, origin: str, steps: list) -> list[list]:
    client = browser.client
    client.command("Page.navigate", {"url": f"{origin}/page"})
    browser.evaluate("new Promise(done => { const wait = () => document.readyState === 'complete' "
                     "&& location.pathname === '/page' ? done() : setTimeout(wait, 10); wait() })",
                     await_promise=True)
    browser.evaluate(f"({{}}, (0, eval)({json.dumps(PAGE_SCRIPT)}))", await_promise=True)
    began, reads = None, []
    for at, step in steps:
        if began is not None:
            time.sleep(max(0.0, began + at / 1000 - time.monotonic()))
        if step != "read":
            browser.evaluate(f"{step}; new Promise(done => requestAnimationFrame(done))",
                             await_promise=True)
            began = began or time.monotonic()
            continue
        shot = client.command("Page.captureScreenshot", {"format": "png"})
        colors = picture_colors(base64.b64decode(shot["data"]), [(10, 10), (30, 10)])
        reads.append([None if color == (192, 192, 192) else PALETTE.index(color)
                      for color in colors])
    return reads


def twice(name: str, capture):
    first, second = capture(), capture()
    if first != second:
        raise RuntimeError(f"two captures of {name} differ:\n{first}\n{second}")
    return first


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    server.daemon_threads = True
    threading.Thread(target=server.serve_forever, daemon=True).start()
    origin = f"http://127.0.0.1:{server.server_port}"

    def fresh(work):
        with offsets.LinuxChrome(args.chrome) as browser:
            browser.client.command("Page.navigate", {"url": f"{origin}/page"})
            browser.evaluate(
                "new Promise(done => { const wait = () => document.readyState === 'complete' && "
                "location.pathname === '/page' ? done() : setTimeout(wait, 10); wait() })",
                await_promise=True)
            return work(browser)

    record = {
        "chromium": offsets.CHROMIUM_VERSION, "platform": "linux",
        "frames": twice("frames", lambda: fresh(lambda browser: browser.evaluate(
            f"({DECODE})({json.dumps(list(COMPOSED))})", await_promise=True))),
        "delays": twice("delays", lambda: fresh(delays)),
        "plays": twice("plays", lambda: fresh(plays)),
        "timelines": {name: {"steps": steps, "reads": twice(
            name, lambda steps=steps: fresh(lambda browser: timeline(browser, origin, steps)))}
            for name, steps in TIMELINES.items()},
    }
    for name in [*COMPOSED, "clock", "once"]:
        (args.output / f"{name}.gif").write_bytes(FILES[name])
    text = json.dumps(record, separators=(",", ":")).replace('},"', '},\n"') + "\n"
    (args.output / "chromium-linux.json").write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
