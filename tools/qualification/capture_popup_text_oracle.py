#!/usr/bin/env python3
"""Measure text smoothing on isolated layers in pinned Linux Chrome.

    python3 tools/qualification/capture_popup_text_oracle.py --components

The small pages use neutral text, shadows and backgrounds. Each has a line
on the page and another inside the test box. One test per page keeps effects
in different tests from changing each other's layer decisions. --components
also measures the unmodified popup pictures against their committed hashes.
"""

from __future__ import annotations

import argparse
import json
import math
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests/fidelity/components/harness"))
import reference_harness as harness  # noqa: E402
import state_pictures as pictures  # noqa: E402

FONT = harness.ASSETS_MANIFEST.parent / "fonts/geist/Geist-Variable.woff2"
POPUPS = harness.REFERENCE.parent / "evidence/popups-v1.json"
VIEWPORT = (320, 176)
WHITE = "background:white;"
FIXED = "position:fixed;"
SHADOW = "box-shadow:0 4px 8px -2px rgb(0 0 0 / 20%);"
ROUND = "border-radius:12px;"
CLIP = "overflow:hidden;"
SCROLL = "overflow:auto;"
TEXT = "Hamburg 0123"


def cases(coverage=False):
    """Independent variables, with the layer owner and its child kept distinct."""
    def case(name, outer="", child="", setup="", animation="", fill="none"):
        return dict(name=name, outer=outer, child=child, setup=setup,
                    animation=animation, fill=fill)

    if coverage:
        # Test coverage of the glyphs separately from coverage of the
        # positioning box. Keep the complete line visible in every case.
        for name, size in [
            ("full", ""), ("narrow", "width:160px;"), ("short", "height:48px;"),
            ("under-ink", "width:160px;height:48px;"),
            ("cuts-ink", "height:32px;"), ("above-ink", "height:12px;"),
            ("inset", "margin-left:16px;width:160px;height:48px;"),
        ]:
            yield case("coverage-" + name, FIXED, WHITE + size)
            yield case("coverage-shadow-" + name, FIXED + WHITE, WHITE + SHADOW + size)
        for name, style in [
            ("zero-alpha", "box-shadow:0 0 0 1px transparent;"),
            ("negative-spread", "box-shadow:0 0 4px -8px black;"),
            ("negative-offset", "box-shadow:-1px 0 0 black;"),
            ("radius-auto", ROUND + SCROLL), ("radius-clip", ROUND + "overflow:clip;"),
            ("rounded", "border-radius:36px;"),
            ("gradient", "background:linear-gradient(white,#eee);"),
            ("transform-hint", "will-change:transform;"),
            ("filter-hint", "will-change:filter;"),
            ("translate-hint", "will-change:translate;"),
            ("opacity-hint", "will-change:opacity;"),
        ]:
            yield case("coverage-" + name, FIXED + WHITE + style)
        for name, style in [("opacity", "will-change:opacity;"), ("filter", "will-change:filter;"),
                            ("transform", "will-change:transform;"), ("scroll", SCROLL)]:
            setup = "overflow" if name == "scroll" else ""
            yield case("nested-" + name, FIXED + WHITE + SHADOW, WHITE + style, setup)
            yield case("nested-clear-" + name, FIXED + WHITE, style, setup)
        return

    for label, position in [("absolute", ""), ("fixed", FIXED)]:
        for name, style in [
            ("clear", ""), ("solid", WHITE), ("translucent", "background:#ffffff80;"),
            ("shadow", WHITE + SHADOW), ("shadow-clear", SHADOW),
            ("round", WHITE + ROUND), ("clip", WHITE + CLIP),
            ("round-clip", WHITE + ROUND + CLIP),
            ("round-shadow", WHITE + ROUND + SHADOW),
            ("translate", WHITE + "transform:translateX(4px);"),
            ("fractional", WHITE + "transform:translateX(.5px);"),
            ("translate-z", WHITE + "transform:translateZ(0);"),
            ("scale", WHITE + "transform:scale(.95);"),
            ("opacity", "opacity:.5;"), ("solid-opacity", WHITE + "opacity:.5;"),
            ("filter", WHITE + "filter:brightness(.8);"),
            ("blur", WHITE + "filter:blur(1px);"),
            ("backdrop", "backdrop-filter:blur(2px);"),
            ("backdrop-shadow", SHADOW + "backdrop-filter:blur(2px);"),
            ("transformed-shadow", WHITE + SHADOW + "transform:translateX(4px);"),
            ("promoted-shadow", WHITE + SHADOW + "will-change:transform;"),
            ("opacity-hint", WHITE + "will-change:opacity;opacity:.5;"),
            ("auto", WHITE + SCROLL),
        ]:
            yield case(f"{label}-{name}", position + style)
        for name, style in [
            ("solid", WHITE), ("shadow", WHITE + SHADOW),
            ("card", WHITE + ROUND + SHADOW + CLIP), ("rounded", WHITE + ROUND),
            ("nested-layer", WHITE + "will-change:transform;"),
        ]:
            yield case(f"{label}-child-{name}", position, style)
        for name, style in [("clear", ""), ("solid", WHITE), ("shadow", WHITE + SHADOW)]:
            yield case(f"{label}-scroll-{name}", position + SCROLL + style, setup="overflow")
            yield case(f"{label}-page-scroll-{name}", position + style, setup="long-page")
    for prop in ("transform", "opacity", "filter"):
        for name, style in [("clear", ""), ("solid", WHITE), ("shadow", WHITE + SHADOW)]:
            yield case(f"will-{prop}-{name}", f"will-change:{prop};" + style)
    for setup in ("dialog", "popover"):
        for name, position in [("absolute", ""), ("fixed", FIXED)]:
            yield case(f"{setup}-{name}", position + WHITE, setup=setup)
            yield case(f"{setup}-{name}-shadow", position + WHITE + SHADOW, setup=setup)
    for name, style in [
        ("hard", "box-shadow:4px 4px black;"),
        ("spread", "box-shadow:0 0 0 4px #0004;"),
        ("inset", "box-shadow:inset 0 0 8px black;"),
        ("invisible", "box-shadow:0 4px 8px transparent;"),
        ("empty", "box-shadow:0 0 black;"),
        ("border", "border:1px solid #888;"),
        ("outline", "outline:2px solid #888;"),
        ("centered", "transform:translate(-.5px,-.5px);" + SHADOW),
        ("backdrop-solid", "backdrop-filter:blur(2px);"),
    ]:
        yield case("fixed-" + name, FIXED + WHITE + style)
    yield case("transformed-parent", FIXED + WHITE + SHADOW, setup="containing-block")
    yield case("fixed-shadow-on-solid", FIXED + WHITE, WHITE + SHADOW)
    yield case("fixed-child-opacity", FIXED + WHITE + SHADOW, "opacity:.5;")
    yield case("fixed-child-filter", FIXED + WHITE + SHADOW, "filter:brightness(.8);")
    yield case("fixed-shadow-clipped", FIXED + CLIP, WHITE + SHADOW)
    yield case("fixed-shadow-rounded-wrapper", FIXED + CLIP + ROUND, WHITE + SHADOW)
    yield case("fixed-dark", FIXED + SHADOW + "background:black;color:white;")
    yield case("scroll-child", FIXED + WHITE + SHADOW, SCROLL, setup="overflow")
    yield case("filter-sibling", "opacity:.5;", setup="filter-sibling")
    yield case("fixed-filter-sibling", "opacity:.5;", setup="fixed-filter-sibling")
    yield case("disabled-input", "opacity:.5;", setup="input")
    for animation in ("move", "fade", "enter"):
        for label, style in [("clear", ""), ("solid", WHITE), ("fixed", FIXED + WHITE),
                             ("popup", FIXED + WHITE + SHADOW)]:
            yield case(f"{animation}-{label}", style, animation=animation)
        yield case(f"{animation}-fill", WHITE, animation=animation, fill="forwards")


# A long constant interval lets the animation run throughout both screenshots.
# Seeking to the last few milliseconds afterwards lets it end naturally.
CSS = """
html,body { margin:0; background:white; color:black; font:16px/24px Geist }
#control { position:absolute; left:64px; top:12px }
#box { position:absolute; left:40px; top:72px; width:240px; height:72px;
       inset-block-end:auto; right:auto; padding:0; margin:0; border:0;
       background:transparent; color:black; overflow:visible; box-sizing:border-box }
#box::backdrop { background:transparent }
#child { height:100%; box-sizing:border-box }
#line { display:block; padding:20px 0 0 24px }
input { font:inherit; color:black; background:white; padding:0; width:180px; border:0 }
@keyframes move { from {transform:translateX(8px)} 25%,75% {transform:translateX(4px)}
                  to {transform:translateX(0)} }
@keyframes fade { from {opacity:0} 25%,75% {opacity:.5} to {opacity:1} }
@keyframes enter { from {opacity:0;transform:scale(.9)}
                   25%,75% {opacity:.5;transform:scale(.95)} to {opacity:1;transform:scale(1)} }
"""


def document(case):
    setup = case["setup"]
    tag = "dialog" if setup == "dialog" else "div"
    attr = ' popover="manual"' if setup == "popover" else ""
    text = f'<input disabled value="{TEXT}">' if setup == "input" else TEXT
    extra = '<div style="height:128px"></div>' if setup == "overflow" else ""
    body = (f'<{tag} id="box"{attr} style="{case["outer"]}">'
            f'<div id="child" style="{case["child"]}">'
            f'<div id="line">{text}</div>{extra}</div></{tag}>')
    if setup == "containing-block":
        body = f'<div style="transform:translateX(4px)">{body}</div>'
    if setup == "long-page":
        body += '<div style="height:500px"></div>'
    if setup in ("filter-sibling", "fixed-filter-sibling"):
        position = "fixed" if setup.startswith("fixed") else "absolute"
        body += (f'<div style="position:{position};left:8px;top:12px;width:16px;height:16px;'
                 f'background:black;filter:blur(1px);{SHADOW}"></div>')
    return (f"<!doctype html><style>@font-face{{font-family:Geist;src:url('{FONT.as_uri()}')}}"
            f'{CSS}</style><body><div id="control">{TEXT}</div>{body}</body>')


READY = """
new Promise(resolve => {
  const loaded = () => document.fonts.ready.then(() =>
    requestAnimationFrame(() => requestAnimationFrame(() => resolve(devicePixelRatio))));
  if (document.readyState === 'complete') loaded();
  else addEventListener('load', loaded, {once:true});
})
"""
MEASURE = """
(() => {
  const lines = [];
  const rect = r => [r.left, r.top, r.right, r.bottom];
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  function add(element, text, r) {
    if (!r.width || !r.height) return;
    const parents = [];
    for (let e=element; e && e !== document.body; e=e.parentElement) {
      const s = getComputedStyle(e);
      const layer = {node:e.id || e.dataset.slot || e.localName};
      for (const [key, normal] of Object.entries({
        position:'static', transform:'none', translate:'none', scale:'none',
        opacity:'1', willChange:'auto', filter:'none', backdropFilter:'none',
        backgroundColor:'rgba(0, 0, 0, 0)', boxShadow:'none', borderRadius:'0px',
        overflow:'visible', animationName:'none'
      })) if (s[key] !== normal) layer[key] = s[key];
      if (e.matches(':modal,:popover-open')) layer.topLayer = true;
      if (e.scrollHeight > e.clientHeight && s.overflowY !== 'visible') layer.overflows = true;
      parents.push(layer);
    }
    lines.push({text, rect:rect(r), fill:getComputedStyle(element).webkitTextFillColor, parents});
  }
  while (walker.nextNode()) {
    const n = walker.currentNode;
    if (!n.data.trim() || n.parentElement.closest('script,style')) continue;
    const range = document.createRange();
    range.selectNodeContents(n);
    for (const r of range.getClientRects()) add(n.parentElement,n.data,r);
  }
  for (const e of document.querySelectorAll('input')) add(e,e.value,e.getBoundingClientRect());
  return lines;
})()
"""


def smoothing(frame, empty, rect, scale, *, paired=False):
    """Only pixels changed by the neutral glyphs count. Ignore icons and decorations."""
    x, y, right, bottom = rect
    box = (max(0, math.floor(x * scale)), max(0, math.floor(y * scale)),
           min(frame.width, math.ceil(right * scale)), min(frame.height, math.ceil(bottom * scale)))
    ink = coloured = 0
    if box[0] < box[2] and box[1] < box[3]:
        before, after = frame.crop(box), empty.crop(box)
        for y in range(before.height):
            for x in range(before.width):
                pixel = before.getpixel((x, y))
                other = after.getpixel((x, y))
                if pixel != other:
                    ink += 1
                    if paired:
                        # The background contribution is common to both fills.
                        r, g, b = (pixel[i] - other[i] for i in range(3))
                    else:
                        r, g, b = pixel[:3]
                    coloured += not (r == g == b)
    return dict(device_rect=box, ink=ink, coloured=coloured,
                smoothing="lcd" if coloured else "grey" if ink else "no-ink")


def measure(client, profile, path, *, component=False):
    lines = harness.evaluate(client, MEASURE)
    data = pictures.stable_picture(client)
    frame = pictures.pixels(data)
    if frame.size != profile.physical_size:
        raise RuntimeError(f"{path}: unexpected dimensions {frame.size}")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    harness.evaluate(client, """(() => {
        const style = document.createElement('style');
        style.id = 'hide-ink';
        document.head.append(style);
    })()""")
    # Component text such as destructive actions can itself be coloured.
    # Measure neutral glyphs without changing the page's background or
    # layout. Keep the original frame and hash for the pixel comparison.
    def with_fill(color):
        harness.evaluate(client, f"""document.getElementById('hide-ink').textContent =
            '*{{-webkit-text-fill-color:{color}!important}}'""")
        return pictures.pixels(pictures.stable_picture(client))

    ink, empty = (with_fill("black"), with_fill("white")) if component else (frame, with_fill("transparent"))
    harness.evaluate(client, "document.getElementById('hide-ink').remove()")
    for line in lines:
        line.update(smoothing(ink, empty, line["rect"], profile.device_scale, paired=component))
    return {"rgba_sha256": harness.sha256_bytes(frame.tobytes()), "lines": lines}


def navigate(client, page, profile):
    client.command("Page.navigate", {"url": page.as_uri()})
    if harness.evaluate(client, READY) != profile.device_scale:
        raise RuntimeError(f"unexpected device scale on {page.name}")


def probe(client, profile, page, case, directory):
    navigate(client, page, profile)
    setup = case["setup"]
    if setup in ("dialog", "popover"):
        method = "showModal" if setup == "dialog" else "showPopover"
        harness.evaluate(client, f"document.getElementById('box').{method}()")
    if not harness.evaluate(client, "document.fonts.load('16px Geist').then(f=>f.length===1)"):
        raise RuntimeError("Geist failed to load")
    if case["animation"]:
        animation = f"{case['animation']} 120s linear -60s {case['fill']}"
        harness.evaluate(client, f"document.getElementById('box').style.animation = '{animation}'")
    frames = {}
    for phase in (["running", "ended"] if case["animation"] else ["static"]):
        if phase == "ended":
            harness.evaluate(client, """(async () => {
                const [a] = document.getAnimations();
                a.currentTime = a.effect.getComputedTiming().endTime - 80;
                await a.finished;
                await new Promise(resolve => setTimeout(resolve, 1000));
            })()""")
        harness.evaluate(client, READY)
        frame = measure(client, profile, directory / f"{case['name']}-{phase}.png")
        if phase != "static":
            running = harness.evaluate(client, "document.getAnimations().some(a=>a.playState==='running')")
            if running != (phase == "running"):
                raise RuntimeError(f"{case['name']}: wrong animation phase {phase}")
        if len(frame["lines"]) != 2 or any(not line["ink"] for line in frame["lines"]):
            raise RuntimeError(f"{case['name']}: missing text {frame}")
        for line in frame["lines"]:
            line["role"] = "control" if line["parents"][0]["node"] == "control" else "subject"
            # The page description already includes each box's declarations.
            del line["parents"]
        frames[phase] = frame
    return frames


def components(args, scratch, profiles):
    pages = harness.stage_popup_pages(scratch)
    reference = json.loads(POPUPS.read_text(encoding="utf-8"))
    results = []
    for profile in profiles:
        with harness.chromium_page(args.chrome, profile) as client:
            client.command("Emulation.setDeviceMetricsOverride", harness.viewport_override(profile))
            for row in reference["results"]:
                if row["profile"] != profile.name:
                    continue
                fixture = row["fixture"]
                navigate(client, pages / f"{fixture}.html", profile)
                path = args.results_dir / "components" / profile.name / f"{fixture}.png"
                frame = measure(client, profile, path, component=True)
                results.append(dict(profile=profile.name, fixture=fixture, **frame,
                                    matches=frame["rgba_sha256"] == row["chromium_rgba_sha256"]))
    harness.write_json(args.results_dir / "components.json", results)
    mismatches = [r for r in results if not r["matches"]]
    print(f"{len(results)-len(mismatches)}/{len(results)} popup hashes match {POPUPS.name}")
    for row in mismatches:
        print(f"  changed: {row['profile']} {row['fixture']}")
    return bool(mismatches)


def summary(rows):
    """A compact view of the two lines in every picture, including animation phases."""
    lines = ["case phase " + " ".join(f"{scale}x(page,box)" for scale in rows[0]["samples"])]
    for row in rows:
        for phase in next(iter(row["samples"].values())):
            values = []
            for frames in row["samples"].values():
                modes = {line["role"]: line["smoothing"] for line in frames[phase]["lines"]}
                values.append(f"{modes['control']},{modes['subject']}")
            lines.append(" ".join([row["name"], phase, *values]))
    return "\n".join(lines) + "\n"


def compact(result):
    """Intern identical line measurements and whole frames, including RGBA hashes."""
    lines, frames = [], []
    cases = []
    for case in result["cases"]:
        samples = {}
        for scale, phases in case["samples"].items():
            samples[scale] = {}
            for phase, frame in phases.items():
                indices = []
                for line in frame["lines"]:
                    if line not in lines:
                        lines.append(line)
                    indices.append(lines.index(line))
                entry = {**frame, "lines": indices}
                if entry not in frames:
                    frames.append(entry)
                samples[scale][phase] = frames.index(entry)
        cases.append({**case, "samples": samples})
    return {**result, "cases": cases, "frames": frames, "lines": lines}


def write_fixture(path, result):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(compact(result), separators=(",", ":")) + "\n",
                    encoding="utf-8", newline="\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chrome", type=Path, default=harness.DEFAULT_CHROME)
    parser.add_argument("--results-dir", type=Path, default=ROOT / "out/popup-text")
    parser.add_argument("--components", action="store_true")
    parser.add_argument("--coverage", action="store_true", help="probe partial and nested coverage")
    parser.add_argument("--check", type=Path, help="compare the probes with a prior capture")
    args = parser.parse_args()
    output = args.results_dir / "chromium-linux.json"
    if args.check and args.check.resolve() == output.resolve():
        parser.error("choose a separate --results-dir for a recapture")
    version = harness.chromium_version(args.chrome)
    if version != harness.EXPECTED_CHROMIUM:
        raise SystemExit(f"expected {harness.EXPECTED_CHROMIUM}, found {version}")
    profiles = harness.census_profiles()
    rows = list(cases(args.coverage))
    with tempfile.TemporaryDirectory(prefix="div-popup-text-") as folder:
        scratch = Path(folder)
        for row in rows:
            (scratch / f"{row['name']}.html").write_text(document(row), encoding="utf-8")
            row["samples"] = {}
        for p in profiles:
            scale = f"{p.device_scale:g}"
            profile = harness.Profile(p.name, *VIEWPORT, p.device_scale)
            with harness.chromium_page(args.chrome, profile) as client:
                client.command("Emulation.setDeviceMetricsOverride", harness.viewport_override(profile))
                for row in rows:
                    page = scratch / f"{row['name']}.html"
                    row["samples"][scale] = probe(client, profile, page, row, args.results_dir / scale)
            print(f"{scale}x: {len(rows)} probes", flush=True)
        result = {
            "schema": "div-popup-text-v1", "platform": "linux",
            "chromium": {"version": version, "binary_sha256": harness.sha256_file(args.chrome),
                         "font_profile": harness.FONT_PROFILE},
            "geist_sha256": harness.sha256_file(FONT), "viewport": VIEWPORT,
            "css": CSS, "cases": rows,
        }
        write_fixture(output, result)
        (args.results_dir / "summary.txt").write_text(summary(rows), encoding="utf-8")
        if args.check and output.read_bytes() != args.check.read_bytes():
            raise SystemExit(f"recapture differs from {args.check}")
        if args.components and components(args, scratch, profiles):
            return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
