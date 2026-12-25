#!/usr/bin/env python3
"""Write the traces of tests/fidelity/fixtures/canvas-filter-v1.

They cover the 2D context's `filter` attribute: which strings it accepts and
reads back, each filter function on shapes and images, and how a filter joins
shadows, global alpha, composite modes, clips, transforms and save/restore.
`tools/canvas/capture_canvas_traces.py` records Chromium's result for them.

    python tools/canvas/generate_filter_traces.py
"""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "tests/fidelity/fixtures/canvas-filter-v1/traces"

VALUES = [
    "none", "NONE", "", " ", "inherit", "initial", "unset", "revert",
    "blur(5px)", "BLUR(5PX)", "  blur( 5px )  ", "blur()", "blur(-1px)", "blur(5)", "blur(0)",
    "blur(5%)", "blur(1em)", "blur(0.1in)", "blur(calc(1px + 2px))", "blur(5px 5px)",
    "brightness(50%)", "brightness(1.5)", "brightness()", "brightness(-1)", "brightness(1px)",
    "contrast(200%) blur(2px)", "blur(1px),blur(2px)", "blur(1px) junk", "none blur(1px)",
    "blur(5px)blur(2px)", "/**/blur(5px)", "blur(/* a */5px)", "blur(5px);", "blur(5px) !important",
    "drop-shadow(1px 2px)", "drop-shadow(1px 2px 3px red)", "drop-shadow(red 1px 2px 3px)",
    "drop-shadow(1px 2px 3px 4px red)", "drop-shadow(inset 1px 2px)", "drop-shadow(1px)",
    "drop-shadow(1px 2px -3px)", "drop-shadow(1px 2px currentcolor)", "drop-shadow()",
    "drop-shadow(1px 2px rgba(0, 0, 0, 0.5))", "drop-shadow(1px red 2px)",
    "hue-rotate(90deg)", "hue-rotate(90)", "hue-rotate(0)", "hue-rotate(0.25turn)",
    "hue-rotate(100grad)", "hue-rotate(1rad)", "hue-rotate()", "hue-rotate(-90deg)",
    "invert(2)", "opacity(50%)", "opacity(-1)", "opacity(7)", "saturate(3)", "sepia(100%)",
    "grayscale(1)", "saturate(calc(1 + 1))", "grayscale", "unknown(1)", "blur(5px", "blur 5px",
    "url(#f)", "url(x.svg#f) blur(1px)", "url(", "blur(1rem)", "blur(1ex)", "blur(2vw)",
    "drop-shadow(1px 2px 3px currentColor)", "Drop-Shadow(1PX 2px Red)", "sepia(50%)sepia(2)",
    "opacity(0)", "contrast(0%)", "blur(1e1px)", "hue-rotate(-0.5turn) invert(.5)",
]

FUNCTIONS = {
    "none": "none",
    "blur": "blur(3px)",
    "blur-small": "blur(0.4px)",
    "blur-default": "blur()",
    "brightness-half": "brightness(50%)",
    "brightness-double": "brightness(2)",
    "contrast-low": "contrast(0.3)",
    "contrast-high": "contrast(250%)",
    "grayscale": "grayscale(1)",
    "grayscale-part": "grayscale(0.4)",
    "hue-rotate": "hue-rotate(90deg)",
    "hue-rotate-turn": "hue-rotate(0.6turn)",
    "invert": "invert()",
    "invert-part": "invert(30%)",
    "opacity": "opacity(35%)",
    "saturate-low": "saturate(0.2)",
    "saturate-high": "saturate(300%)",
    "sepia": "sepia(1)",
    "sepia-part": "sepia(0.5)",
    "drop-shadow": "drop-shadow(4px 5px 2px rgba(0, 0, 255, 0.7))",
    "drop-shadow-sharp": "drop-shadow(-3px 4px #0a0)",
    "drop-shadow-black": "drop-shadow(3px 3px black)",
    "chain": "grayscale(0.5) blur(1px) brightness(1.4) drop-shadow(3px 3px 1px red)",
    "chain-order": "drop-shadow(3px 3px 1px red) hue-rotate(120deg)",
    "calc": "blur(calc(1px + 1px))",
}


class Trace:
    def __init__(self):
        self.lines = []

    def canvas(self, name, width=60, height=50):
        self.lines.append({"canvas": name, "width": width, "height": height})
        return Canvas(self, name)

    def write(self, name):
        text = "".join(json.dumps(line, separators=(",", ":")) + "\n" for line in self.lines)
        (OUT / f"{name}.jsonl").write_text(text, encoding="utf-8", newline="\n")


class Canvas:
    def __init__(self, trace, name):
        self.trace, self.name = trace, name

    def set(self, attribute, value):
        self.trace.lines.append({"canvas": self.name, "set": attribute, "value": value})

    def get(self, attribute):
        self.trace.lines.append({"canvas": self.name, "get": attribute})

    def call(self, method, *args):
        self.trace.lines.append({"canvas": self.name, "call": method, "args": list(args)})

    def shapes(self):
        self.set("fillStyle", "#d33")
        self.call("fillRect", 10, 10, 22, 16)
        self.set("fillStyle", "rgba(20, 160, 90, 0.6)")
        self.call("beginPath")
        self.call("arc", 34, 28, 11, 0, 5)
        self.call("fill")
        self.set("strokeStyle", "#fc2")
        self.set("lineWidth", 3)
        self.call("strokeRect", 15.5, 20.5, 25, 18)


def backdrop(canvas):
    canvas.set("fillStyle", "#8cf")
    canvas.call("fillRect", 0, 0, 40, 50)


def main():
    values = Trace()
    canvas = values.canvas("c", 10, 10)
    canvas.get("filter")
    for value in VALUES:
        canvas.set("filter", "opacity(90%)")
        canvas.set("filter", value)
        canvas.get("filter")
    canvas.set("filter", "blur(2px)")
    canvas.call("save")
    canvas.set("filter", "none")
    canvas.get("filter")
    canvas.call("restore")
    canvas.get("filter")
    canvas.call("reset")
    canvas.get("filter")
    values.write("filter-values")

    functions = Trace()
    for name, value in FUNCTIONS.items():
        canvas = functions.canvas(name)
        canvas.set("filter", value)
        canvas.shapes()
    functions.write("filter-functions")

    state = Trace()
    canvas = state.canvas("alpha")
    backdrop(canvas)
    canvas.set("globalAlpha", 0.4)
    canvas.set("filter", "blur(2px)")
    canvas.shapes()
    canvas = state.canvas("shadow")
    canvas.set("shadowColor", "rgba(0, 0, 0, 0.6)")
    canvas.set("shadowBlur", 4)
    canvas.set("shadowOffsetX", 5)
    canvas.set("shadowOffsetY", 6)
    canvas.set("filter", "sepia(1)")
    canvas.shapes()
    canvas = state.canvas("shadow-blur")
    canvas.set("shadowColor", "#00f")
    canvas.set("shadowOffsetX", 8)
    canvas.set("filter", "blur(2px)")
    canvas.set("fillStyle", "#d33")
    canvas.call("fillRect", 10, 10, 22, 16)
    canvas = state.canvas("shadow-alpha")
    backdrop(canvas)
    canvas.set("shadowColor", "#00f")
    canvas.set("shadowOffsetX", 8)
    canvas.set("shadowBlur", 3)
    canvas.set("globalAlpha", 0.5)
    canvas.set("filter", "invert(1)")
    canvas.set("fillStyle", "#d33")
    canvas.call("fillRect", 10, 10, 22, 16)
    canvas = state.canvas("scaled")
    canvas.call("scale", 2, 1.5)
    canvas.set("filter", "blur(2px) drop-shadow(2px 2px red)")
    canvas.set("fillStyle", "#26a")
    canvas.call("fillRect", 5, 5, 14, 12)
    canvas = state.canvas("rotated")
    canvas.call("translate", 30, 5)
    canvas.call("rotate", 0.6)
    canvas.set("filter", "drop-shadow(4px 0px 1px red)")
    canvas.set("fillStyle", "#26a")
    canvas.call("fillRect", 0, 0, 20, 16)
    canvas = state.canvas("clip")
    canvas.call("beginPath")
    canvas.call("arc", 25, 25, 15, 0, 7)
    canvas.call("clip")
    canvas.set("filter", "blur(3px)")
    canvas.set("fillStyle", "#26a")
    canvas.call("fillRect", 5, 5, 25, 40)
    canvas = state.canvas("outside")
    canvas.set("filter", "drop-shadow(30px 0px red)")
    canvas.set("fillStyle", "#26a")
    canvas.call("fillRect", -20, 10, 15, 15)
    canvas = state.canvas("save-restore")
    canvas.set("filter", "invert(1)")
    canvas.call("save")
    canvas.set("filter", "none")
    canvas.set("fillStyle", "#26a")
    canvas.call("fillRect", 5, 5, 20, 20)
    canvas.call("restore")
    canvas.call("fillRect", 30, 20, 20, 20)
    canvas = state.canvas("em")
    canvas.set("font", "20px sans-serif")
    canvas.set("filter", "blur(0.1em)")
    canvas.set("fillStyle", "#26a")
    canvas.call("fillRect", 10, 10, 20, 20)
    canvas = state.canvas("em-font-after")
    canvas.set("filter", "blur(0.1em)")
    canvas.set("font", "40px sans-serif")
    canvas.set("fillStyle", "#26a")
    canvas.call("fillRect", 10, 10, 20, 20)
    canvas = state.canvas("clear-and-put")
    backdrop(canvas)
    canvas.set("filter", "blur(3px)")
    canvas.call("clearRect", 10, 10, 20, 20)
    state.lines.append({"imageData": "d", "width": 4, "height": 4, "data": "ff0000ff" * 16})
    canvas.call("putImageData", {"imageData": "d"}, 34, 30)
    canvas = state.canvas("reset")
    canvas.set("filter", "invert(1)")
    canvas.set("fillStyle", "#26a")
    canvas.call("fillRect", 5, 5, 20, 20)
    canvas.call("save")
    canvas.call("translate", 10, 10)
    canvas.call("rect", 0, 0, 10, 10)
    canvas.call("reset")
    canvas.call("restore")
    canvas.get("fillStyle")
    canvas.call("fill")
    canvas.call("fillRect", 30, 20, 10, 10)
    state.write("filter-state")

    composite = Trace()
    modes = ["source-over", "source-in", "source-out", "source-atop", "destination-over",
             "destination-in", "destination-out", "destination-atop", "lighter", "copy", "xor",
             "multiply", "screen", "difference"]
    for mode in modes:
        for shadow in (False, True):
            canvas = composite.canvas(mode + ("-shadow" if shadow else ""))
            backdrop(canvas)
            canvas.set("globalCompositeOperation", mode)
            canvas.set("filter", "blur(1px) saturate(2)")
            if shadow:
                canvas.set("shadowColor", "rgba(0, 0, 0, 0.6)")
                canvas.set("shadowBlur", 2)
                canvas.set("shadowOffsetX", 5)
                canvas.set("shadowOffsetY", 6)
            canvas.set("fillStyle", "rgba(220, 60, 60, 0.8)")
            canvas.call("fillRect", 20, 12, 28, 24)
    composite.write("filter-composite")

    images = Trace()
    source = images.canvas("source", 24, 20)
    source.set("fillStyle", "#e62")
    source.call("fillRect", 2, 2, 14, 16)
    source.set("fillStyle", "rgba(30, 60, 200, 0.5)")
    source.call("fillRect", 10, 6, 14, 12)
    for name, value in FUNCTIONS.items():
        canvas = images.canvas(name)
        canvas.set("filter", value)
        canvas.call("drawImage", {"canvasImage": "source"}, 12, 10)
    for name in ("shadow", "alpha-shadow"):
        canvas = images.canvas(name)
        if name == "alpha-shadow":
            canvas.set("globalAlpha", 0.5)
        canvas.set("filter", "grayscale(1)")
        canvas.set("shadowColor", "#00f")
        canvas.set("shadowBlur", 3)
        canvas.set("shadowOffsetX", 6)
        canvas.call("drawImage", {"canvasImage": "source"}, 12, 10, 30, 30)
    images.write("filter-images")

    sources = Trace()
    sources.lines.append({"fontFace": "CanvasSans", "file": "DejaVuSans.ttf", "weight": "400"})
    tile = sources.canvas("tile", 6, 6)
    tile.set("fillStyle", "#e62")
    tile.call("fillRect", 0, 0, 3, 3)
    tile.set("fillStyle", "rgba(30, 60, 200, 0.5)")
    tile.call("fillRect", 3, 3, 3, 3)
    canvas = sources.canvas("text", 90, 40)
    canvas.set("font", "20px CanvasSans")
    canvas.set("filter", "blur(1px) hue-rotate(90deg)")
    canvas.set("fillStyle", "#c30")
    canvas.call("fillText", "Fg", 4, 24)
    canvas.set("filter", "drop-shadow(2px 3px 1px #08f)")
    canvas.set("strokeStyle", "#393")
    canvas.call("strokeText", "Ab", 44, 30)
    canvas = sources.canvas("text-shadow", 90, 40)
    canvas.set("font", "20px CanvasSans")
    canvas.set("shadowColor", "rgba(0, 0, 0, 0.7)")
    canvas.set("shadowOffsetX", 3)
    canvas.set("shadowOffsetY", 2)
    canvas.set("filter", "invert(1)")
    canvas.set("fillStyle", "#c30")
    canvas.call("fillText", "Text", 6, 26)
    sources.lines.append({"canvas": "tile", "call": "createPattern",
                          "args": [{"canvasImage": "tile"}, "repeat"], "store": "pat"})
    canvas = sources.canvas("pattern")
    canvas.set("filter", "grayscale(0.7) blur(0.8px)")
    canvas.set("fillStyle", {"pattern": "pat"})
    canvas.call("fillRect", 6, 6, 40, 30)
    canvas = sources.canvas("pattern-shadow")
    canvas.set("filter", "contrast(1.8)")
    canvas.set("shadowColor", "#00f")
    canvas.set("shadowOffsetX", 5)
    canvas.set("shadowOffsetY", 5)
    canvas.set("fillStyle", {"pattern": "pat"})
    canvas.call("fillRect", 6, 6, 30, 26)
    canvas = sources.canvas("gradient")
    sources.lines.append({"canvas": "gradient", "call": "createLinearGradient",
                          "args": [0, 0, 60, 0], "store": "g"})
    sources.lines.append({"gradient": "g", "addColorStop": [0, "#f00"]})
    sources.lines.append({"gradient": "g", "addColorStop": [1, "rgba(0, 0, 255, 0.4)"]})
    canvas.set("filter", "sepia(0.8) drop-shadow(0px 4px 2px black)")
    canvas.set("fillStyle", {"gradient": "g"})
    canvas.call("fillRect", 5, 5, 50, 30)
    canvas = sources.canvas("dashed-stroke")
    canvas.set("filter", "saturate(4) blur(0.5px)")
    canvas.call("setLineDash", [4, 3])
    canvas.set("lineWidth", 4)
    canvas.set("strokeStyle", "#a5c")
    canvas.call("beginPath")
    canvas.call("moveTo", 5, 10)
    canvas.call("lineTo", 55, 40)
    canvas.call("stroke")
    canvas = sources.canvas("image-composite")
    backdrop(canvas)
    canvas.set("globalCompositeOperation", "destination-out")
    canvas.set("filter", "blur(2px)")
    canvas.call("drawImage", {"canvasImage": "tile"}, 10, 10, 30, 30)
    canvas = sources.canvas("opacity-zero")
    canvas.set("filter", "opacity(0)")
    canvas.set("fillStyle", "#26a")
    canvas.call("fillRect", 10, 10, 20, 20)
    for name, value in (("url-missing", "url(#missing)"),
                        ("url-chain", "url(#missing) blur(2px)")):
        canvas = sources.canvas(name)
        canvas.set("filter", value)
        canvas.set("fillStyle", "#26a")
        canvas.call("fillRect", 10, 10, 20, 20)
        canvas.get("filter")
    sources.write("filter-sources")


if __name__ == "__main__":
    main()
