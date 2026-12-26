#!/usr/bin/env python3
"""Writes the `text-kerning-spacing` and `gradient-conic-more` canvas traces.

Original work. The traces exercise `fontKerning`, `textRendering`,
`letterSpacing` and `wordSpacing` (with `measureText` after each draw) on the
bundled DejaVu faces, whose `kern` and `liga` features change the result, and
`createConicGradient` with CSS colour-space stops, angles, centres off the
canvas and transforms. The Chromium oracles come from
`capture_canvas_traces.py`.

Usage:
  python tools/canvas/generate_text_conic_traces.py tests/fidelity/fixtures/canvas-traces-v1/traces
"""
import json, math, sys
out = sys.argv[1]

def w(path, lines):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        for l in lines:
            f.write(json.dumps(l, ensure_ascii=False, separators=(",", ":")) + "\n")

# ---- text: kerning, text rendering, spacing ----
T = [
    {"fontFace": "CanvasSans", "file": "DejaVuSans.ttf", "weight": "400"},
    {"fontFace": "CanvasSerif", "file": "DejaVuSerif.ttf", "weight": "400"},
]
KERN = "AVAWAY To Ty. Wa"
LIGA = "office fluffy affix"
MIX = "AV To office"

def canvas(id, w_, h_, font):
    return [{"canvas": id, "width": w_, "height": h_},
            {"canvas": id, "set": "font", "value": font}]

def draw(id, text, x, y):
    return [{"canvas": id, "call": "fillText", "args": [text, x, y]},
            {"canvas": id, "call": "measureText", "args": [text]}]

# fontKerning: each value, sans and serif.
for face, cid in (("CanvasSans", "kern-sans"), ("CanvasSerif", "kern-serif")):
    T += canvas(cid, 170, 66, f"15px {face}")
    for i, k in enumerate(("auto", "normal", "none")):
        T.append({"canvas": cid, "set": "fontKerning", "value": k})
        T += draw(cid, KERN, 3, 18 + 20 * i)
# textRendering: each value in its own canvas, on kerning and ligature text,
# at 13px and 22px.
RENDERING = {"auto": "auto", "optimizeSpeed": "speed", "optimizeLegibility": "legibility",
             "geometricPrecision": "geometric"}
for size in (13, 22):
    for r, short in RENDERING.items():
        cid = f"render-{size}-{short}"
        T += canvas(cid, 130 if size == 13 else 220, size + 10, f"{size}px CanvasSans")
        T.append({"canvas": cid, "set": "textRendering", "value": r})
        T += draw(cid, MIX, 2, size + 2)
# textRendering and fontKerning together.
for r, k in (("optimizeSpeed", "normal"), ("optimizeLegibility", "none"),
             ("geometricPrecision", "none"), ("optimizeSpeed", "auto")):
    cid = f"render-kern-{RENDERING[r]}-{k}"
    T += canvas(cid, 140, 24, "15px CanvasSerif")
    T.append({"canvas": cid, "set": "textRendering", "value": r})
    T.append({"canvas": cid, "set": "fontKerning", "value": k})
    T += draw(cid, MIX, 3, 18)
# Ligatures under letter spacing.
T += canvas("liga-spacing", 220, 108, "16px CanvasSans")
for i, ls in enumerate(("0px", "0.5px", "-0.5px", "0.1em", "2px")):
    T.append({"canvas": "liga-spacing", "set": "letterSpacing", "value": ls})
    T += draw("liga-spacing", LIGA, 3, 18 + 20 * i)
# Font-relative and absolute spacing units, with their read-back.
T += canvas("units", 220, 130, "14px CanvasSerif")
row = 0
for ls, ws in (("1EX", "1EM"), ("1ch", "1ic"), ("0.25em", "0.5ch"), ("1.5pt", "2mm"),
               ("1rem", "-0.2em"), ("-1px", "6px")):
    T.append({"canvas": "units", "set": "letterSpacing", "value": ls})
    T.append({"canvas": "units", "set": "wordSpacing", "value": ws})
    T.append({"canvas": "units", "get": "letterSpacing"})
    T.append({"canvas": "units", "get": "wordSpacing"})
    row += 1
    T += draw("units", "Two words  here", 3, 20 * row)
# Spacing kept when the font changes size after it was set.
T += canvas("em-refont", 200, 50, "10px CanvasSans")
T.append({"canvas": "em-refont", "set": "letterSpacing", "value": "0.3em"})
T.append({"canvas": "em-refont", "set": "wordSpacing", "value": "1em"})
T.append({"canvas": "em-refont", "set": "font", "value": "18px CanvasSans"})
T.append({"canvas": "em-refont", "get": "letterSpacing"})
T += draw("em-refont", "AV ff To", 3, 22)
T.append({"canvas": "em-refont", "set": "font", "value": "12px CanvasSerif"})
T += draw("em-refont", "AV ff To", 3, 44)
# Word spacing on several spaces, a leading and trailing space, and with kerning off.
T += canvas("words", 230, 90, "15px CanvasSans")
T.append({"canvas": "words", "set": "wordSpacing", "value": "7px"})
T += draw("words", "a b  c   d", 3, 18)
T += draw("words", " AV To ", 120, 18)
T.append({"canvas": "words", "set": "fontKerning", "value": "none"})
T += draw("words", " AV To ", 120, 40)
T.append({"canvas": "words", "set": "wordSpacing", "value": "-3px"})
T.append({"canvas": "words", "set": "letterSpacing", "value": "1.25px"})
T += draw("words", "Way to fly", 3, 62)
T.append({"canvas": "words", "set": "textAlign", "value": "center"})
T += draw("words", "Way to fly", 170, 84)
# Spacing and kerning under maxWidth, stroke and a transform.
T += canvas("spaced-max", 200, 50, "16px CanvasSerif")
T.append({"canvas": "spaced-max", "set": "letterSpacing", "value": "2px"})
T.append({"canvas": "spaced-max", "call": "fillText", "args": ["AVAWAY office", 3, 20, 110]})
T.append({"canvas": "spaced-max", "set": "lineWidth", "value": 0.75})
T.append({"canvas": "spaced-max", "call": "strokeText", "args": ["To office", 3, 42]})
# Spaced text under a scale.
T += canvas("spaced-scaled", 100, 40, "16px CanvasSerif")
T.append({"canvas": "spaced-scaled", "set": "letterSpacing", "value": "2px"})
T.append({"canvas": "spaced-scaled", "set": "fontKerning", "value": "none"})
T.append({"canvas": "spaced-scaled", "call": "scale", "args": [1.5, 1.5]})
T.append({"canvas": "spaced-scaled", "call": "fillText", "args": ["AV fi", 2, 18]})
w(f"{out}/text-kerning-spacing.jsonl", T)

# ---- conic: colour stops, angles, off-canvas centres, transforms ----
G = []
n = [0]

def conic(id, args, stops, fill=None, pre=(), size=(48, 32), style="fillStyle"):
    n[0] += 1
    g = f"k{n[0]}"
    G.append({"canvas": id, "width": size[0], "height": size[1]})
    G.append({"canvas": id, "set": "fillStyle", "value": "#808080"})
    G.append({"canvas": id, "call": "fillRect", "args": [0, 0, size[0], size[1]]})
    for p in pre:
        G.append(dict(p, canvas=id))
    G.append({"canvas": id, "call": "createConicGradient", "args": args, "store": g})
    for s in stops:
        G.append({"gradient": g, "addColorStop": s})
    G.append({"canvas": id, "set": style, "value": {"gradient": g}})
    for f in (fill or [{"call": "fillRect", "args": [0, 0, size[0], size[1]]}]):
        G.append(dict(f, canvas=id))

RGB = [[0, "red"], [1 / 3, "lime"], [2 / 3, "blue"], [1, "red"]]
conic("css-colors", [0, 24, 16], [[0, "hsl(30 100% 50%)"], [0.25, "oklch(0.7 0.15 200)"],
      [0.5, "lab(50 40 -60)"], [0.75, "hwb(120 10% 20%)"], [1, "oklab(0.6 0.1 0.1)"]])
conic("wide-gamut", [0, 24, 16], [[0, "color(display-p3 1 0 0)"], [0.5, "color(rec2020 0 1 0)"],
      [1, "color(srgb-linear 0 0 1)"]])
conic("transparent", [0.5, 24, 16], [[0, "transparent"], [0.5, "rgb(0 128 255 / 0.8)"],
      [1, "hsl(0 100% 50% / 0)"]])
conic("current-color", [0, 24, 16], [[0, "currentcolor"], [1, "white"]])
# One legacy hsl() or hwb() stop against stops of other spaces, and the same
# colour written as color(srgb) and as rgb(), to show how the stop is kept.
OKLAB = [1, "oklab(0.6 0.1 0.1)"]
conic("hsl-oklab", [0, 24, 16], [[0, "hsl(30 100% 50%)"], OKLAB])
conic("srgb-oklab", [0, 24, 16], [[0, "color(srgb 1 0.5 0)"], OKLAB])
conic("rgb-oklab", [0, 24, 16], [[0, "rgb(255 128 0)"], OKLAB])
conic("hwb-oklab", [0, 24, 16], [[0, "hwb(120 10% 20%)"], OKLAB])
conic("hsl-legacy", [0, 24, 16], [[0, "hsl(30 100% 50%)"], [0.5, "hwb(200 10% 30%)"],
      [1, "hsl(30 100% 50%)"]])
conic("full-turn", [2 * math.pi, 24, 16], RGB)
conic("minus-half-pi", [-math.pi / 2, 24, 16], RGB)
conic("pi", [math.pi, 24, 16], RGB)
conic("tiny-angle", [1e-7, 24, 16], [[0, "black"], [0.5, "white"], [1, "black"]])
conic("off-left-top", [0.3, -30, -20], RGB)
conic("off-right", [0, 200, 16], RGB)
conic("off-below", [-1, 24, 400], [[0, "red"], [0.2, "yellow"], [0.5, "lime"], [1, "blue"]])
conic("corner", [0, 48, 32], RGB)
conic("same-offset", [0, 24, 16], [[0.25, "red"], [0.25, "lime"], [0.25, "blue"], [0.75, "yellow"],
      [0.75, "black"]])
conic("seam-hard", [0, 24, 16], [[0, "black"], [0.999, "white"], [1, "red"]])
conic("many-stops", [0.1, 24, 16], [[i / 12, c] for i, c in enumerate(
    ["red", "orange", "yellow", "lime", "green", "teal", "cyan", "blue", "navy", "purple",
     "magenta", "maroon", "red"])])
conic("set-transform", [0, 16, 12], RGB, pre=[{"call": "setTransform", "args": [2, 0, 0, 1.5, -8, -2]}],
      fill=[{"call": "fillRect", "args": [-10, -10, 60, 60]}])
conic("created-under-transform", [0.4, 24, 16], RGB,
      pre=[{"call": "translate", "args": [10, 4]}, {"call": "rotate", "args": [0.8]}],
      fill=[{"call": "setTransform", "args": [1, 0, 0, 1, 0, 0]},
            {"call": "fillRect", "args": [0, 0, 48, 32]}])
conic("mirror", [0.4, 24, 16], RGB,
      fill=[{"call": "translate", "args": [48, 0]}, {"call": "scale", "args": [-1, 1]},
            {"call": "fillRect", "args": [0, 0, 48, 32]}])
conic("stroke-arc", [0, 24, 16], RGB, style="strokeStyle",
      fill=[{"set": "lineWidth", "value": 6}, {"call": "beginPath"},
            {"call": "arc", "args": [24, 16, 11, 0, 2 * math.pi]}, {"call": "stroke"}])
conic("alpha-clip", [1, 20, 14], RGB,
      fill=[{"set": "globalAlpha", "value": 0.6}, {"call": "beginPath"},
            {"call": "ellipse", "args": [24, 16, 20, 12, 0.3, 0, 2 * math.pi]}, {"call": "clip"},
            {"call": "fillRect", "args": [0, 0, 48, 32]}])
w(f"{out}/gradient-conic-more.jsonl", G)
