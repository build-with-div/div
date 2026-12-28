"""Record how pinned Chromium 147 resolves and rounds `transform-origin`.

Each case is one absolutely positioned box without content: a `box` (its
position, its size and perhaps padding, borders and `transform-box`), an
`origin` and a `transform`. The record is `getBoundingClientRect()` and the
computed `transform` and `transform-origin`.

Large scales show the precision an origin is kept in: a point at `x` lands on
`origin + scale * (x - origin)`, so an error of the origin comes out multiplied
by the scale, and `translate()` brings the box back near the viewport, where
the coordinates of the result are fine enough to show it. `cases()` makes the
translation from the scale and the origin's approximate place. Each is recorded
with `scale()`, and with a `matrix()` that also has a skew of 1, since
Chromium may keep a transform that only scales and moves in lower precision.
`FAR_TRANSFORMS` shows the precision of angles, factors and components in the
same way.

The test `crates/divui/tests/transform_origin_oracle.rs` builds the same boxes
in Div and compares every value exactly.
"""

from __future__ import annotations

import json

import recorded_pages

BOXES = {
    "whole": "left:0px;top:0px;width:100px;height:60px",
    "fractional": "left:10.3px;top:7.77px;width:100.3px;height:33.37px",
    "small": "left:0.4px;top:0.6px;width:7.13px;height:3.9px",
    "large": "left:33.33px;top:21.9px;width:1234.567px;height:987.654px",
    "padded": "left:10.3px;top:7.77px;width:50.7px;height:20.9px;padding:3.3px 5.6px 7.9px 11.7px;"
              "border:1.5px solid black",
    "content-box": "left:10.3px;top:7.77px;width:50.7px;height:20.9px;"
                   "padding:3.3px 5.6px 7.9px 11.7px;border:1.5px solid black;"
                   "transform-box:content-box",
    "point": "left:0px;top:0px;width:0px;height:0px",
    "content-box-far": "left:0px;top:0px;width:50.7px;height:20.9px;"
                       "padding:700.3px 5.6px 7.9px 1000.7px;transform-box:content-box",
}
ORIGINS = [
    "50% 50%",
    "0px 0px",
    "33.3px 12.7px",
    "12.345678px 45.6789012px",
    "33.3333333% 66.6666667%",
    "10.1% 0.7%",
    "calc(10% + 3.7px) calc(50% - 1.3px)",
    "calc(100% / 3) calc(100% / 7)",
    "calc(33.3% + 0.1px) calc(66.6% + 100.01px)",
    "-17.77px 130%",
    "right 3.3px",
]
TRANSFORMS = [
    "none",
    "scale(3.7)",
    "rotate(30deg)",
    "matrix(1.1, 0.2, -0.3, 0.9, 5.5, -7.25)",
    "translate(10.1%, 33.3%) scale(1.5, 0.75)",
    "skew(12deg, 7deg)",
    "skew(12.3deg, 7.7deg)",
    "matrix3d(1.2, 0.1, 0, 0, -0.2, 0.8, 0, 0, 0, 0, 1, 0, 3.3, 4.4, 0, 1)",
]
# About where each origin is in its box's border box.
MAGNIFIED = {
    "whole": {"33.3px 12.7px": (33.3, 12.7), "33.3333333% 66.6666667%": (33.3333333, 40.0),
              "calc(100% / 3) calc(100% / 7)": (33.3333333, 8.5714286),
              "calc(33.3% + 0.1px) calc(66.6% + 100.01px)": (33.4, 139.97)},
    "fractional": {"33.3px 12.7px": (33.3, 12.7),
                   "33.3333333% 66.6666667%": (33.4322917, 22.2395833),
                   "10.1% 0.7%": (10.1299844, 0.2334828),
                   "calc(100% / 3) calc(100% / 7)": (33.4322917, 4.765625),
                   "calc(33.3% + 0.1px) calc(66.6% + 100.01px)": (33.4988594, 122.2273438)},
    "large": {"33.3px 12.7px": (33.3, 12.7), "10.1% 0.7%": (124.6898, 6.9135)},
    "content-box": {"33.3px 12.7px": (45.9875, 16.996875),
                    "33.3333333% 66.6666667%": (29.5833, 18.2292),
                    "10.1% 0.7%": (17.8099, 4.4428)},
    "content-box-far": {"33.3px 12.7px": (1034.0, 713.0),
                        "33.3333333% 66.6666667%": (1017.6, 714.234),
                        "10.1% 0.7%": (1005.8, 700.45),
                        "calc(33.3% + 0.1px) calc(66.6% + 100.01px)": (1017.68, 814.23)},
}
# Around an origin a million pixels away, an error of an angle or a factor shows.
# The last function of the two scales makes Chromium leave a transform that only
# scales and moves; `translate()` brings the box back near the viewport.
FAR = "-1000000px 0px"
FAR_TRANSFORMS = [
    "translate(134849px, -501511px) rotate(30.1deg)",
    "translate(786970px, -977046px) rotateZ(77.7deg)",
    "translate(0px, -188952px) skewY(10.7deg)",
    "translate(0px, -4586414px) skew(0deg, 77.7deg)",
    "translate(-100000px, 0px) matrix(1.1, 0, 0, 1, 0, 0)",
    "translate(700000px, 0px) matrix(0.3, 0, 0, 1, 0, 0)",
    "translate(-100000px, 0px) scale(1.1) matrix(1, 0, 0, 1, 0, 0)",
    "translate(700000px, 0px) scale(0.3) matrix(1, 0, 0, 1, 0, 0)",
]
SCALES = {"content-box-far": [1024, 16384]}
DEFAULT_SCALES = [1024, 100000]

SCRIPT = """
JSON.stringify(CASES.map(([box, origin, transform]) => {
  const element = document.createElement('div');
  element.style.cssText = `position:absolute;${box};transform-origin:${origin};transform:${transform}`;
  document.body.append(element);
  const style = getComputedStyle(element);
  const rect = element.getBoundingClientRect();
  const result = [[rect.x, rect.y, rect.width, rect.height], style.transform, style.transformOrigin];
  element.remove();
  return result;
}))
"""


def cases() -> list[tuple[str, str, str]]:
    result = [(box, origin, transform)
              for box in BOXES if box != "point" for origin in ORIGINS for transform in TRANSFORMS]
    result += [("point", FAR, transform) for transform in FAR_TRANSFORMS]
    for box, origins in MAGNIFIED.items():
        for origin, (x, y) in origins.items():
            for scale in SCALES.get(box, DEFAULT_SCALES):
                # Whole and even: exact in single precision at these sizes.
                move = [2 * round(value * (scale - 1) / 2) for value in (x, y)]
                assert max(move) < 1 << 25, "a translation is clamped there"
                shift = f"translate({move[0]}px, {move[1]}px)"
                result.append((box, origin, f"{shift} scale({scale})"))
                result.append((box, origin, f"{shift} matrix({scale}, 1, 0, {scale}, 0, 0)"))
    return result


def main() -> int:
    args = recorded_pages.parser(__doc__.splitlines()[0]).parse_args()
    listed = cases()
    script = SCRIPT.replace(
        "CASES", json.dumps([(BOXES[box], origin, transform) for box, origin, transform in listed]))
    page = "<!DOCTYPE html><html><head><style>body{margin:0}</style></head><body></body></html>"
    results = recorded_pages.run(args, page, script)
    rows = [[*case, *result] for case, result in zip(listed, results, strict=True)]
    header = {
        "record": "box, transform-origin, transform, getBoundingClientRect() as [x, y, width, "
                  "height], computed transform, computed transform-origin",
        "boxes": {name: "position:absolute;" + style for name, style in BOXES.items()},
    }
    recorded_pages.write(args, "transform-origin-v1", header, "cases", rows)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
