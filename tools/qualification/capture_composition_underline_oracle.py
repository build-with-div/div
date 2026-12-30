#!/usr/bin/env python3
"""Capture the line that pinned Chromium 147 draws under composed text.

Each case composes a text in an editing host, a text field or a text area and
records the picture at every scale of `SCALES`. The text is all spaces, so the
picture shows only the line and the highlight that Chromium adds because this
protocol call names no style. Input methods name one, without a highlight.
`crates/divui/tests/composition_underline.rs` compares Div with it.

Run it where the pinned Linux Chrome has no network:
`unshare --user --map-root-user --net`, then bring `lo` up. Each capture runs
twice and must match.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import io
from itertools import groupby
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FONT = ROOT / "crates/div-text/fonts/Ahem.ttf"
FIXTURE = ROOT / "tests/fidelity/fixtures/composition-underline-v1/lines-linux.json"
SCALES = [1, 1.25, 1.5, 2]
WIDTH, HEIGHT = 160, 96
BODY = "margin:0;padding:5px 7px;background:white;font:20px/32px Ahem;color:black"
FIELD = "outline:none;caret-color:transparent;font:inherit;white-space:break-spaces;color:inherit;border:0;padding:0;margin:0"

# name: [element, style, text, caret before the composition, composed text].
CASES = {
    "host": ["div", "", "  ", 1, "   "],
    "host-empty": ["div", "", "", 0, "   "],
    "host-color": ["div", "color:#0a0", "  ", 1, "   "],
    "host-fill": ["div", "color:#0a0;-webkit-text-fill-color:#c00", "  ", 1, "   "],
    "host-clear": ["div", "color:rgba(0,0,200,.5)", "  ", 1, "   "],
    "host-group": ["div", "opacity:.5;background:#fff", "  ", 1, "   "],
    "host-small": ["div", "font-size:10px", "  ", 1, "   "],
    "host-uneven": ["div", "font-size:13.3px", "  ", 1, "   "],
    "host-large": ["div", "font-size:40px;line-height:60px", " ", 1, "  "],
    "host-tight": ["div", "line-height:12px", "  ", 1, "   "],
    "host-wrap": ["div", "width:80px", "  ", 1, "     "],
    "host-upright": ["div", "writing-mode:vertical-rl;height:80px", "  ", 1, "  "],
    "host-moved": ["div", "position:relative;left:.4px;top:.6px", "  ", 1, "   "],
    "input": ["input", "width:140px;height:32px", "  ", 1, "   "],
    "input-color": ["input", "width:140px;height:32px;color:#0a0;-webkit-text-fill-color:#c00", "  ", 1, "   "],
    "input-small": ["input", "width:140px;height:32px;font-size:10px", "  ", 1, "   "],
    "input-uneven": ["input", "width:140px;height:32px;font-size:13.3px", "  ", 1, "   "],
    "input-normal": ["input", "width:140px;height:31px;line-height:normal", "  ", 1, "   "],
    "input-loose": ["input", "width:140px;height:50px;line-height:31px", "  ", 1, "   "],
    "input-tight": ["input", "width:140px;height:31px;line-height:9px", "  ", 1, "   "],
    "input-tall": ["input", "width:140px;height:20px;line-height:35px", "  ", 1, "   "],
    "area": ["textarea", "display:block;width:140px;height:64px;resize:none", "  ", 1, "   "],
}

START = """(async ([tag, style, text, offset], base, font) => {
    const face = new FontFace('Ahem', `url(data:font/ttf;base64,${font})`);
    document.fonts.add(await face.load());
    const field = document.createElement(tag);
    field.style.cssText = base + ';' + style;
    if (tag === 'div') { field.contentEditable = 'true'; field.textContent = text; }
    else field.value = text;
    document.body.replaceChildren(field);
    field.focus();
    if (tag === 'div') getSelection().collapse(field.firstChild ?? field, offset);
    else field.setSelectionRange(offset, offset);
})"""


def capture(chrome: Path, directory: Path) -> dict:
    from PIL import Image

    page = directory / "underline.html"
    page.write_text(f'<!doctype html><meta charset="utf-8"><body style="{BODY}">', encoding="utf-8")
    font = base64.b64encode(FONT.read_bytes()).decode()
    out: dict = {name: {} for name in CASES}
    for scale in SCALES:
        with offsets.LinuxChrome(chrome, scale) as browser:
            command = browser.client.command
            command("Emulation.setFocusEmulationEnabled", {"enabled": True})
            for name, case in CASES.items():
                browser.load(page)
                browser.evaluate(f"{START}({json.dumps(case[:4])}, {json.dumps(FIELD)}, '{font}')", await_promise=True)
                command("Input.imeSetComposition",
                        {"text": case[4], "selectionStart": len(case[4]), "selectionEnd": len(case[4])})
                browser.evaluate("new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))",
                                 await_promise=True)
                shot = command("Page.captureScreenshot", {
                    "format": "png", "fromSurface": True,
                    "clip": {"x": 0, "y": 0, "width": WIDTH, "height": HEIGHT, "scale": 1}})
                picture = Image.open(io.BytesIO(base64.b64decode(shot["data"]))).convert("RGB")
                if picture.size != (WIDTH * scale, HEIGHT * scale):
                    raise RuntimeError(f"{name}: a picture of {picture.size} at {scale}")
                out[name][str(scale)] = " ".join(
                    f"{sum(1 for _ in run)}:{bytes(color).hex()}" for color, run in groupby(picture.get_flattened_data()
                                                                       if hasattr(picture, "get_flattened_data")
                                                                       else picture.getdata()))
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-composition-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError(f"the two captures differ: {[name for name in first if first[name] != second[name]]}")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP composition and screenshots at the real device scale factor, no network",
        "font_sha256": hashlib.sha256(FONT.read_bytes()).hexdigest(),
        "width": WIDTH, "height": HEIGHT, "body": BODY, "field": FIELD,
        "record": "per scale: the picture's pixels, row by row, as runs of count:rrggbb",
        "cases": {name: {"element": tag, "style": style, "text": text, "caret": caret, "compose": composed,
                         "pictures": first[name]}
                  for name, (tag, style, text, caret, composed) in CASES.items()},
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {args.output}: {len(CASES)} cases at {len(SCALES)} scales")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
