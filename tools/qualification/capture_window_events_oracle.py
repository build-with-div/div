#!/usr/bin/env python3
"""Record when pinned Chromium 147 tells a page about its window, for
`crates/divui/tests/window_events_oracle.rs`.

- `resize`: how often it fires, on what, with which size, and in which order
  with `scroll`, media query changes, animation frame callbacks and resize
  observers. The sequences resize a frame from script, so that a page can
  change its size twice, or there and back, between two frames.
- `viewport`: the same for the page itself, when its size or only its device
  scale factor changes over CDP.
- `visibility`: `visibilitychange` when the browser window is minimized and
  shown again.
- `edit_keys`: what Ctrl+Insert, Shift+Insert and Shift+Delete do in a field.

    python3 tools/qualification/capture_window_events_oracle.py \\
        --chrome out/chrome-linux64/chrome

Everything is captured twice and must repeat.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

OUTPUT = ROOT / "tests/fidelity/fixtures/window-events-v1/chromium-linux.json"

PAGE = """<!DOCTYPE html><html><body style="margin:0">
<iframe id="frame" style="border:0;display:block;width:200px;height:100px"></iframe>
<input id="field" value="one two">
<script>
const settle = () => new Promise(done => requestAnimationFrame(() =>
    requestAnimationFrame(() => setTimeout(done, 0))));
const describe = (event, target) => ({
  type: event.type, interface: event.constructor.name, target, bubbles: event.bubbles,
  cancelable: event.cancelable});

async function resized(steps) {
  const frame = document.getElementById('frame');
  frame.style.width = '200px';
  frame.style.height = '100px';
  frame.srcdoc = '<!DOCTYPE html><body style="margin:0;height:900px">';
  await new Promise(done => frame.onload = done);
  await settle();
  const view = frame.contentWindow, log = [];
  const size = () => [view.innerWidth, view.innerHeight];
  view.addEventListener('resize', event =>
      log.push(['resize', ...size(), event.target === view, event.eventPhase]));
  view.document.addEventListener('resize', () => log.push(['resize on the document']), true);
  view.document.addEventListener('scroll', () => log.push(['scroll']));
  view.matchMedia('(min-width: 250px)').addEventListener('change',
      event => log.push(['query', event.matches]));
  let first = true;
  new view.ResizeObserver(() => first ? first = false : log.push(['observer']))
      .observe(view.document.body);
  await settle();
  log.length = 0;
  for (const [width, height, scroll] of steps) {
    frame.style.width = width + 'px';
    frame.style.height = height + 'px';
    if (scroll) view.document.documentElement.scrollTop = scroll;
    log.push(['read', ...size()]);
  }
  view.requestAnimationFrame(() => log.push(['frame']));
  await settle();
  await settle();
  return log;
}

const page = [];
addEventListener('resize', event => page.push(
    {...describe(event, event.target === window ? 'window' : 'other'),
     size: [innerWidth, innerHeight], scale: devicePixelRatio}));
document.addEventListener('visibilitychange', event => page.push(
    {...describe(event, event.target === document ? 'document' : 'other'),
     state: document.visibilityState, hidden: document.hidden}));
for (const type of ['copy', 'cut', 'paste', 'beforeinput', 'input'])
  addEventListener(type, event => page.push(
      [type, event.inputType ?? null, document.getElementById('field').value]), true);
const take = () => page.splice(0);
</script></body></html>
"""

# (width, height, scroll offset) set before the next frame, in order.
RESIZES = {
    "once": [(300, 100, 0)],
    "height_only": [(200, 150, 0)],
    "same_size": [(200, 100, 0)],
    "twice_before_a_frame": [(300, 100, 0), (320, 140, 0)],
    "there_and_back": [(300, 100, 0), (200, 100, 0)],
    "with_scroll": [(300, 100, 40)],
}
# Key, key code, DevTools modifiers, and the selection before the key.
KEYS = {
    "ctrl_insert": ("Insert", 45, 2),
    "shift_delete": ("Delete", 46, 8),
    "shift_insert": ("Insert", 45, 8),
    "ctrl_shift_insert": ("Insert", 45, 10),
    "alt_insert": ("Insert", 45, 1),
    "insert": ("Insert", 45, 0),
    "ctrl_insert_caret": ("Insert", 45, 2, 2),
    "shift_delete_caret": ("Delete", 46, 8, 2),
}


def capture(chrome: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="div-window-events-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(PAGE, encoding="utf-8")
        with offsets.LinuxChrome(chrome) as browser:
            browser.load(page)

            def run(expression):
                return browser.evaluate(expression, await_promise=True)

            def settle():
                return run("settle().then(settle).then(take)")

            resize = {name: run(f"resized({json.dumps(steps)})")
                      for name, steps in RESIZES.items()}
            settle()
            command = browser.client.command
            viewport = {}
            for name, width, height, scale in (
                    ("size", 640, 480, 1), ("scale_only", 640, 480, 2),
                    ("size_and_scale", 500, 400, 1), ("same", 500, 400, 1)):
                command("Emulation.setDeviceMetricsOverride", {
                    "width": width, "height": height, "deviceScaleFactor": scale,
                    "mobile": False})
                viewport[name] = {"set": [width, height, scale], "events": settle()}
            window = command("Browser.getWindowForTarget")["windowId"]
            visibility = []
            for state in ("minimized", "normal"):
                command("Browser.setWindowBounds", {
                    "windowId": window, "bounds": {"windowState": state}})
                # A hidden page runs no frames, so wait with a timer.
                visibility.append({"window": state, "events": run(
                    "new Promise(done => setTimeout(done, 300)).then(take)")})
            edit = {}
            run("(document.getElementById('field').focus(), settle())")
            for name, (key, code, modifiers, *caret) in KEYS.items():
                start, end = (caret * 2) if caret else (0, 3)
                run("(() => { const f = document.getElementById('field'); f.value = 'one two';"
                    f" f.focus(); f.setSelectionRange({start}, {end}); take(); }})()")
                for kind in ("rawKeyDown", "keyUp"):
                    command("Input.dispatchKeyEvent", {
                        "type": kind, "key": key, "code": key, "windowsVirtualKeyCode": code,
                        "nativeVirtualKeyCode": code, "modifiers": modifiers})
                events = run("new Promise(done => setTimeout(done, 100)).then(take)")
                edit[name] = {"events": events, "value": run(
                    "document.getElementById('field').value")}
    return {"resize": resize, "viewport": viewport, "visibility": visibility, "edit_keys": edit}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    arguments = parser.parse_args()
    chrome = arguments.chrome.resolve()
    first, second = capture(chrome), capture(chrome)
    if first != second:
        print("the two runs differ:")
        for part in first:
            if first[part] != second[part]:
                print(json.dumps(first[part]), json.dumps(second[part]), sep="\n")
        return 1
    document = {
        "schema": "window-events-v1",
        "chromium": "147.0.7727.50",
        "chrome_sha256": hashlib.sha256(chrome.read_bytes()).hexdigest(),
        "script_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        "platform": "linux",
        "resize_steps": RESIZES,
        "edit_key_input": {name: list(key) for name, key in KEYS.items()},
        **first,
    }
    arguments.output.parent.mkdir(parents=True, exist_ok=True)
    arguments.output.write_text(json.dumps(document, indent=1) + "\n", encoding="utf-8",
                                newline="\n")
    print(f"wrote {arguments.output}, two equal runs")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
