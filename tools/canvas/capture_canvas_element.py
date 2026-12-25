#!/usr/bin/env python3
"""Capture pinned Chromium 147's <canvas> element behavior as an oracle.

Two results for one platform, written under
tests/fidelity/fixtures/canvas-element-v1:

- Frames: each page in pages.txt at device scales 1, 1.25, 1.5 and 2, with the
  census harness's launcher, which uses real zoom above scale 1 (RFC 0010).
  They are chromium-<platform>/<page>-<scale>.png.
- State: the default size, width and height parsing, what resets a bitmap, and
  cloning, evaluated in the same Chromium. It is the "state" key of
  chromium-<platform>.json, beside each frame's SHA-256.

    python tools/canvas/capture_canvas_element.py --platform windows --chrome <chrome.exe>
    python3 tools/canvas/capture_canvas_element.py --platform linux --chrome <chrome>
    ... --check   fails unless a recapture matches the committed oracle
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import html
import importlib.util
import json
from pathlib import Path
import shutil
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
EVIDENCE = ROOT / "tests/fidelity/fixtures/canvas-element-v1"
SPEC = EVIDENCE / "pages.txt"
WIDTH = 120
HEIGHT = 80
SCALES = ["1", "1.25", "1.5", "2"]
CONTEXTS = {"none": None, "2d": "{}", "2d-opaque": "{alpha:false}"}

STATE_JS = r"""
(() => {
  const make = (attributes = {width: 4, height: 4}) => {
    const canvas = document.createElement("canvas");
    for (const [name, value] of Object.entries(attributes)) canvas.setAttribute(name, value);
    const context = canvas.getContext("2d");
    context.fillStyle = "#f00";
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.fillStyle = "#123456";
    context.translate(1, 0);
    return {canvas, context};
  };
  const observe = ({canvas, context}) => {
    const transform = context.getTransform();
    return {
      width: canvas.width,
      height: canvas.height,
      kept: context.getImageData(0, 0, 1, 1).data[3] !== 0,
      fillStyle: context.fillStyle,
      translated: transform.e !== 0,
    };
  };
  const reset = (change, attributes) => {
    const made = make(attributes);
    change(made.canvas);
    return observe(made);
  };
  const parsed = (name, value) => {
    const canvas = document.createElement("canvas");
    canvas.setAttribute(name, value);
    return name === "width" ? canvas.width : canvas.height;
  };
  const assigned = (name, value) => {
    const canvas = document.createElement("canvas");
    canvas[name] = value;
    return {value: canvas[name], attribute: canvas.getAttribute(name)};
  };
  const attributes = ["10", " 10", "\t10", "10px", "10.9", "+10", "-1", "0", "", "abc", "1e2",
    "0x10", "2147483647", "2147483648", "4294967295", "4294967296"];
  const numbers = [10, 0, 10.9, -1, 2147483647, 2147483648, 4294967295, 4294967296];
  const blank = document.createElement("canvas");

  const source = make();
  const clone = source.canvas.cloneNode(true);
  const cloneContext = clone.getContext("2d");
  const cloneBlank = cloneContext.getImageData(0, 0, 1, 1).data[3] === 0;
  cloneContext.clearRect(0, 0, 4, 4);
  const sourceKept = source.context.getImageData(0, 0, 1, 1).data[3] !== 0;

  const contexts = document.createElement("canvas");
  const first = contexts.getContext("2d", {alpha: false});
  const second = contexts.getContext("2d", {alpha: true});

  return JSON.stringify({
    default_size: [blank.width, blank.height],
    width_attribute: attributes.map(value => [value, parsed("width", value)]),
    height_attribute: attributes.map(value => [value, parsed("height", value)]),
    width_property: numbers.map(value => [value, assigned("width", value)]),
    reset: {
      set_width_same: reset(c => c.setAttribute("width", c.getAttribute("width"))),
      set_uppercase_width_same: reset(c => c.setAttribute("WIDTH", c.getAttribute("width"))),
      assign_width_same: reset(c => { c.width = c.width; }),
      set_height_same: reset(c => c.setAttribute("height", c.getAttribute("height"))),
      remove_height_present: reset(c => c.removeAttribute("height")),
      remove_width_absent: reset(c => c.removeAttribute("width"), {height: 4}),
      set_unrelated: reset(c => c.setAttribute("title", "x")),
    },
    clone: {
      size: [clone.width, clone.height],
      blank: cloneBlank,
      source_kept_after_clone_cleared: sourceKept,
    },
    context: {
      same_object: first === second,
      alpha_kept_from_first_call: first.getContextAttributes().alpha,
      unknown_kind_is_null: contexts.getContext("no-such-kind") === null,
      other_kind_after_2d_is_null: contexts.getContext("webgl") === null,
    },
  });
})()
"""


def load_module(path: Path, name: str):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def pages() -> dict[str, dict]:
    result: dict[str, dict] = {}
    for line in SPEC.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        name, element, attributes, context, draws, style = (
            part.strip() for part in line.split("|", 5)
        )
        if name in result:
            raise SystemExit(f"duplicate page {name}")
        if element not in {"div", "img", "canvas"} or context not in CONTEXTS:
            raise SystemExit(f"{name}: bad element or context")
        if element != "canvas" and (attributes or draws or context != "none"):
            raise SystemExit(f"{name}: only a canvas takes attributes, a context or draws")
        if draws and context == "none":
            raise SystemExit(f"{name}: draws need a context")
        calls = []
        for call in filter(None, (part.strip() for part in draws.split(";"))):
            color, *numbers = call.split()
            if len(numbers) != 4:
                raise SystemExit(f"{name}: bad fillRect {call!r}")
            calls.append((color, [int(number) for number in numbers]))
        result[name] = {
            "element": element,
            "attributes": attributes,
            "context": context,
            "draws": calls,
            "style": style,
        }
    return result


def document(page: dict, transparent_png: str) -> str:
    style = html.escape(page["style"], quote=True)
    if page["element"] == "div":
        body = f'<div style="{style}"></div>'
    elif page["element"] == "img":
        body = f'<img src="{transparent_png}" style="{style}">'
    else:
        body = f'<canvas id="c" {page["attributes"]} style="{style}"></canvas>'
        options = CONTEXTS[page["context"]]
        if options is not None:
            calls = "".join(
                f"x.fillStyle={json.dumps(color)};x.fillRect({','.join(map(str, rect))});"
                for color, rect in page["draws"]
            )
            body += (
                f"<script>const x=document.getElementById('c').getContext('2d',{options});"
                f"{calls}</script>"
            )
    return (
        "<!DOCTYPE html><html><head><style>"
        "html,body{margin:0;overflow:hidden;background:white}"
        f"</style></head><body>{body}</body></html>"
    )


def capture_state(traces, accountability, chrome: Path, platform: str) -> tuple[str, dict]:
    with tempfile.TemporaryDirectory(
        prefix="div-canvas-element-", ignore_cleanup_errors=True
    ) as profile:
        process, client = traces.start_chrome(accountability, str(chrome), profile, platform)
        try:
            version = traces.version(client)
            results = []
            for _ in range(2):
                reply = client.command(
                    "Runtime.evaluate", {"expression": STATE_JS, "returnByValue": True}
                )
                if "exceptionDetails" in reply:
                    raise SystemExit(json.dumps(reply["exceptionDetails"])[:2000])
                results.append(json.loads(reply["result"]["value"]))
            if results[0] != results[1]:
                raise SystemExit("two state evaluations disagree")
            return version, results[0]
        finally:
            accountability._close_chromium_client(client)
            accountability._stop_chromium_process(process)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--platform", required=True, choices=["linux", "windows"])
    parser.add_argument("--check", action="store_true", help="fail unless a recapture matches")
    args = parser.parse_args()

    accountability = load_module(
        ROOT / "tools/accountability/run_all_pixel_comparisons.py", "run_all_pixel_comparisons"
    )
    traces = load_module(ROOT / "tools/canvas/capture_canvas_traces.py", "capture_canvas_traces")
    version, state = capture_state(traces, accountability, args.chrome, args.platform)
    if version != traces.CHROMIUM_VERSION:
        raise SystemExit(f"expected Chromium {traces.CHROMIUM_VERSION}, found {version!r}")

    png = traces.png_rgba(40, 30, bytes(40 * 30 * 4))
    transparent = "data:image/png;base64," + base64.b64encode(png).decode("ascii")
    target = EVIDENCE / f"chromium-{args.platform}"
    with tempfile.TemporaryDirectory(
        prefix="div-canvas-element-", ignore_cleanup_errors=True
    ) as directory:
        directory = Path(directory)
        files = {}
        for name, page in pages().items():
            source = directory / f"{name}.html"
            source.write_text(document(page, transparent), encoding="utf-8")
            for scale in SCALES:
                frame = f"{name}-{scale}.png"
                if not accountability.render_chrome(
                    str(source), str(directory / frame), str(args.chrome), str(args.chrome.parent),
                    logical_width=WIDTH, logical_height=HEIGHT, device_scale=float(scale),
                ):
                    raise SystemExit(f"Chromium capture of {name} failed at scale {scale}")
                files[frame] = hashlib.sha256((directory / frame).read_bytes()).hexdigest()
            print(f"{name}: {len(SCALES)} frames", flush=True)
        oracle = {
            "chromium": version,
            "platform": args.platform,
            "device_scale": "real zoom above scale 1 (RFC 0010, "
            "tools/accountability/run_all_pixel_comparisons.py)",
            "viewport": [WIDTH, HEIGHT],
            "scales": SCALES,
            "state": state,
            "files": files,
        }
        manifest = EVIDENCE / f"chromium-{args.platform}.json"
        if args.check:
            if json.loads(manifest.read_text(encoding="utf-8")) != oracle:
                raise SystemExit("recapture differs from the committed oracle")
            print(f"recapture matches the committed oracle ({len(files)} frames)")
            return 0
        target.mkdir(exist_ok=True)
        for old in target.glob("*.png"):
            old.unlink()
        for frame in files:
            shutil.copyfile(directory / frame, target / frame)
    manifest.write_text(
        json.dumps(oracle, indent=1, sort_keys=True) + "\n", encoding="utf-8", newline="\n"
    )
    print(f"wrote {len(files)} frames and the state to {target}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
