#!/usr/bin/env python3
"""Record what a move in the tree does to running transitions and animations.

An element `t` with a child that inherits its width is moved while a CSS
transition or animation of the width is halfway: with `appendChild` and
`insertBefore`, which remove it and insert it again, and with `moveBefore`,
inside its parent and into another one. The record has both widths before the
move, right after it and after the next frames, and the names of the events.
Effects are paused when they appear and never run by themselves.

The capture needs no input. Run it in a network namespace whose only interface
is loopback, which CDP needs: `unshare --user --map-root-user --net`, then
bring `lo` up. It runs twice, and both runs must match. The test
`crates/divui/tests/moved_effects_oracle.rs` reads the JSON. Chromium is the
oracle only: none of its source is read.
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

OUTPUT = ROOT / "tests/fidelity/fixtures/moved-effects-v1/chromium-linux.json"

SHEET = (
    "div{width:300px;height:5px} #t{width:10px} #i{width:inherit}"
    "@keyframes grow{from{width:50px}to{width:90px}}"
    "#t.transition{width:30px;transition:width 100ms linear}"
    "#t.animation{animation:grow 100ms linear}"
)
MARKUP = '<div id="a"><div id="t"><div id="i"></div></div><div id="last"></div></div><div id="b"></div>'
EFFECTS = ["transition", "animation"]
MOVES = {
    "appendChild": ["appendChild", "a"],
    "insertBefore": ["insertBefore", "a"],
    "moveBefore": ["moveBefore", "a"],
    "appendChild-elsewhere": ["appendChild", "b"],
    "insertBefore-elsewhere": ["insertBefore", "b"],
    "moveBefore-elsewhere": ["moveBefore", "b"],
}

RUN = """
(async () => {
  const [effect, method, parent] = @CASE@;
  const get = (id) => document.getElementById(id);
  const events = [];
  for (const kind of ['transition', 'animation']) {
    for (const type of ['run', 'start', 'end', 'cancel']) {
      document.addEventListener(kind + type, ({type}) => events.push(type));
    }
  }
  const frames = async () => {
    for (let i = 0; i < 3; i++) await new Promise((done) => requestAnimationFrame(done));
  };
  const widths = () => ['t', 'i'].map((id) => get(id).getBoundingClientRect().width);
  const known = new Set();
  const pause = (time) => {
    for (const animation of document.getAnimations()) {
      if (known.has(animation)) continue;
      known.add(animation);
      animation.pause();
      animation.currentTime = time;
    }
  };
  await frames();
  get('t').className = effect;
  widths();
  pause(50);
  await frames();
  const before = widths();
  const target = get(parent);
  if (method === 'appendChild') target.appendChild(get('t'));
  else target[method](get('t'), null);
  widths();
  pause(0);
  const after = widths();
  await frames();
  return {before, after, later: widths(), running: document.getAnimations().length, events};
})()
"""


def capture(chrome: Path, page: Path) -> dict:
    out: dict = {}
    with offsets.LinuxChrome(chrome) as browser:
        for effect in EFFECTS:
            for name, move in MOVES.items():
                browser.load(page)
                case = json.dumps([effect, *move])
                script = RUN.replace("@CASE@", case)
                out[f"{effect}-{name}"] = {
                    "effect": effect,
                    "method": move[0],
                    "parent": move[1],
                    **browser.evaluate(script, await_promise=True),
                }
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-moved-effects-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(
            f"<!DOCTYPE html><html><head><style>{SHEET}</style></head><body>{MARKUP}</body></html>",
            encoding="utf-8",
        )
        first = capture(args.chrome, page)
        second = capture(args.chrome, page)
    if first != second:
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "chrome_sha256": hashlib.sha256(args.chrome.read_bytes()).hexdigest(),
        "platform": "linux",
        "sheet": SHEET,
        "results": first,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(first)} cases")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
