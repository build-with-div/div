#!/usr/bin/env python3
"""Isolate panel translation, glyph masks, opacity and shadow blending.

Run on Linux with python3 tools/qualification/capture_panel_pixels.py
The output includes a geometry and ink report and the lossless pictures.
"""

import argparse
import json
import tempfile
from pathlib import Path

import capture_popup_text_oracle as oracle
from capture_popup_text_oracle import harness, pictures

SIZE = (256, 160)
CSS = """
html, body { margin:0; background:white; font:14px/20px Geist; color:#111 }
#panel { position:fixed; left:32px; top:32px; width:192px; height:96px;
         box-sizing:border-box; padding:16px; background:white;
         box-shadow:0 1px transparent }
#veil { position:fixed; inset:0 }
#label { font-size:12px; line-height:calc(1 / .75); padding:6px 8px }
#item { display:flex; align-items:center; padding:6px 8px }
"""
SHADOW = ("border-radius:10px;box-shadow:0 10px 15px -3px rgb(0 0 0 / .1),"
          "0 4px 6px -4px rgb(0 0 0 / .1);")


def cases():
    def case(name, panel="", line="", label="", veil="", text="Baseline", bg="white"):
        return dict(name=name, panel=panel, line=line, label=label, veil=veil, text=text, bg=bg)

    for kind, position in [("fixed", ""), ("absolute", "position:absolute;")]:
        for top in (0, .25, .5, .75):
            for shift in (0, -.25, .25, .5):
                yield case(f"{kind}-{top}-{shift}", position +
                           f"top:{32 + top}px;translate:0 {shift}px;")
    for height in ("calc(1 / .75)", "16px", "133.33333%"):
        yield case("leading-" + str(len(height)), label=f"line-height:{height}")
    for opacity in (1, .5, .7):
        for text, tag in [("A⌘B", "mixed"), ("Forward", "web")]:
            yield case(f"{tag}-{opacity}", line=f"font:12px/16px Geist;opacity:{opacity}",
                       text=text)
    for bg in ("white", "#7f7f7f", "#111"):
        for overlay, veil in [("plain", ""), ("overlay", "background:rgba(0,0,0,.5)"),
                              ("blur", "background:rgba(0,0,0,.5);backdrop-filter:blur(2px)")]:
            yield case(f"shadow-{bg.lstrip('#')}-{overlay}", SHADOW, veil=veil, bg=bg)
    yield case("shadow-absolute", SHADOW + "position:absolute;", bg="#7f7f7f")
    yield case("shadow-centered", SHADOW + "top:50%;left:50%;translate:-50% -50%;",
               veil="background:rgba(0,0,0,.5)")


def page(row):
    return (f"<!doctype html><style>@font-face{{font-family:Geist;src:url('{oracle.FONT.as_uri()}')}}"
            f"{CSS}html,body{{background:{row['bg']}}}</style>"
            f'<div id="veil" style="{row["veil"]}"></div>'
            f'<div id="panel" style="{row["panel"]}">'
            f'<div id="label" style="{row["label"]}">Heading</div>'
            f'<div id="item" style="{row["line"]}">{row["text"]}</div></div>')


GEOMETRY = """
['panel', 'label', 'item'].map(id => {
    const element = document.getElementById(id);
    const box = element.getBoundingClientRect();
    const style = getComputedStyle(element);
    return {id, rect:[box.x,box.y,box.width,box.height], lineHeight:style.lineHeight};
})
"""


def capture(client, profile, path, output):
    oracle.navigate(client, path, profile)
    scale = profile.device_scale
    boxes = harness.evaluate(client, GEOMETRY)
    lines = harness.evaluate(client, oracle.MEASURE)
    data = pictures.stable_picture(client)
    frame = pictures.pixels(data)
    if frame.size != profile.physical_size:
        raise ValueError(f"wrong size in {path}")
    output.write_bytes(data)
    root = client.command("DOM.getDocument")["root"]["nodeId"]
    item = client.command("DOM.querySelector", {"nodeId": root, "selector": "#item"})["nodeId"]
    fonts = client.command("CSS.getPlatformFontsForNode", {"nodeId": item})["fonts"]
    ink = []
    for line in lines:
        x, y, right, bottom = (round(x * scale) for x in line["rect"])
        crop = frame.crop((x - 1, y - 1, right + 1, bottom + 1))
        mask = crop.convert("L").point(lambda v: 255 if v < 255 else 0)
        left, top, r, b = mask.getbbox()
        ink.append(dict(text=line["text"], rect=line["rect"], bounds=[
            x - 1 + left, y - 1 + top, x - 1 + r, y - 1 + b],
            rgba=harness.sha256_bytes(crop.crop((left, top, r, b)).tobytes())))
    return dict(boxes=boxes, fonts=fonts, ink=ink, rgba=harness.sha256_bytes(frame.tobytes()),
                shadow=[frame.getpixel((frame.width // 2, y))[0]
                        for y in range(round(128 * scale), frame.height)])


COMPONENT_BOXES = """
[...document.querySelectorAll('body *')].flatMap((e, index) => {
    const r = e.getBoundingClientRect();
    if (!r.width || !r.height) return [];
    const s = getComputedStyle(e);
    const keys = ['position', 'left', 'top', 'transform', 'transformOrigin', 'translate',
                  'rotate', 'opacity', 'lineHeight', 'fontSize', 'backdropFilter'];
    const css = Object.fromEntries(keys.map(key => [key, s[key]]));
    return [{index, tag:e.localName, slot:e.dataset.slot, css,
             rect:[r.left,r.top,r.width,r.height]}];
})
"""


def component_boxes(args, scratch):
    pages = harness.stage_popup_pages(scratch)
    reference = json.loads(oracle.POPUPS.read_text(encoding="utf-8"))["results"]
    rows = []
    for profile in harness.census_profiles():
        with harness.chromium_page(args.chrome, profile) as client:
            client.command("Emulation.setDeviceMetricsOverride", harness.viewport_override(profile))
            client.command("DOM.enable")
            client.command("CSS.enable")
            for row in reference:
                fixture = row["fixture"]
                if row["profile"] != profile.name or not fixture.endswith("-open-light"):
                    continue
                oracle.navigate(client, pages / (fixture + ".html"), profile)
                frame = pictures.pixels(pictures.stable_picture(client))
                digest = harness.sha256_bytes(frame.tobytes())
                if digest != row["chromium_rgba_sha256"]:
                    raise ValueError(f"{fixture} at {profile.name} differs from pinned picture")
                boxes = harness.evaluate(client, COMPONENT_BOXES)
                root = client.command("DOM.getDocument")["root"]["nodeId"]
                nodes = client.command("DOM.querySelectorAll", {
                    "nodeId": root, "selector": "body *"})["nodeIds"]
                for box in boxes:
                    if box.get("slot", "").endswith("-shortcut"):
                        node = nodes[box["index"]]
                        box["fonts"] = client.command("CSS.getPlatformFontsForNode",
                                                      {"nodeId": node})["fonts"]
                rows.append(dict(profile=profile.name, fixture=fixture, rgba=digest, boxes=boxes))
    if len(rows) != 40:
        raise ValueError(f"missing open panels, got {len(rows)}")
    harness.write_json(args.results_dir / "boxes.json", rows)


def fallback_masks(directory, rows):
    """Record the middle glyph in mixed-1, relative to the start of the line."""
    samples = next(row for row in rows if row["name"] == "mixed-1")["samples"]
    lines = []
    for scale in sorted(samples, key=float):
        ink = samples[scale]["ink"][1]
        x, y, right, bottom = ink["bounds"]
        frame = pictures.pixels((directory / scale / "mixed-1.png").read_bytes())
        mask = frame.crop((x, y, right, bottom)).convert("L").point(lambda v: 255 - v)
        spans = []
        for i, visible in enumerate(mask.getprojection()[0]):
            if visible:
                if not spans or spans[-1][1] < i:
                    spans.append([i, i])
                spans[-1][1] = i + 1
        if len(spans) != 3:
            raise ValueError(f"cannot separate fallback at {scale}x")
        left, end = spans[1]
        crop = mask.crop((left, 0, end, mask.height))
        glyph = crop.crop(crop.getbbox())
        offset = x + left - round(ink["rect"][0] * float(scale))
        lines.append(f"{scale} {offset} {glyph.width} {glyph.height} {glyph.tobytes().hex()}")
    (directory / "fallback-linux.txt").write_text("\n".join(lines) + "\n", encoding="ascii")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chrome", type=Path, default=harness.DEFAULT_CHROME)
    parser.add_argument("--components", action="store_true", help="include the static page geometry")
    parser.add_argument("--results-dir", type=Path, default=oracle.ROOT / "out/panel-pixels")
    args = parser.parse_args()
    version = harness.chromium_version(args.chrome)
    if version != harness.EXPECTED_CHROMIUM:
        raise SystemExit(f"unexpected Chrome {version}")
    rows = list(cases())
    assert len({row["name"] for row in rows}) == len(rows)
    with tempfile.TemporaryDirectory() as scratch:
        for row in rows:
            (Path(scratch) / (row["name"] + ".html")).write_text(page(row), encoding="utf8")
            row["samples"] = {}
        for p in harness.census_profiles():
            scale = f"{p.device_scale:g}"
            output = args.results_dir / scale
            output.mkdir(exist_ok=True, parents=True)
            profile = harness.Profile(p.name, *SIZE, p.device_scale)
            with harness.chromium_page(args.chrome, profile) as client:
                client.command("Emulation.setDeviceMetricsOverride", harness.viewport_override(profile))
                client.command("DOM.enable")
                client.command("CSS.enable")
                for row in rows:
                    path = Path(scratch) / (row["name"] + ".html")
                    row["samples"][scale] = capture(client, profile, path, output / (path.stem + ".png"))
            print(f"{scale}x: {len(rows)} panels", flush=True)
        if args.components:
            component_boxes(args, Path(scratch))
    result = dict(chromium=version, viewport=SIZE, css=CSS, cases=rows)
    fallback_masks(args.results_dir, rows)
    (args.results_dir / "panels.json").write_text(json.dumps(result, separators=(",", ":")) + "\n")


if __name__ == "__main__":
    main()
