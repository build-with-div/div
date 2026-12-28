#!/usr/bin/env python3
"""Capture how pinned Chromium 147 blends and adds translations with mixed units.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_translate_blend_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300
and 1x, through the browser of the offset-metrics capture. There is no
input. The target is `#t`, an absolutely positioned block of 200x100 px
(border box, no padding or border) with `font-size: 20px`, so `%` in a
translation resolves against 200 px horizontally and 100 px vertically and
`1em` is 20 px.

Blend cases: `t.animate([from, to], {duration: 1000, fill: 'both',
easing})` on the `translate` property or on `transform` with translate
functions, endpoints mixing `px` with `%`, `em` and `calc()`. The animation
is paused and its `currentTime` set; the page then reads
`getComputedStyle(t).translate` and `.transform`. Progress 0, 0.25, 0.5 and
1 use easing `linear` at currentTime 0, 250, 500 and 1000. Progress -0.5
and 1.5 cannot come from a linear timing, so they use easing
`linear(-0.5, 1.5)` (output -0.5 at the start and 1.5 at the end) at
currentTime 0 and 1000. Every keyframe also animates `margin-left` from 0
to 1000 px with the same timing, and its computed value is recorded as a
check that the eased progress is the stated one (progress x 1000 px).

Composite cases: an underlying value in the element's inline style, then
an animation with `composite: 'replace'`, `'add'` or `'accumulate'` (on the
effect, or per keyframe), or two animations stacked, read at progress 0,
0.5 and 1 with easing `linear`. Every case records its keyframes, options,
underlying style and the measured values. The capture runs twice and the
two runs must match.

`css-animations-v1` has one `animation-composition: add` case on
`translateX` in px and one transition of `translateX` in px; neither mixes
units or uses the `translate` property.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/translate-blend-v1/chromium-linux.json"

BOX = "position:absolute;left:10px;top:10px;width:200px;height:100px;font-size:20px;margin:0"

# Progress -> (easing, currentTime).
PROGRESS = {
    "0": ("linear", 0), "0.25": ("linear", 250), "0.5": ("linear", 500), "1": ("linear", 1000),
    "-0.5": ("linear(-0.5, 1.5)", 0), "1.5": ("linear(-0.5, 1.5)", 1000),
}

# (property, from, to)
BLENDS = [
    ("translate", "10px", "50%"),
    ("translate", "10px 20px", "50% 25%"),
    ("translate", "0px", "100%"),
    ("translate", "10px", "2em"),
    ("translate", "1em 2em", "10% 20px"),
    ("translate", "calc(10px + 10%)", "30px"),
    ("translate", "calc(1em + 10%) 5px", "-20px calc(50% - 1em)"),
    ("translate", "10px 20px 30px", "50% 1em"),
    ("translate", "none", "50% 2em"),
    ("translate", "0px", "calc(100% - 2em)"),
    ("transform", "translate(10px)", "translate(50%)"),
    ("transform", "translate(10px, 20px)", "translate(50%, 25%)"),
    ("transform", "translateX(10px)", "translateX(2em)"),
    ("transform", "translate(calc(10px + 10%))", "translate(30px)"),
    ("transform", "translateX(10px)", "translateY(50%)"),
    ("transform", "translate(1em, 10%)", "translate3d(10px, 1em, 5px)"),
    ("transform", "none", "translate(50%, 2em)"),
    ("transform", "translate(10px) rotate(0deg)", "translate(50%) rotate(90deg)"),
    ("transform", "translate(10px)", "translate(50%) scale(2)"),
]

# (name, underlying inline style, list of animations as (keyframes, options))
COMPOSITES = []
for composite in ("replace", "add", "accumulate"):
    COMPOSITES += [
        (f"translate-{composite}", "translate: 10px 20%",
         [([{"translate": "50%"}, {"translate": "2em 10px"}], {"composite": composite})]),
        (f"translate-calc-{composite}", "translate: calc(1em + 10%)",
         [([{"translate": "-30px 1em"}, {"translate": "25% -2em"}], {"composite": composite})]),
        (f"transform-{composite}", "transform: translate(10px)",
         [([{"transform": "translate(50%)"}, {"transform": "translate(2em, 10px)"}],
           {"composite": composite})]),
        (f"transform-mixed-fn-{composite}", "transform: translateX(1em)",
         [([{"transform": "translateY(50%)"}, {"transform": "translate(10%, 5px)"}],
           {"composite": composite})]),
        (f"transform-list-{composite}", "transform: translate(10px) rotate(10deg)",
         [([{"transform": "translate(50%) rotate(0deg)"}, {"transform": "translate(2em) rotate(20deg)"}],
           {"composite": composite})]),
    ]
COMPOSITES += [
    ("translate-keyframe-add-accumulate", "translate: 10px",
     [([{"translate": "50%", "composite": "add"}, {"translate": "2em", "composite": "accumulate"}], {})]),
    ("transform-keyframe-add-accumulate", "transform: translate(10px)",
     [([{"transform": "translate(50%)", "composite": "add"},
        {"transform": "translate(2em)", "composite": "accumulate"}], {})]),
    ("translate-two-animations-add", "translate: 5px",
     [([{"translate": "10px"}, {"translate": "50%"}], {}),
      ([{"translate": "1em"}, {"translate": "10% 10px"}], {"composite": "add"})]),
    ("translate-two-animations-accumulate", "translate: 5px",
     [([{"translate": "10px"}, {"translate": "50%"}], {}),
      ([{"translate": "1em"}, {"translate": "10% 10px"}], {"composite": "accumulate"})]),
    ("transform-two-animations-add", "transform: translate(5px)",
     [([{"transform": "translate(10px)"}, {"transform": "translate(50%)"}], {}),
      ([{"transform": "translate(1em)"}, {"transform": "translate(10%, 10px)"}], {"composite": "add"})]),
    ("transform-two-animations-accumulate", "transform: translate(5px)",
     [([{"transform": "translate(10px)"}, {"transform": "translate(50%)"}], {}),
      ([{"transform": "translate(1em)"}, {"transform": "translate(10%, 10px)"}],
       {"composite": "accumulate"})]),
    ("translate-add-onto-none", "",
     [([{"translate": "10px"}, {"translate": "50%"}], {"composite": "add"})]),
    ("transform-accumulate-onto-none", "",
     [([{"transform": "translate(10px)"}, {"transform": "translate(50%)"}], {"composite": "accumulate"})]),
]
COMPOSITE_PROGRESS = {"0": 0, "0.5": 500, "1": 1000}

PAGE = f"""<!doctype html><meta charset=utf-8><style>body{{margin:0}}</style>
<body><div id=t style="{BOX}"></div><script>
const t = document.getElementById('t');
const BOX = {json.dumps(BOX)};
const read = () => {{
  const s = getComputedStyle(t);
  return {{translate: s.translate, transform: s.transform, margin_left: s.marginLeft,
           size: [t.offsetWidth, t.offsetHeight]}};
}};
window.blend = (property, from, to, easing, time) => {{
  t.style.cssText = BOX;
  const a = t.animate([{{[property]: from, marginLeft: '0px'}}, {{[property]: to, marginLeft: '1000px'}}],
                      {{duration: 1000, fill: 'both', easing}});
  a.pause();
  a.currentTime = time;
  const out = read();
  a.cancel();
  return out;
}};
window.composite = (underlying, animations, time) => {{
  t.style.cssText = BOX + ';' + underlying;
  const list = animations.map(([frames, options]) => {{
    const a = t.animate(frames, Object.assign({{duration: 1000, fill: 'both', easing: 'linear'}}, options));
    a.pause();
    a.currentTime = time;
    return a;
  }});
  const out = read();
  delete out.margin_left;
  for (const a of list) a.cancel();
  t.style.cssText = BOX;
  return out;
}};
</script>"""


def capture(chrome: Path, directory: Path) -> tuple[list, list]:
    path = directory / "page.html"
    path.write_text(PAGE, encoding="utf-8")
    blends, composites = [], []
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(path)
        for prop, start, end in BLENDS:
            row = {}
            for progress, (easing, time) in PROGRESS.items():
                row[progress] = browser.evaluate(
                    f"blend({json.dumps(prop)}, {json.dumps(start)}, {json.dumps(end)}, "
                    f"{json.dumps(easing)}, {time})")
            blends.append(row)
        for _name, underlying, animations in COMPOSITES:
            row = {}
            for progress, time in COMPOSITE_PROGRESS.items():
                row[progress] = browser.evaluate(
                    f"composite({json.dumps(underlying)}, {json.dumps(animations)}, {time})")
            composites.append(row)
    return blends, composites


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-translate-blend-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    blends, composites = first
    for row in blends:
        for progress, value in row.items():
            if value["size"] != [200, 100]:
                raise RuntimeError(f"the reference box changed: {value}")
            expected = f"{float(progress) * 1000:g}px"
            if value["margin_left"] != expected:
                raise RuntimeError(f"eased progress {value['margin_left']} is not {expected}")
            del value["size"]
    for row in composites:
        for value in row.values():
            if value.pop("size") != [200, 100]:
                raise RuntimeError("the reference box changed")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network; Web Animations on #t, "
                  "paused, currentTime set, getComputedStyle read synchronously",
        "box": BOX,
        "timing": {"duration": 1000, "fill": "both"},
        "progress": {k: {"easing": e, "currentTime": t} for k, (e, t) in PROGRESS.items()},
        "record": "per progress: computed translate and transform; blends also margin-left, "
                  "animated 0px to 1000px in the same keyframes as a check of the eased progress",
        "blends": [{"property": p, "from": a, "to": b, "values": row}
                   for (p, a, b), row in zip(BLENDS, blends)],
        "composite_progress": {k: {"easing": "linear", "currentTime": t}
                               for k, t in COMPOSITE_PROGRESS.items()},
        "composites": [{"name": n, "underlying": u,
                        "animations": [{"keyframes": f, "options": o} for f, o in anims],
                        "values": row}
                       for (n, u, anims), row in zip(COMPOSITES, composites)],
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output} ({len(BLENDS)} blends x {len(PROGRESS)} progress, "
          f"{len(COMPOSITES)} composites x {len(COMPOSITE_PROGRESS)} progress)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
