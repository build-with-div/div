#!/usr/bin/env python3
"""Capture pinned Chromium 147's `drawFocusIfNeeded` as an oracle.

Each case builds a 60x40 `<canvas>` holding a `<button>` as fallback content,
runs a few context calls, and reads the bitmap with `getImageData`. It also
records whether the call drew and which element had focus. The `tab-key`
case focuses the button with a real Tab key (CDP `Input.dispatchKeyEvent`), so
it matches `:focus-visible`; the others focus by script.

Writes, for the given platform, under tests/fidelity/fixtures/canvas-focus-ring-v1:

- `chromium-<platform>.json`: per case, `focused` (the active element's id),
  `focusVisible`, the bitmap's sha256 and its count of painted pixels;
- `chromium-<platform>/<case>.png`: the bitmap as an 8-bit RGBA PNG (the
  exact `getImageData` bytes).

Two captures in fresh pages must agree before one is kept.
`crates/divui/tests/canvas_fallback.rs` runs the same cases in Div.

    python tools/canvas/capture_focus_ring.py --platform windows --chrome <chrome.exe>
    python3 tools/canvas/capture_focus_ring.py --platform linux --chrome <chrome>

Original work.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/canvas-focus-ring-v1"
WIDTH, HEIGHT = 60, 40


def _traces_module():
    path = ROOT / "tools/canvas/capture_canvas_traces.py"
    spec = importlib.util.spec_from_file_location("div_canvas_traces", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


# Each case's body, run with `ctx` (the context), `c` (the canvas), `b` (the
# button inside it) and `o` (a button outside it). The page keeps them as
# window globals, so the Tab case can draw after its key press.
CASES = {
    "focused": "b.focus(); rect(); ctx.drawFocusIfNeeded(b);",
    "unfocused": "rect(); ctx.drawFocusIfNeeded(b);",
    "outside": "o.focus(); rect(); ctx.drawFocusIfNeeded(o);",
    "canvas-self": "c.tabIndex = 0; c.focus(); rect(); ctx.drawFocusIfNeeded(c);",
    "path2d": "b.focus(); const p = new Path2D(); p.arc(30, 20, 12, 0, 2 * Math.PI); ctx.drawFocusIfNeeded(p, b);",
    "path2d-unfocused": "const p = new Path2D(); p.rect(10, 10, 30, 20); ctx.drawFocusIfNeeded(p, b);",
    "state": ("b.focus(); ctx.strokeStyle = 'red'; ctx.lineWidth = 6; ctx.globalAlpha = 0.5; "
              "ctx.shadowColor = 'blue'; ctx.shadowBlur = 3; ctx.shadowOffsetX = 4; "
              "ctx.globalCompositeOperation = 'xor'; ctx.setLineDash([2, 2]); "
              "ctx.lineJoin = 'miter'; ctx.lineCap = 'square'; ctx.filter = 'blur(2px)'; "
              "rect(); ctx.drawFocusIfNeeded(b);"),
    "transform": ("b.focus(); ctx.translate(30, 20); ctx.rotate(0.3); ctx.scale(1.5, 0.8); "
                  "ctx.beginPath(); ctx.rect(-10, -8, 20, 16); ctx.drawFocusIfNeeded(b);"),
    "scaled": "b.focus(); ctx.scale(2, 2); ctx.beginPath(); ctx.rect(5, 5, 15, 10); ctx.drawFocusIfNeeded(b);",
    "singular": "b.focus(); ctx.scale(0, 1); rect(); ctx.drawFocusIfNeeded(b);",
    "clip": "b.focus(); ctx.beginPath(); ctx.rect(0, 0, 25, 40); ctx.clip(); rect(); ctx.drawFocusIfNeeded(b);",
    "over": "b.focus(); ctx.fillStyle = '#4a8'; ctx.fillRect(0, 0, 60, 40); rect(); ctx.drawFocusIfNeeded(b);",
    "path-kept": ("b.focus(); rect(); ctx.drawFocusIfNeeded(b); ctx.lineTo(55, 35); "
                  "ctx.strokeStyle = 'black'; ctx.lineWidth = 1; ctx.stroke();"),
    "empty-path": "b.focus(); ctx.beginPath(); ctx.drawFocusIfNeeded(b);",
    "open-path": "b.focus(); ctx.beginPath(); ctx.moveTo(10, 10); ctx.lineTo(50, 30); ctx.drawFocusIfNeeded(b);",
    "curve": ("b.focus(); ctx.beginPath(); ctx.moveTo(8, 32); ctx.bezierCurveTo(10, 2, 50, 2, 52, 32); "
              "ctx.closePath(); ctx.drawFocusIfNeeded(b);"),
    "tabindex-div": ("const d = document.createElement('div'); d.id = 'd'; d.tabIndex = -1; c.appendChild(d); "
                     "d.focus(); rect(); ctx.drawFocusIfNeeded(d);"),
    "nested": ("const d = document.createElement('div'); const i = document.createElement('input'); "
               "i.id = 'i'; d.appendChild(i); c.appendChild(d); i.focus(); rect(); ctx.drawFocusIfNeeded(i);"),
    "twice": "b.focus(); rect(); ctx.drawFocusIfNeeded(b); ctx.drawFocusIfNeeded(b);",
    "dark": "c.style.colorScheme = 'dark'; b.focus(); rect(); ctx.drawFocusIfNeeded(b);",
}

SETUP = """
document.body.replaceChildren();
window.c = document.createElement('canvas'); c.id = 'c'; c.width = %d; c.height = %d;
window.b = document.createElement('button'); b.id = 'b'; b.textContent = 'Play'; c.appendChild(b);
window.o = document.createElement('button'); o.id = 'o'; o.textContent = 'Out';
document.body.append(c, o);
window.ctx = c.getContext('2d');
window.rect = () => { ctx.beginPath(); ctx.rect(10, 10, 30, 20); };
""" % (WIDTH, HEIGHT)

READ = """
(() => {
  const d = ctx.getImageData(0, 0, %d, %d).data;
  let s = ''; for (const v of d) s += String.fromCharCode(v);
  const a = document.activeElement;
  return JSON.stringify({rgba: btoa(s), focused: a && a !== document.body ? a.id : null,
                         focusVisible: !!document.querySelector(':focus-visible')});
})()
""" % (WIDTH, HEIGHT)


def evaluate(client, expression):
    result = client.command("Runtime.evaluate", {"expression": expression, "returnByValue": True})
    if "exceptionDetails" in result:
        raise SystemExit(json.dumps(result["exceptionDetails"])[:2000])
    return result["result"].get("value")


def run_case(client, name, body):
    client.command("Page.navigate", {"url": "data:text/html,<!doctype html><body></body>"})
    for _ in range(200):
        if evaluate(client, "document.readyState") == "complete":
            break
        time.sleep(0.02)
    evaluate(client, SETUP + "0")
    if name == "tab-key":
        for kind in ("rawKeyDown", "keyUp"):
            client.command("Input.dispatchKeyEvent", {
                "type": kind, "key": "Tab", "code": "Tab", "windowsVirtualKeyCode": 9})
    evaluate(client, "(() => {" + body + "})(); 0")
    return json.loads(evaluate(client, READ))


def capture(client):
    cases = dict(CASES)
    cases["tab-key"] = "rect(); ctx.drawFocusIfNeeded(b);"
    return {name: run_case(client, name, body) for name, body in cases.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--chrome", required=True)
    parser.add_argument("--platform", required=True, choices=["linux", "windows"])
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    traces = _traces_module()
    acc = traces._accountability()
    with tempfile.TemporaryDirectory(prefix="div-focus-ring-", ignore_cleanup_errors=True) as profile:
        process, client = traces.start_chrome(acc, args.chrome, profile, args.platform)
        try:
            version = traces.version(client)
            if version != traces.CHROMIUM_VERSION:
                sys.exit(f"expected Chromium {traces.CHROMIUM_VERSION}, got {version}")
            first = capture(client)
            second = capture(client)
        finally:
            acc._close_chromium_client(client)
            acc._stop_chromium_process(process)
    if first != second:
        sys.exit(f"two captures differ: {[k for k in first if first[k] != second[k]]}")
    out_dir = args.output / f"chromium-{args.platform}"
    out_dir.mkdir(parents=True, exist_ok=True)
    oracle = {
        "chromium": version,
        "chromeSha256": hashlib.sha256(Path(args.chrome).read_bytes()).hexdigest(),
        "platform": args.platform,
        "width": WIDTH,
        "height": HEIGHT,
        "cases": {},
    }
    for name, result in first.items():
        rgba = base64.b64decode(result["rgba"])
        painted = sum(1 for i in range(3, len(rgba), 4) if rgba[i])
        oracle["cases"][name] = {
            "focused": result["focused"],
            "focusVisible": result["focusVisible"],
            "sha256": hashlib.sha256(rgba).hexdigest(),
            "painted": painted,
        }
        (out_dir / f"{name}.png").write_bytes(traces.png_rgba(WIDTH, HEIGHT, rgba))
        print(f"{name}: focused {result['focused']}, painted {painted}")
    target = args.output / f"chromium-{args.platform}.json"
    target.write_text(json.dumps(oracle, indent=1, sort_keys=True) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {target}")


if __name__ == "__main__":
    main()
