"""Record two behaviours that pinned Chromium 147 has behind a runtime feature.

The question is what a browser does that was started without any flag. Each page
runs in such a browser, and in one that was started with the feature switched
off, which shows whether the recording can tell the two apart.

`ranges`: whether `scroll` is a range name of a progress timeline (Scroll-driven
Animations 1), next to the names the specification has, for
`animation-range-start`, `animation-range`, and `element.animate()`.

`arcs`: what a canvas shows for paths whose only segment is one `arc()`, and for
the same arcs in a path that has more. Each case is a list of calls on a new
160x120 canvas; the record is the 64-bit FNV-1a hash of its `getImageData()`
bytes.

The test `crates/divui/tests/default_features_oracle.rs` reads the JSON. Windows
only: only that launcher passes flags.
"""

from __future__ import annotations

import argparse
import json
import math

import recorded_pages

RANGE_FEATURE = "ScrollTimelineNamedRangeScroll"
ARC_FEATURE = "CanvasUsesArcPaintOp"
RANGES = ["cover", "contain", "entry", "entry-crossing", "exit", "exit-crossing", "scroll",
          "normal", "nonsense"]

RANGES_SCRIPT = """
JSON.stringify(NAMES.map(name => {
  const element = document.getElementById('target');
  const style = element.style;
  const read = (property, value) => {
    style.cssText = '';
    style.setProperty(property, value);
    return style.getPropertyValue(property) === ''
      ? null : getComputedStyle(element).getPropertyValue(property);
  };
  let animate;
  const timeline = new ViewTimeline({subject: element});
  try {
    const animation = element.animate({opacity: [0, 1]}, {timeline, rangeStart: `${name} 10%`});
    const start = animation.rangeStart;
    animate = typeof start === 'string' ? start : `${start.rangeName} ${start.offset}`;
    animation.cancel();
  } catch (error) { animate = error.name; }
  return [name, read('animation-range-start', name), read('animation-range-start', `${name} 10%`),
          read('animation-range', `${name} 10% ${name} 90%`), animate];
}))
"""

TURN = 2 * math.pi


def arc_cases() -> dict[str, list]:
    arcs = {
        "quarter": [80.3, 60.6, 40.2, 0.3, 1.9, False],
        "back": [80.3, 60.6, 40.2, 0.3, 1.9, True],
        "wide": [80, 60, 50, 0.1, 5.9, False],
        "turn": [80, 60, 50, 0, TURN, False],
        "turn-from-1": [80, 60, 50, 1, 1 + TURN, False],
        "over-a-turn": [80, 60, 50, 1, 9, False],
        "small": [20.25, 20.75, 1.5, 0, 4, False],
        "under-1px": [20.25, 20.75, 0.75, 0, 4, False],
        "big": [80, 400, 350, 4, 5.5, False],
    }
    styles = {
        "fill": ([], ["fill"]),
        "stroke": ([["lineWidth", 1]], ["stroke"]),
        "stroke-wide": ([["lineWidth", 11.5], ["lineCap", "round"]], ["stroke"]),
        "stroke-dashed": ([["lineWidth", 3], ["dash", [7, 4.5]]], ["stroke"]),
        "stroke-scaled": ([["transform", [1.5, 0.2, -0.1, 0.8, -30, 5]], ["lineWidth", 5]],
                          ["stroke"]),
    }
    result = {}
    for arc_name, arc in arcs.items():
        for style_name, (setup, draw) in styles.items():
            for form in ("alone", "closed", "after-move"):
                calls = [*setup, ["beginPath"]]
                if form == "after-move":
                    # The same outline: the arc's own first point.
                    calls.append(["moveTo", arc[0] + arc[2] * math.cos(arc[3]),
                                  arc[1] + arc[2] * math.sin(arc[3])])
                calls.append(["arc", *arc])
                if form == "closed":
                    calls.append(["closePath"])
                calls.extend([call] for call in draw)
                result[f"{arc_name}/{style_name}/{form}"] = calls
    return result


ARCS_SCRIPT = """
(() => {
  const results = [];
  for (const calls of CASES) {
    const canvas = document.createElement('canvas');
    canvas.width = 160;
    canvas.height = 120;
    const context = canvas.getContext('2d');
    context.fillStyle = '#336699';
    context.strokeStyle = '#336699';
    for (const [name, ...args] of calls) {
      if (name === 'lineWidth' || name === 'lineCap') context[name] = args[0];
      else if (name === 'dash') context.setLineDash(args[0]);
      else if (name === 'transform') context.setTransform(...args[0]);
      else context[name](...args);
    }
    const data = context.getImageData(0, 0, 160, 120).data;
    let hash = 0xcbf29ce484222325n;
    for (const byte of data) {
      hash = BigInt.asUintN(64, (hash ^ BigInt(byte)) * 0x100000001b3n);
    }
    const drawn = data.some(byte => byte !== 0);
    results.push(drawn ? hash.toString(16).padStart(16, '0') : 'nothing');
  }
  return JSON.stringify(results);
})()
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=recorded_pages.Path)
    parser.add_argument("--output", type=recorded_pages.Path)
    args = parser.parse_args()
    args.platform = "windows"
    page = '<!DOCTYPE html><html><body><div id="target"></div></body></html>'

    script = RANGES_SCRIPT.replace("NAMES", json.dumps(RANGES))
    ranges = recorded_pages.run(args, page, script)
    ranges_off = recorded_pages.run(args, page, script,
                                    (f"--disable-blink-features={RANGE_FEATURE}",))
    cases = arc_cases()
    script = ARCS_SCRIPT.replace("CASES", json.dumps(list(cases.values())))
    arcs = recorded_pages.run(args, page, script)
    without = recorded_pages.run(args, page, script,
                                 (f"--disable-blink-features={ARC_FEATURE}",))
    header = {
        "ranges": {
            "record": "name, computed animation-range-start for `name` and `name 10%`, computed "
                      "animation-range for `name 10% name 90%`, and element.animate()'s "
                      "rangeStart for `name 10%`; null: refused",
            "default": ranges,
            "feature": RANGE_FEATURE,
            "different without it": [off for off, default in zip(ranges_off, ranges, strict=True)
                                     if off != default],
        },
        "arcs": {
            "record": "name, calls, FNV-1a hash of getImageData() by default, and where it "
                      "differs the one without the feature",
            "feature": ARC_FEATURE,
        },
    }
    rows = [[name, calls, default] + ([off] if off != default else [])
            for (name, calls), default, off in zip(cases.items(), arcs, without, strict=True)]
    recorded_pages.write(args, "default-features-v1", header, "arc cases", rows)
    print(f"{sum(len(row) == 4 for row in rows)} arc cases depend on the feature")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
