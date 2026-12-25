"""Record how pinned Chromium 147 runs CSS transitions and CSS animations.

`tests/fidelity/fixtures/css-animations-v1/` holds the cases: `<case>.css` is
the style sheet, and `cases.json` the elements as `[id, parent]`, the
properties to probe and steps on a case clock in milliseconds. A step sets classes or reads the computed values
of every element with an `id`. The page's effects never run by themselves:
each is paused when it appears, and before a step its `currentTime` is set
to the case clock less the time it appeared at, or it is finished when that
is past its end. `EVENTS` are played in real time instead, and record each
event with its `elapsedTime`, apart from cancel events, whose time depends
on the frames.

The capture needs no input. Run it in a network namespace whose only
interface is loopback, which CDP needs: `unshare --user --map-root-user
--net`, then bring `lo` up. It runs twice, and both runs must match. The test
`crates/divui/tests/css_animations_oracle.rs` reads the JSON.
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

FIXTURE = ROOT / "tests/fidelity/fixtures/css-animations-v1"

EVENTS = {
    "transition": {
        "css": "#t{width:0;height:0;padding:0;transition:width 200ms linear 50ms,"
        "height 100ms linear -20ms,padding 100ms linear} "
        "#t.on{width:10px;height:10px;padding:5px}",
        "html": '<div id="t"></div>',
        "steps": [["class", "t", "on"], ["wait", 500]],
    },
    "transition-corner": {
        "css": "#t{border-radius:0;transition:border-radius 100ms linear} #t.on{border-radius:9px}",
        "html": '<div id="t"></div>',
        "steps": [["class", "t", "on"], ["wait", 300]],
    },
    "transition-cancel": {
        "css": "#t{width:0;transition:width 400ms linear} #t.on{width:10px} #t.off{display:none}",
        "html": '<div id="t"></div>',
        "steps": [["class", "t", "on"], ["wait", 100], ["class", "t", "on off"], ["wait", 100]],
    },
    "transition-retarget": {
        "css": "#t{width:0;transition:width 200ms linear} #t.a{width:100px} #t.b{width:300px}",
        "html": '<div id="t"></div>',
        "steps": [["class", "t", "a"], ["wait", 100], ["class", "t", "b"], ["wait", 400]],
    },
    "animation": {
        "css": "@keyframes a{to{width:9px}} #t.on{animation:a 200ms linear -50ms 3 alternate}",
        "html": '<div id="t"></div>',
        "steps": [["class", "t", "on"], ["wait", 800]],
    },
    "animation-cancel": {
        "css": "@keyframes a{to{width:9px}} @keyframes empty{} "
        "#t.on{animation:a 1s linear,empty 100ms}",
        "html": '<div id="t"></div>',
        "steps": [["class", "t", "on"], ["wait", 300], ["class", "t", ""], ["wait", 100]],
    },
}

# Whether each `property: value` is valid (`CSS.supports`).
SYNTAX = [
    ["transition", "color .2s ease-in 50ms, --x 1s allow-discrete"],
    ["transition", "none, color 1s"],
    ["transition", "none"],
    ["transition", "1s 2s 3s"],
    ["transition", "-1s"],
    ["transition", "color 1s, inherit 1s"],
    ["transition", "all 0"],
    ["transition", "normal 1s"],
    ["transition-property", "color, all"],
    ["transition-property", "color, none"],
    ["transition-duration", "-1s"],
    ["transition-delay", "-1s"],
    ["animation", "3s none backwards"],
    ["animation", "none none 1s"],
    ["animation", "running paused 1s"],
    ["animation", "'a b' 1s 2 alternate-reverse both paused"],
    ["animation", "ease ease-in 1s"],
    ["animation", "1s infinite infinite"],
    ["animation", "-1"],
    ["animation-iteration-count", "1.5, infinite"],
    ["animation-iteration-count", "-1"],
    ["animation-duration", "auto"],
    ["animation-duration", "1s, auto"],
    ["animation", "auto 1s x"],
    ["animation", "1s add x"],
    ["animation-name", "none, a, 'none'"],
    ["animation-name", "default"],
    ["transition-timing-function", "linear(0.5)"],
    ["transition-timing-function", "linear(0, 1 50% 20%, 1)"],
    ["transition-timing-function", "linear(0 10%, 1)"],
    ["transition-timing-function", "steps(1, jump-none)"],
    ["transition-timing-function", "steps(0)"],
    ["transition-timing-function", "cubic-bezier(2,0,0,1)"],
    ["transition-timing-function", "linear()"],
    ["transition-timing-function", "linear(20% 0, 1)"],
    ["transition-timing-function", "linear(0% 0 10%, 1)"],
    ["transition-duration", "1S"],
    ["transition-duration", "1e3ms"],
    ["transition", "COLOR 1S EASE"],
]

RUN = """
(async () => {
  const test = @CASE@;
  const created = new Map();
  const done = new Set();
  const frames = async () => {
    for (let i = 0; i < 3; i++) await new Promise(r => requestAnimationFrame(r));
  };
  const adopt = now => {
    document.body.getBoundingClientRect();
    for (const animation of document.getAnimations()) {
      if (created.has(animation)) continue;
      animation.pause();
      animation.currentTime = 0;
      created.set(animation, now);
    }
  };
  adopt(0);
  await frames();
  const out = [];
  for (const step of test.steps) {
    for (const animation of document.getAnimations()) {
      if (!created.has(animation) || done.has(animation)) continue;
      const time = step.at - created.get(animation);
      if (time >= animation.effect.getComputedTiming().endTime) {
        animation.finish();
        done.add(animation);
      } else {
        animation.currentTime = time;
      }
    }
    await frames();
    adopt(step.at);
    for (const [id, name] of Object.entries(step.class || {})) {
      document.getElementById(id).className = name;
    }
    adopt(step.at);
    if (step.read) {
      const values = {};
      for (const element of document.querySelectorAll('[id]')) {
        const style = getComputedStyle(element);
        values[element.id] = Object.fromEntries(
          test.probes.map(name => [name, style.getPropertyValue(name)]));
      }
      out.push({at: step.at, values});
    }
  }
  return out;
})()
"""

RUN_EVENTS = """
(async () => {
  const test = @CASE@;
  const events = [];
  const effects = ['run', 'start', 'end', 'cancel'].map(kind => 'transition' + kind)
    .concat(['start', 'iteration', 'end', 'cancel'].map(kind => 'animation' + kind));
  for (const type of effects) {
    document.addEventListener(type, event => events.push([
      event.type, event.target.id, event.propertyName || event.animationName,
      type.endsWith('cancel') ? null : event.elapsedTime, event.bubbles, event.cancelable,
    ]));
  }
  for (let i = 0; i < 3; i++) await new Promise(r => requestAnimationFrame(r));
  for (const [kind, ...step] of test.steps) {
    if (kind === 'class') document.getElementById(step[0]).className = step[1];
    else await new Promise(r => setTimeout(r, step[0]));
  }
  return events;
})()
"""


def body(nodes: list) -> str:
    def inside(parent) -> str:
        return "".join(
            f'<div id="{name}">{inside(name)}</div>' for name, above in nodes if above == parent
        )

    return inside(None)


def capture(chrome: Path, directory: Path, cases: dict) -> dict:
    out: dict = {"cases": {}, "events": {}}
    with offsets.LinuxChrome(chrome) as browser:
        valid = browser.evaluate(f"{json.dumps(SYNTAX)}.map(([p, v]) => CSS.supports(p, v))")
        out["syntax"] = {f"{p}: {v}": ok for (p, v), ok in zip(SYNTAX, valid, strict=True)}
        for group, tests, script in (("cases", cases, RUN), ("events", EVENTS, RUN_EVENTS)):
            for name, test in tests.items():
                page = directory / f"{name}.html"
                page.write_text(
                    f"<!DOCTYPE html><html><head><style>{test['css']}</style></head>"
                    f"<body>{test['html']}</body></html>",
                    encoding="utf-8",
                )
                browser.load(page)
                out[group][name] = browser.evaluate(
                    script.replace("@CASE@", json.dumps(test)), await_promise=True
                )
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE / "chromium-linux.json")
    args = parser.parse_args()
    cases = json.loads((FIXTURE / "cases.json").read_bytes())
    inputs = {"cases.json": hashlib.sha256((FIXTURE / "cases.json").read_bytes()).hexdigest()}
    for name, test in cases.items():
        sheet = (FIXTURE / f"{name}.css").read_bytes()
        inputs[f"{name}.css"] = hashlib.sha256(sheet).hexdigest()
        test["css"] = sheet.decode()
        test["html"] = body(test["nodes"])
    with tempfile.TemporaryDirectory(prefix="div-css-animations-") as directory:
        first = capture(args.chrome, Path(directory), cases)
        second = capture(args.chrome, Path(directory), cases)
    if first != second:
        for group in first:
            for name in first[group]:
                if first[group][name] != second[group][name]:
                    print(group, name, first[group][name], second[group][name], file=sys.stderr)
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "chrome_sha256": hashlib.sha256(args.chrome.read_bytes()).hexdigest(),
        "platform": "linux",
        "inputs": inputs,
        "event_cases": EVENTS,
        **first,
    }
    args.output.write_text(json.dumps(document, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(first['cases'])} cases, {len(first['events'])} event cases")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
