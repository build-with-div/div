"""Record Linux Chrome's ruby heights, outline stacking, resize grips and search hover states."""

import argparse
import base64
import io
import json
from pathlib import Path
import sys
import tempfile

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests/fidelity/components/harness"))
import reference_harness as harness  # noqa: E402

READY = """
new Promise(resolve => {
  const loaded = () => document.fonts.ready.then(() =>
    requestAnimationFrame(() => requestAnimationFrame(() => resolve(devicePixelRatio))));
  if (document.readyState === 'complete') loaded();
  else addEventListener('load', loaded, {once:true});
})
"""


def screenshot(client):
    data = client.command("Page.captureScreenshot", {"format": "png"})["data"]
    return Image.open(io.BytesIO(base64.b64decode(data))).convert("RGB")


def outlines(client):
    cases = []
    markup = []
    for overflow in ("visible", "hidden", "auto"):
        for outline in ("auto 5px #f00", "4px solid #f00", "4px dashed #f00", "4px solid rgba(255,0,0,.5)"):
            for child in ("", "float:left", "position:relative", "position:relative;z-index:1", "opacity:.99"):
                x, y = 10 + len(cases) % 10 * 80, 10 + len(cases) // 10 * 80
                box = (f"position:absolute;left:{x}px;top:{y}px;width:60px;height:60px;"
                       f"overflow:{overflow};outline:{outline};outline-offset:-6px")
                height = 60 if overflow == "visible" else 200
                fill = f"background:#0f0;width:100%;height:{height}px;{child}"
                markup.append(f'<div style="{box}"><div style="{fill}"></div></div>')
                cases.append(dict(box=box, child=fill, x=x, y=y, bar=overflow == "auto"))
    harness.evaluate(client, f"document.body.innerHTML = {json.dumps(''.join(markup))}; void 0")
    harness.evaluate(client, READY)
    image = screenshot(client)
    for case in cases:
        x, y = case["x"], case["y"]
        # Sample away from curved corners. A dashed line may have a gap at
        # any single point. Look for red over green and over the grey bar.
        def red(left, top, width, height):
            pixels = image.crop((x + left, y + top, x + left + width, y + top + height))
            return any(r > b + 32 for r, g, b in pixels.getdata())

        case["over_child"] = red(10, 0, 30, 7)
        if case.pop("bar"):
            case["over_bar"] = red(53, 10, 7, 40)
    return cases


def grips(client, scale):
    # Flat colors expose both strokes and every pixel where the two overlap.
    cases = []
    markup = []
    for direction, left in (("ltr", 0), ("rtl", 240)):
        style = (f"position:absolute;left:{left}px;top:0;width:200px;height:200px;"
                 f"direction:{direction};background:lightsalmon;overflow:hidden;resize:both")
        markup.append(f'<div style="{style}"></div>')
        x = left + (188 if direction == "ltr" else 0)
        cases.append(dict(style=style, x=int(x * scale), y=int(188 * scale)))
    harness.evaluate(client, f"document.body.innerHTML = {json.dumps(''.join(markup))}; void 0")
    harness.evaluate(client, READY)
    image = screenshot(client)
    for case in cases:
        x, y = case["x"], case["y"]
        side = int(12 * scale)
        case["rows"] = [image.crop((x, row, x + side, row + 1)).tobytes().hex()
                        for row in range(y, y + side)]
    return cases


def search(client):
    cases = {}
    for state in ("enabled", "empty", "disabled", "readonly"):
        value = "" if state == "empty" else "Text"
        attr = state if state in ("disabled", "readonly") else ""
        markup = (f'<input type="search" value="{value}" {attr} style="position:absolute;'
                  'left:10px;top:10px;width:100px;height:20px;font:13px Arial;outline:none">')
        harness.evaluate(client, f"document.body.innerHTML = {json.dumps(markup)}; void 0")
        seen = []
        for x in (200, 30, 200):
            client.command("Input.dispatchMouseEvent", {"type": "mouseMoved", "x": x, "y": 20})
            harness.evaluate(client, READY)
            ink = screenshot(client).crop((91, 14, 106, 26)).convert("L")
            seen.append(ink.getextrema()[0] < 128)
        cases[state] = seen
    return cases


def capture(chrome, page):
    font = (ROOT / "crates/div-text/fonts/Ahem.ttf").as_uri()
    rows = [f'<div style="font:{size}px Ahem"><ruby style="ruby-position:{side}">Line<rt>ruby</rt></ruby></div>'
            for size in range(16, 25, 2) for side in ("over", "under")]
    page.write_text(f'<!doctype html><style>@font-face{{font-family:Ahem;src:url("{font}")}}'
                    'body{margin:0;background:white}</style>' + ''.join(rows), encoding="utf-8")
    result = {"chrome": harness.chromium_version(chrome), "ruby": []}
    if result["chrome"] != harness.EXPECTED_CHROMIUM:
        raise ValueError(result["chrome"])
    for scale in (1, 1.25, 1.5, 2):
        profile = harness.Profile(str(scale), 800, 600, scale)
        with harness.chromium_page(chrome, profile) as client:
            client.command("Emulation.setDeviceMetricsOverride", harness.viewport_override(profile))
            client.command("Page.navigate", {"url": page.as_uri()})
            if harness.evaluate(client, READY) != scale or not harness.evaluate(
                    client, "document.fonts.load('16px Ahem').then(f => f.length === 1)"):
                raise ValueError("Unexpected scale or missing Ahem")
            measures = harness.evaluate(client, """Array.from(document.querySelectorAll('div'), d => ({
              size: parseFloat(getComputedStyle(d).fontSize), side: getComputedStyle(d.firstChild).rubyPosition,
              height: d.getBoundingClientRect().height, rt: d.querySelector('rt').getBoundingClientRect().height
            }))""")
            result["ruby"].extend(dict(scale=scale, **row) for row in measures)
            if scale == 1.25:
                result["grips"] = grips(client, scale)
            if scale == 1:
                result["outlines"] = outlines(client)
                result["search"] = search(client)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as directory:
        page = Path(directory) / "index.html"
        data = capture(args.chrome.resolve(), page)
        if data != capture(args.chrome.resolve(), page):
            raise ValueError("Inconsistent Chrome measurements")
    args.output.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
