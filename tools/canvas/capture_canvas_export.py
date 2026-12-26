#!/usr/bin/env python3
"""Capture pinned Chromium 147's canvas export, ImageBitmap and OffscreenCanvas behavior.

Writes tests/fidelity/fixtures/canvas-export-v1/chromium-<platform>.json with
what `toDataURL`, `toBlob`, `createImageBitmap`, `OffscreenCanvas` and `reset`
return for small canvases whose pixels come from formulas that the Rust test
repeats (see `scene` below). Two evaluations must agree. `inputs` records the
hashes of the Chrome binary and of the page script.

Run it on Linux without a network, with only loopback:

    unshare --user --map-root-user --net bash -c "ip link set lo up; \
      python3 tools/canvas/capture_canvas_export.py --platform linux --chrome <chrome>"
    ... --check          fails unless a recapture matches the committed oracle
    ... --output PATH    writes elsewhere, to compare two runs byte for byte
"""

import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
EVIDENCE = ROOT / "tests/fidelity/fixtures/canvas-export-v1"

EXPORT_JS = r"""
(async () => {
  const W = 40, H = 30;
  const pixels = (alpha) => {
    const data = new Uint8ClampedArray(W * H * 4);
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const i = (y * W + x) * 4;
      data[i] = (x * 6) & 255;
      data[i + 1] = (y * 8) & 255;
      data[i + 2] = (x * y) & 255;
      data[i + 3] = alpha === "opaque" ? 255 : Math.min(255, x * 9);
    }
    return new ImageData(data, W, H);
  };
  const scene = (kind, options) => {
    const canvas = document.createElement("canvas");
    canvas.width = W;
    canvas.height = H;
    canvas.getContext("2d", options).putImageData(pixels(kind), 0, 0);
    return canvas;
  };
  const hex = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
  const read = (source) => {
    const canvas = document.createElement("canvas");
    canvas.width = source.width;
    canvas.height = source.height;
    const context = canvas.getContext("2d");
    context.drawImage(source, 0, 0);
    return {width: source.width, height: source.height,
            rgba: hex(context.getImageData(0, 0, source.width, source.height).data)};
  };
  const attempt = async (make) => {
    try { return await make(); } catch (error) { return {throws: error.name}; }
  };

  const types = [
    ["image/png"], ["image/png", 0.5], ["IMAGE/PNG"], ["IMAGE/JPEG", 0.5], ["image/jpg"],
    [""], ["image/bmp"], ["image/gif"], ["image/jpeg;q=1"], [" image/jpeg"], ["image/avif"],
    ["image/jpeg"], ["image/jpeg", 0], ["image/jpeg", 0.004], ["image/jpeg", 0.005],
    ["image/jpeg", 0.1], ["image/jpeg", 0.5], ["image/jpeg", 0.745], ["image/jpeg", 0.9],
    ["image/jpeg", 0.92], ["image/jpeg", 0.99], ["image/jpeg", 0.995], ["image/jpeg", 1],
    ["image/jpeg", 1.5], ["image/jpeg", -1], ["image/jpeg", NaN], ["image/jpeg", "0.5"],
    ["image/webp"], ["image/webp", 0], ["image/webp", 0.5], ["image/webp", 0.8],
    ["image/webp", 0.99], ["image/webp", 1], ["image/webp", 2],
  ];
  const urls = [];
  for (const kind of ["opaque", "alpha", "alpha-false"]) {
    const canvas = scene(kind === "alpha-false" ? "alpha" : kind,
                         kind === "alpha-false" ? {alpha: false} : undefined);
    for (const [type, quality] of types) {
      const url = quality === undefined ? canvas.toDataURL(type) : canvas.toDataURL(type, quality);
      const blob = await new Promise((resolve) => quality === undefined
        ? canvas.toBlob(resolve, type) : canvas.toBlob(resolve, type, quality));
      const png = url.startsWith("data:image/png");
      const bytes = new Uint8Array(await blob.arrayBuffer());
      const text = atob(url.slice(url.indexOf(",") + 1));
      const blobIsUrl = text.length === bytes.length &&
        bytes.every((b, i) => b === text.charCodeAt(i));
      const entry = {scene: kind, type, quality: typeof quality === "number" && isNaN(quality) ? "NaN" : quality,
                     url: png ? url.slice(0, url.indexOf(",")) : url,
                     blobType: blob.type, blobIsUrl};
      if (!blobIsUrl) {
        // What each file decodes to, and the Blob's own bytes when it is not a PNG.
        entry.urlPixels = read(await createImageBitmap(
          new Blob([Uint8Array.from(text, (c) => c.charCodeAt(0))]))).rgba;
        entry.blobPixels = read(await createImageBitmap(blob)).rgba;
        if (!png) entry.blob = hex(bytes);
      }
      urls.push(entry);
    }
  }
  const empty = document.createElement("canvas");
  empty.width = 0;
  const blank = document.createElement("canvas");
  blank.width = 5;
  blank.height = 4;
  const edges = {
    zero: empty.toDataURL("image/jpeg"),
    zeroBlob: await new Promise((resolve) => empty.toBlob(resolve)),
    noContextJpeg: blank.toDataURL("image/jpeg"),
  };

  const source = scene("alpha");
  const opaque = scene("opaque");
  const crops = [[], [5, 4, 20, 10], [-5, -4, 20, 10], [30, 20, 20, 20], [25, 14, -20, -10],
                 [100, 100, 5, 5], [0, 0, 0, 5], [0, 0, 5, 0]];
  const bitmaps = [];
  for (const crop of crops) {
    bitmaps.push({source: "alpha", crop, options: {},
                  result: await attempt(async () => read(await createImageBitmap(source, ...crop)))});
  }
  const optionSets = [
    {imageOrientation: "flipY"}, {imageOrientation: "from-image"}, {imageOrientation: "none"},
    {imageOrientation: "sideways"},
    {resizeWidth: 20}, {resizeHeight: 45}, {resizeWidth: 13, resizeHeight: 50},
    {resizeWidth: 0}, {resizeHeight: 0},
    {premultiplyAlpha: "none"}, {premultiplyAlpha: "premultiply"},
    {resizeWidth: 17, imageOrientation: "flipY"},
  ];
  for (const quality of ["pixelated", "low", "medium", "high"]) {
    optionSets.push({resizeWidth: 80, resizeHeight: 60, resizeQuality: quality});
    optionSets.push({resizeWidth: 13, resizeHeight: 9, resizeQuality: quality});
    optionSets.push({resizeWidth: 55, resizeHeight: 20, resizeQuality: quality});
  }
  const file = await new Promise((resolve) => source.toBlob(resolve));
  const fileHex = hex(new Uint8Array(await file.arrayBuffer()));
  for (const crop of [[], [5, 4, 20, 10], [-5, -4, 20, 10], [0, 0, 0, 5]]) {
    bitmaps.push({source: "file", crop, options: {},
                  result: await attempt(async () => read(await createImageBitmap(file, ...crop)))});
  }
  for (const options of optionSets) {
    for (const [name, canvas] of [["alpha", source], ["opaque", opaque], ["file", file]]) {
      bitmaps.push({source: name, crop: [], options,
                    result: await attempt(async () => read(await createImageBitmap(canvas, options)))});
    }
    bitmaps.push({source: "imageData", crop: [], options,
                  result: await attempt(async () => read(await createImageBitmap(pixels("alpha"), options)))});
  }
  bitmaps.push({source: "alpha", crop: [-5, -4, 20, 10], options: {resizeWidth: 30, imageOrientation: "flipY"},
                result: await attempt(async () => read(await createImageBitmap(
                  source, -5, -4, 20, 10, {resizeWidth: 30, imageOrientation: "flipY"})))});
  const closed = await createImageBitmap(source);
  closed.close();
  const target = document.createElement("canvas").getContext("2d");
  const closing = {
    size: [closed.width, closed.height],
    draw: await attempt(() => target.drawImage(closed, 0, 0)),
    pattern: await attempt(() => target.createPattern(closed, "repeat")),
    again: await attempt(async () => read(await createImageBitmap(closed))),
    empty: await attempt(async () => read(await createImageBitmap(empty))),
  };

  const offscreen = new OffscreenCanvas(12, 8);
  const noContext = await attempt(() => read(new OffscreenCanvas(3, 3).transferToImageBitmap()));
  const context = offscreen.getContext("2d");
  context.fillStyle = "#26a";
  context.translate(2, 1);
  context.fillRect(0, 0, 6, 4);
  const bitmap = offscreen.transferToImageBitmap();
  const after = hex(context.getImageData(0, 0, 12, 8).data);
  context.fillRect(0, 0, 2, 2);
  const kept = hex(context.getImageData(0, 0, 12, 8).data);
  const blobs = [];
  for (const options of [undefined, {type: "image/jpeg"}, {type: "image/jpeg", quality: 0.5},
                         {type: "image/bmp"}, {type: "image/webp", quality: 0.5}]) {
    const blob = await offscreen.convertToBlob(options);
    blobs.push({options: options ?? null, type: blob.type, bytes: blob.type === "image/png" ? null
      : hex(new Uint8Array(await blob.arrayBuffer()))});
  }
  const resized = new OffscreenCanvas(4, 4);
  const resizedContext = resized.getContext("2d");
  resizedContext.fillStyle = "red";
  resizedContext.fillRect(0, 0, 4, 4);
  resized.width = 6;
  const zero = new OffscreenCanvas(0, 5);
  zero.getContext("2d");
  const offscreenResult = {
    noContext, bitmap: read(bitmap), afterTransfer: after, keptState: kept, blobs,
    resize: {size: [resized.width, resized.height], fillStyle: resizedContext.fillStyle,
             rgba: hex(resizedContext.getImageData(0, 0, 6, 4).data)},
    zeroBlob: await attempt(async () => (await zero.convertToBlob()).type),
    zeroTransfer: await attempt(() => read(zero.transferToImageBitmap())),
    noContextBlob: await attempt(async () => (await new OffscreenCanvas(3, 3).convertToBlob()).type),
    drawOffscreen: (() => {
      const canvas = document.createElement("canvas");
      canvas.width = 14;
      canvas.height = 10;
      const c = canvas.getContext("2d");
      c.drawImage(offscreen, 1, 1);
      return hex(c.getImageData(0, 0, 14, 10).data);
    })(),
  };

  const resetCanvas = document.createElement("canvas");
  resetCanvas.width = 8;
  resetCanvas.height = 6;
  const r = resetCanvas.getContext("2d");
  r.fillStyle = "#26a";
  r.strokeStyle = "red";
  r.lineWidth = 7;
  r.setLineDash([1, 2]);
  r.font = "20px serif";
  r.globalAlpha = 0.5;
  r.globalCompositeOperation = "xor";
  r.filter = "blur(1px)";
  r.letterSpacing = "3px";
  r.shadowBlur = 3;
  r.shadowColor = "blue";
  r.imageSmoothingEnabled = false;
  r.save();
  r.translate(2, 1);
  r.rect(0, 0, 5, 5);
  r.clip();
  r.fillRect(0, 0, 5, 5);
  r.reset();
  const t = r.getTransform();
  const reset = {
    fillStyle: r.fillStyle, strokeStyle: r.strokeStyle, lineWidth: r.lineWidth,
    lineDash: r.getLineDash(), font: r.font, globalAlpha: r.globalAlpha,
    globalCompositeOperation: r.globalCompositeOperation, filter: r.filter,
    letterSpacing: r.letterSpacing, shadowBlur: r.shadowBlur, shadowColor: r.shadowColor,
    imageSmoothingEnabled: r.imageSmoothingEnabled,
    transform: [t.a, t.b, t.c, t.d, t.e, t.f],
    pathIsEmpty: !r.isPointInPath(3, 3),
    rgba: hex(r.getImageData(0, 0, 8, 6).data),
  };
  r.fillRect(0, 0, 8, 6);
  reset.fillAfter = hex(r.getImageData(0, 0, 8, 6).data);
  const opaqueReset = document.createElement("canvas");
  opaqueReset.width = 2;
  opaqueReset.height = 1;
  const o = opaqueReset.getContext("2d", {alpha: false});
  o.fillStyle = "red";
  o.fillRect(0, 0, 2, 1);
  o.reset();
  reset.opaque = hex(o.getImageData(0, 0, 2, 1).data);

  // A drop-shadow without a colour uses `currentcolor`.
  const tainted = {};
  for (const [name, filter] of [["none", "none"], ["blur", "blur(1px)"],
                                ["color", "drop-shadow(2px 2px red)"],
                                ["currentcolor", "drop-shadow(2px 2px currentcolor)"],
                                ["no-color", "drop-shadow(2px 2px)"]]) {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 10;
    const c = canvas.getContext("2d");
    const readable = () => {
      try { c.getImageData(0, 0, 1, 1); return true; } catch (error) { return error.name; }
    };
    const steps = {};
    c.filter = filter;
    steps.set = readable();
    c.fillRect(2, 2, 4, 4);
    steps.drawn = readable();
    steps.url = await attempt(() => canvas.toDataURL().slice(0, 22));
    steps.blob = await attempt(() => new Promise((resolve) => canvas.toBlob((b) => resolve(b && b.type))));
    c.filter = "none";
    steps.filterNone = readable();
    c.reset();
    steps.reset = readable();
    canvas.width = 10;
    steps.resized = readable();
    tainted[name] = steps;
  }

  const broken = await attempt(async () => read(await createImageBitmap(new Blob([new Uint8Array([1, 2, 3])]))));
  return JSON.stringify({tainted, urls, edges, bitmaps, file: fileHex, broken, closing,
                         offscreen: offscreenResult, reset});
})()
"""


def load_module(path: Path, name: str):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--platform", required=True, choices=["linux", "windows"])
    parser.add_argument("--check", action="store_true", help="fail unless a recapture matches")
    parser.add_argument("--output", type=Path, help="write here instead of the fixture")
    args = parser.parse_args()
    accountability = load_module(
        ROOT / "tools/accountability/run_all_pixel_comparisons.py", "run_all_pixel_comparisons"
    )
    traces = load_module(ROOT / "tools/canvas/capture_canvas_traces.py", "capture_canvas_traces")
    with tempfile.TemporaryDirectory(
        prefix="div-canvas-export-", ignore_cleanup_errors=True
    ) as profile:
        process, client = traces.start_chrome(
            accountability, str(args.chrome), profile, args.platform
        )
        try:
            version = traces.version(client)
            results = []
            for _ in range(2):
                reply = client.command(
                    "Runtime.evaluate",
                    {"expression": EXPORT_JS, "returnByValue": True, "awaitPromise": True},
                )
                if "exceptionDetails" in reply:
                    raise SystemExit(json.dumps(reply["exceptionDetails"])[:2000])
                results.append(json.loads(reply["result"]["value"]))
        finally:
            accountability._close_chromium_client(client)
            accountability._stop_chromium_process(process)
    if version != traces.CHROMIUM_VERSION:
        raise SystemExit(f"expected Chromium {traces.CHROMIUM_VERSION}, found {version!r}")
    if results[0] != results[1]:
        raise SystemExit("two evaluations disagree")
    inputs = {
        "chrome_sha256": hashlib.sha256(args.chrome.read_bytes()).hexdigest(),
        "script_sha256": hashlib.sha256(EXPORT_JS.encode("utf-8")).hexdigest(),
    }
    oracle = {"chromium": version, "platform": args.platform, "inputs": inputs, **results[0]}
    target = args.output or EVIDENCE / f"chromium-{args.platform}.json"
    if args.check:
        if json.loads(target.read_text(encoding="utf-8")) != oracle:
            raise SystemExit("recapture differs from the committed oracle")
        print("recapture matches the committed oracle")
        return 0
    target.write_text(
        json.dumps(oracle, indent=1, sort_keys=True) + "\n", encoding="utf-8", newline="\n"
    )
    print(f"wrote {target}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
