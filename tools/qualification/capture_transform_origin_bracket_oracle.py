#!/usr/bin/env python3
"""Capture pinned Chromium 147's transformed boxes for each transform-origin and transform list.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_transform_origin_bracket_oracle.py [--chrome PATH]

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 800x600
and 1x (`oracle_browsers.LinuxBrowser`), with no input and no text.

Each case is a 133x77 px box `#e` absolutely positioned at (150, 120)
inside a 500x400 px parent `#p` at (20, 30), with each `transform-origin` of
`ORIGINS`, each `transform` of `TRANSFORMS` (translation-only lists and
mixed lists), and the parent with and without `perspective: 500px`
(`PARENTS`). The record:

- `rect`: `#e.getBoundingClientRect()` minus `#p`'s border-box origin,
  [x, y, w, h];
- `computed_transform`, `computed_origin`: `getComputedStyle(#e).transform`
  and `.transformOrigin`;
- `typed`: `#e.computedStyleMap().get('transform')` turned into a matrix
  (`toMatrix()`): `is2D` and the 16 entries m11..m44, or null when
  `computedStyleMap` is missing or the value is not a `CSSTransformValue`
  (then `typed_kind` names the value's class); when `toMatrix()` throws,
  `typed_error` holds the exception's name and message;
- `parsed`: `new DOMMatrix(computed transform)`'s `is2D` and 16 entries,
  or null for `none`.

The capture runs twice and the two runs must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import oracle_browsers as ob  # noqa: E402

NAME = "transform-origin-bracket-v1"
WIDTH, HEIGHT = 800, 600
ORIGINS = ("10px 20px", "30% 70%", "10px 20px 15px", "50% 50%", "0 0")
TRANSFORMS = {
    "translation": ("none", "translate(10px, 5px)", "translate3d(1px, 2px, 3px) translateX(4px)",
                    "translateX(10.5px) translateY(-3.25px)", "translate(10%, 20%)",
                    "translateZ(20px)", "translate3d(0, 0, 0)"),
    "mixed": ("translate(10px) rotate(30deg)", "scale(2) translate(5px)", "rotate(45deg)",
              "matrix(1.1, 0.2, -0.3, 0.9, 7.5, -3.25)", "matrix(1, 0, 0, 1, 10, 5)",
              "scale(1)", "rotate(0deg) translate(10px, 5px)", "rotateY(30deg)",
              "translate(10px) scale(0.5, 1.5) skewX(10deg)",
              "matrix3d(1,0,0,0, 0,1,0,0, 0,0,1,0, 10,5,3,1)", "perspective(300px) rotateX(20deg)"),
}
PARENTS = {"flat": "", "perspective": "perspective:500px"}


def cases() -> list[dict]:
    out = []
    for parent, parent_style in PARENTS.items():
        for origin in ORIGINS:
            for kind, transforms in TRANSFORMS.items():
                for transform in transforms:
                    html = (f'<div id=p style="position:absolute;left:20px;top:30px;width:500px;'
                            f'height:400px;{parent_style}"><div id=e style="position:absolute;'
                            'left:150px;top:120px;width:133px;height:77px;background:green;'
                            f'transform-origin:{origin};transform:{transform}"></div></div>')
                    out.append({"parent": parent, "origin": origin, "kind": kind,
                                "transform": transform, "html": html})
    return out


PAGE = """<!doctype html><meta charset=utf-8><style>
html, body { margin: 0 }
</style><body><div id=slot></div><script>
const entries = m => ({is2D: m.is2D, m: [m.m11, m.m12, m.m13, m.m14, m.m21, m.m22, m.m23, m.m24,
                                          m.m31, m.m32, m.m33, m.m34, m.m41, m.m42, m.m43, m.m44]});
window.show = (html) => {
  document.getElementById('slot').innerHTML = html;
  const p = document.getElementById('p'), e = document.getElementById('e');
  const o = p.getBoundingClientRect(), r = e.getBoundingClientRect(), cs = getComputedStyle(e);
  const out = {rect: [r.left - o.left, r.top - o.top, r.width, r.height], computed_transform: cs.transform,
               computed_origin: cs.transformOrigin, typed: null, typed_kind: null, typed_error: null,
               parsed: cs.transform === 'none' ? null : entries(new DOMMatrix(cs.transform))};
  if (e.computedStyleMap) {
    const v = e.computedStyleMap().get('transform');
    out.typed_kind = v ? v.constructor.name : null;
    if (v && typeof CSSTransformValue !== 'undefined' && v instanceof CSSTransformValue)
      try { out.typed = entries(v.toMatrix()); }
      catch (err) { out.typed_error = err.name + ': ' + err.message; }
  }
  return out;
};
</script>"""


def measure(browser) -> list:
    return [browser.evaluate(f"show({json.dumps(c['html'])})") for c in cases()]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ob.add_arguments(parser, NAME)
    args = parser.parse_args()
    result = ob.run_twice(args, PAGE, WIDTH, HEIGHT, measure)
    document = {
        **ob.platform_fields(args, result["version"]),
        "method": f"headless CDP at {WIDTH}x{HEIGHT} and 1x, no input, no network",
        "page": PAGE,
        "record": "rect = #e getBoundingClientRect minus #p's origin [x, y, w, h]; computed_transform/"
                  "computed_origin = getComputedStyle; typed = computedStyleMap().get('transform').toMatrix() "
                  "{is2D, m11..m44} (typed_kind = the value's class, typed_error = what toMatrix threw); parsed = new DOMMatrix("
                  "computed transform) {is2D, m11..m44}",
        "results": [{**c, **r} for c, r in zip(cases(), result["data"])],
    }
    output = ob.output_path(args, NAME)
    ob.write_fixture(output, document)
    print(f"wrote {output} ({len(document['results'])} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
