#!/usr/bin/env python3
"""Record what a canvas draws from an `<img>` whose `src` has just changed.

Writes `tests/fidelity/fixtures/image-element-v1/canvas-source-linux.json`: for
each step the image's `complete`, the pixel that `drawImage` leaves on a green
canvas, and what `createPattern` gives. The images come from a server of this
script on loopback. Run it in a network namespace whose only interface is
loopback: `unshare --user --map-root-user --net`, then bring `lo` up. It runs
twice and must match. `crates/divui/tests/image_element.rs` reads the file.
"""

from __future__ import annotations

import argparse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import sys
import threading

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_image_element_oracle as images  # noqa: E402
import capture_offset_metrics_oracle as offsets  # noqa: E402

OUTPUT = images.FIXTURES / "canvas-source-linux.json"
FILES = {"/yellow.png": images.png(20, 20, (255, 255, 0)), "/red.png": images.png(20, 20, (255, 0, 0))}
PAGE = b"<!doctype html><canvas id=canvas width=20 height=20></canvas><img id=image src=yellow.png>"
SCRIPT = """(async () => {
  const image = document.getElementById('image');
  const context = document.getElementById('canvas').getContext('2d');
  const settled = () => new Promise(done => { image.onload = image.onerror = () => done(); });
  if (!image.complete) await settled();
  const records = [];
  const record = (step) => {
    context.fillStyle = '#0f0';
    context.fillRect(0, 0, 20, 20);
    let draw, pattern;
    try {
      context.drawImage(image, 0, 0);
      draw = Array.from(context.getImageData(10, 10, 1, 1).data);
    } catch (error) { draw = error.name; }
    try { pattern = context.createPattern(image, 'repeat') ? 'pattern' : null; } catch (error) { pattern = error.name; }
    records.push({step, complete: image.complete, draw, pattern});
  };
  record('loaded');
  for (const src of ['red.png', 'yellow.png', 'missing.png', 'red.png']) {
    image.src = src;
    record(`src = ${src}`);
    await settled();
    record(`${src} settled`);
  }
  return records;
})()"""


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):  # noqa: N802
        body = PAGE if self.path == "/page.html" else FILES.get(self.path)
        self.send_response(404 if body is None else 200)
        self.send_header("Content-Type", "text/html" if self.path == "/page.html" else "image/png")
        self.send_header("Content-Length", str(len(body or b"")))
        self.end_headers()
        self.wfile.write(body or b"")

    def log_message(self, *_arguments):
        pass


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    server.daemon_threads = True
    threading.Thread(target=server.serve_forever, daemon=True).start()

    def capture() -> list:
        with offsets.LinuxChrome(args.chrome) as browser:
            images.visit(browser, f"http://127.0.0.1:{server.server_port}/page.html")
            return browser.evaluate(SCRIPT, await_promise=True)

    records = images.twice(capture)
    lines = ",\n".join("  " + json.dumps(record) for record in records)
    args.output.write_text(
        f'{{"chromium": {json.dumps(offsets.CHROMIUM_VERSION)}, "platform": "linux", "records": [\n{lines}\n]}}\n',
        encoding="utf-8", newline="\n")
    print(f"{len(records)} steps recorded")
    return 0


if __name__ == "__main__":
    sys.exit(main())
