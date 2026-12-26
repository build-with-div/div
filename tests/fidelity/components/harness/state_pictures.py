#!/usr/bin/env python3
"""Compare Div components with shadcn/ui while hovered, focused, pressed or
disabled, in pinned Chromium.

    state_pictures.py --renderer PATH --evidence tests/fidelity/components/evidence/states-v1.json

`tests/fidelity/components/states.json` lists the pictures: a reference page
and the input that puts it into a state. The same input goes to the page in
Chromium (real pointer and key events over the DevTools protocol) and to the
`div-components-render states` fixture, and the two pictures are compared
pixel for pixel once the state has settled: Div runs its transitions to their
end, and the page in Chromium has them switched off. Every fixture is also compared
at rest, so a difference that the state adds can be told from one that was
there before.

Each row records what helps to name a difference, and nothing in it is a
tolerance: `outside_text_pixels` counts the differing pixels outside the
boxes of the page's text (the content box of a text field), and
`chromium_changes` says whether the state changes Chromium's own picture.
A page counts as reached only if the target element matches the state's
pseudo-class in Chromium.

It runs where `reference_harness.py` runs, and shares its profiles, fonts and
browser set-up. The popup pages were built on a GitHub runner
(`reference/popup-pages`); their digests are checked before use.
"""

from __future__ import annotations

import argparse
import base64
import concurrent.futures
import datetime
import io
import json
import math
import subprocess
import tempfile
import time
import urllib.request
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw

import reference_harness as harness

ROOT = harness.ROOT
STATES = ROOT / "tests/fidelity/components/states.json"
STATES_SCHEMA = "div-components-states-v1"
RESULTS_SCHEMA = "div-components-state-results-v1"
THEMES = ("light", "dark")

# Resolves once the fonts are loaded and nothing is animated.
SETTLE_SCRIPT = r"""
new Promise(resolve => {
  const frames = then => requestAnimationFrame(() => requestAnimationFrame(then));
  const settle = () => {
    const running = document.getAnimations();
    if (!running.length) return resolve(true);
    Promise.allSettled(running.map(a => a.finished)).then(() => frames(settle));
  };
  const loaded = () => document.fonts.ready.then(() => setTimeout(() => frames(settle), 0));
  if (document.readyState === 'complete') loaded();
  else addEventListener('load', loaded, {once: true});
})
"""

# The slotted elements by name, as TRACE_SNAPSHOT_SCRIPT names them.
FIND_SCRIPT = r"""
(name => {
  const [slot, index] = name.split('#');
  return document.body.querySelectorAll(`[data-slot="${slot}"]`)[Number(index)];
})
"""

# The boxes that hold text, in CSS px: every line box of every text node,
# and the content box of each text field.
TEXT_BOXES_SCRIPT = r"""
(() => {
  const boxes = [];
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (walker.nextNode()) {
    const range = document.createRange();
    range.selectNodeContents(walker.currentNode);
    for (const r of range.getClientRects()) boxes.push([r.x, r.y, r.right, r.bottom]);
  }
  for (const field of document.querySelectorAll('input:not([type=checkbox]), textarea')) {
    const r = field.getBoundingClientRect(), s = getComputedStyle(field);
    const inset = side => parseFloat(s[`border${side}Width`]) + parseFloat(s[`padding${side}`]);
    boxes.push([r.x + inset('Left'), r.y + inset('Top'), r.right - inset('Right'), r.bottom - inset('Bottom')]);
  }
  return boxes;
})()
"""

# Runs before a page's own content. Chromium shows a state's end at once:
# it re-rasters only what each frame of a transition changes, so the picture
# after one depends on which frames were drawn (4 of 920 pictures differed
# from run to run by a few levels on antialiased edges). Div runs its
# transitions to their end. `dark` is the class the static dark pages have on
# the root element; the live pages are light.
START_SCRIPT = """
(dark => {
  const still = new CSSStyleSheet();
  still.replaceSync('*,*::before,*::after{animation:none!important;transition:none!important}');
  document.adoptedStyleSheets = [still];
  if (dark) new MutationObserver((_, observer) => {
    if (!document.documentElement) return;
    document.documentElement.classList.add('dark');
    observer.disconnect();
  }).observe(document, {childList: true});
})
"""

# What must hold in Chromium for a picture to show its state.
STATE_CHECKS = {
    "hover": "element.matches(':hover')",
    "focus-visible": "document.activeElement.matches(':focus-visible')",
    "pressed": "element.matches(':active')",
    # The pointer is down on a disabled control and nothing has the focus.
    "disabled": "(element.matches(':disabled') && !element.matches(':focus'))",
}


def load_states(path: Path = STATES) -> dict:
    states = json.loads(path.read_text(encoding="utf-8"))
    if states.get("schema") != STATES_SCHEMA:
        raise SystemExit(f"{path} is not {STATES_SCHEMA}")
    return states


def page_file(picture: dict, theme: str, popup_pages: Path) -> Path:
    fixture = picture["fixture"]
    if picture["page"] == "popup":
        return popup_pages / f"{fixture}-{theme}.html"
    if picture["page"] == "live":
        return harness.PAGES / f"trace-{fixture}.html"
    return harness.PAGES / f"{fixture}-{theme}.html"


def png(client) -> bytes:
    result = client.command("Page.captureScreenshot", {
        "format": "png", "fromSurface": True, "captureBeyondViewport": False,
    })
    return base64.b64decode(result["data"], validate=True)


def pixels(data: bytes) -> Image.Image:
    with Image.open(io.BytesIO(data)) as image:
        return image.convert("RGBA")


def stable_picture(client) -> bytes:
    """Two captures in a row that agree byte for byte."""
    previous = png(client)
    for _attempt in range(8):
        current = png(client)
        if current == previous:
            return current
        previous = current
        time.sleep(0.05)
    raise RuntimeError("the page never stood still")


def with_caret(first: Image.Image, second: Image.Image) -> Image.Image:
    """Of two pictures that differ only by a blinking caret, the one that
    shows it: a caret stands out from the pixels just right of it."""
    box = ImageChops.difference(first.convert("RGB"), second.convert("RGB")).getbbox()
    if box is None:
        raise RuntimeError("the two pictures are equal")
    left, top, right, bottom = box

    def contrast(image: Image.Image) -> int:
        beside = (right, top, right + (right - left), bottom)
        difference = ImageChops.difference(
            image.crop(box).convert("RGB"), image.crop(beside).convert("RGB"))
        return sum(value * count for band in range(3)
                   for value, count in enumerate(difference.histogram()[band * 256:band * 256 + 256]))

    shown, hidden = sorted((first, second), key=contrast, reverse=True)
    if contrast(shown) == contrast(hidden):
        raise RuntimeError("no caret to tell the two pictures apart")
    return shown


def caret_picture(client) -> tuple[bytes, bool]:
    """The picture of a focused text field with its caret shown, and whether
    a caret blinks there. The caret is half a second on, half a second off."""
    seen: dict[bytes, bytes] = {}
    order: list[bytes] = []
    end = time.monotonic() + 1.4
    while time.monotonic() < end:
        data = png(client)
        key = pixels(data).tobytes()
        order.append(key)
        seen.setdefault(key, data)
        time.sleep(0.04)
    # A frame caught once between two states is not one of them.
    steady = [key for key in seen if order.count(key) > 1]
    if len(steady) == 1:
        return seen[steady[0]], False
    if len(steady) != 2:
        raise RuntimeError(f"{len(steady)} different pictures of a focused text field")
    first, second = (seen[key] for key in steady)
    shown = with_caret(pixels(first), pixels(second))
    return (first if shown.tobytes() == steady[0] else second), True


def do_step(client, step: dict) -> str | None:
    """Do one step in Chromium; returns the element it is about, if any."""
    if "press" in step:
        for event in harness.chromium_key_events(step):
            client.command("Input.dispatchKeyEvent", event)
        return None
    [(action, name)] = step.items()
    element = f"{FIND_SCRIPT.strip()}({json.dumps(name)})"
    if action == "focus":
        harness.evaluate(client, f"{element}.focus()")
        return name
    x, y = harness.evaluate(client, (
        f"(() => {{ const r = {element}.getBoundingClientRect();"
        " return [r.x + r.width / 2, r.y + r.height / 2]; })()"))
    client.command("Input.dispatchMouseEvent", {"type": "mouseMoved", "x": x, "y": y})
    if action in ("down", "click"):
        client.command("Input.dispatchMouseEvent", {
            "type": "mousePressed", "x": x, "y": y, "button": "left", "buttons": 1, "clickCount": 1})
    if action == "click":
        client.command("Input.dispatchMouseEvent", {
            "type": "mouseReleased", "x": x, "y": y, "button": "left", "buttons": 0, "clickCount": 1})
    if action not in ("hover", "down", "click"):
        raise RuntimeError(f"unknown step {step}")
    return name


def chromium_picture(client, page: Path, profile, theme: str, live: bool, rest_steps: list, picture: dict | None):
    """The page in a picture's state (at rest without one): PNG bytes, the
    text boxes in CSS px and whether a caret blinks."""
    # The pointer waits in the far corner, off every component, with its button up.
    corner = {"x": profile.logical_width - 1, "y": profile.logical_height - 1}
    client.command("Input.dispatchMouseEvent", {"type": "mouseMoved", **corner})
    client.command("Input.dispatchMouseEvent", {
        "type": "mouseReleased", **corner, "button": "left", "buttons": 0, "clickCount": 1})
    client.command("Emulation.setDeviceMetricsOverride", harness.viewport_override(profile))
    client.command("Page.navigate", {"url": "about:blank"})
    dark = live and theme == "dark"
    start = client.command("Page.addScriptToEvaluateOnNewDocument", {
        "source": f"({START_SCRIPT.strip()})({json.dumps(dark)})"})
    client.command("Page.navigate", {"url": "file:" + urllib.request.pathname2url(str(page))})
    if live:
        harness.evaluate(client, harness.TRACE_READY_SCRIPT)
    client.command("Page.removeScriptToEvaluateOnNewDocument", start)
    if not harness.evaluate(client, "document.adoptedStyleSheets.length === 1"
                                    f" && {json.dumps(theme == 'dark')} === document.documentElement.matches('.dark')"):
        raise RuntimeError(f"{page.name}: the page did not start still and {theme}")
    harness.evaluate(client, SETTLE_SCRIPT)
    for step in rest_steps:
        do_step(client, step)
        harness.evaluate(client, harness.TRACE_SETTLE_SCRIPT)
    if picture:
        target = None
        for step in picture["steps"]:
            target = do_step(client, step) or target
            harness.evaluate(client, harness.TRACE_SETTLE_SCRIPT)
        harness.evaluate(client, SETTLE_SCRIPT)
        check = STATE_CHECKS[picture["state"]]
        element = f"{FIND_SCRIPT.strip()}({json.dumps(target)})" if target else "null"
        if not harness.evaluate(client, f"(element => {check})({element})"):
            raise RuntimeError(f"{picture['id']}-{theme}: the page is not in the state {picture['state']}")
    boxes = harness.evaluate(client, TEXT_BOXES_SCRIPT)
    field = harness.evaluate(
        client, "document.activeElement.matches('input:not([type=checkbox]), textarea')")
    if field:
        data, caret = caret_picture(client)
    else:
        data, caret = stable_picture(client), False
    return data, boxes, caret


def agreed_picture(client, *page) -> tuple[bytes, list, bool]:
    """`chromium_picture` from two separate loads that agree pixel for pixel."""
    seen: dict[bytes, tuple[bytes, list, bool]] = {}
    for _attempt in range(6):
        picture = chromium_picture(client, *page)
        key = pixels(picture[0]).tobytes()
        if key in seen:
            return seen[key]
        seen[key] = picture
    raise RuntimeError(f"no two of 6 captures of {page[0].name} agree")


def outside_text(mask: Image.Image, boxes: list, scale: float) -> int:
    """The pixels set in `mask` that no text box touches."""
    rest = mask.copy()
    draw = ImageDraw.Draw(rest)
    for left, top, right, bottom in boxes:
        x0, y0 = math.floor(left * scale), math.floor(top * scale)
        x1, y1 = math.ceil(right * scale) - 1, math.ceil(bottom * scale) - 1
        if x1 >= x0 and y1 >= y0:
            draw.rectangle((x0, y0, x1, y1), fill=0)
    return rest.histogram()[255]


def difference_mask(first: Image.Image, second: Image.Image) -> Image.Image:
    """255 where two pictures of one size differ in any channel."""
    channels = ImageChops.difference(first, second).split()
    mask = channels[0]
    for channel in channels[1:]:
        mask = ImageChops.lighter(mask, channel)
    return mask.point(lambda value: 255 if value else 0)


def run_profile(profile, states: dict, args: argparse.Namespace, popup_pages: Path) -> list[dict]:
    directory = args.results_dir / profile.name
    directory.mkdir(parents=True, exist_ok=True)
    pictures = [p for p in states["pictures"] if not args.picture or p["id"] in args.picture]
    command = [str(args.renderer), "states", str(args.states), str(directory / "div"),
               "--viewport", f"{profile.logical_width}x{profile.logical_height}",
               "--scale", f"{profile.device_scale:g}"]
    for picture in args.picture:
        command += ["--only", picture]
    completed = subprocess.run(
        command, env=harness.pixel_runner.openui_environment(use_real_font=True),
        capture_output=True, text=True, timeout=3600)
    if completed.returncode != 0:
        raise SystemExit(f"{profile.name}: {completed.stderr.strip() or completed.returncode}")

    rows, resting = [], {}
    with harness.chromium_page(args.chrome, profile, states["chromium_flags"]) as client:
        client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})

        def compare(row: dict, name: str, page: Path, picture: dict | None) -> tuple[dict, Path]:
            chromium_png = directory / "chromium" / name
            chromium_png.parent.mkdir(parents=True, exist_ok=True)
            data, boxes, caret = agreed_picture(
                client, page, profile, row["theme"], row["page"] == "live",
                states["rest_steps"].get(row["fixture"], []), picture)
            chromium_png.write_bytes(data)
            openui_png = directory / "div" / name
            row.update(harness.compare_images(chromium_png, openui_png))
            if caret:
                row["caret"] = True
            if row["status"] == "different":
                mask = difference_mask(pixels(data), pixels(openui_png.read_bytes()))
                row["outside_text_pixels"] = outside_text(mask, boxes, profile.device_scale)
                diff_png = directory / "diff" / name
                diff_png.parent.mkdir(parents=True, exist_ok=True)
                mask.save(diff_png)
            return row, chromium_png

        for picture in pictures:
            for theme in THEMES:
                page = page_file(picture, theme, popup_pages)
                base = {"component": picture["component"], "fixture": picture["fixture"],
                        "page": picture["page"], "theme": theme, "profile": profile.name}
                key = (picture["page"], picture["fixture"], theme)
                if key not in resting:
                    row, resting[key] = compare(
                        {"picture": None, "state": "rest", **base},
                        f"rest/{key[0]}/{key[1]}-{theme}.png", page, None)
                    rows.append(row)
                row, chromium_png = compare(
                    {"picture": picture["id"], "state": picture["state"], **base},
                    f"{picture['id']}-{theme}.png", page, picture)
                row["chromium_changes"] = (
                    pixels(chromium_png.read_bytes()).tobytes()
                    != pixels(resting[key].read_bytes()).tobytes())
                rows.append(row)
    return rows


def summarize(rows: list[dict]) -> dict:
    def tally(key: str) -> dict:
        table: dict[str, dict[str, int]] = {}
        for row in rows:
            entry = table.setdefault(str(row[key]), {
                "exact": 0, "text_only": 0, "outside_text": 0, "error": 0})
            entry[verdict(row)] += 1
        return dict(sorted(table.items()))

    return {"comparisons": len(rows),
            **{name: sum(verdict(row) == name for row in rows)
               for name in ("exact", "text_only", "outside_text", "error")},
            "by_component": tally("component"), "by_state": tally("state"),
            "by_profile": tally("profile")}


def verdict(row: dict) -> str:
    if row["status"] != "different":
        return row["status"]
    return "outside_text" if row["outside_text_pixels"] else "text_only"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--chrome", type=Path, default=harness.DEFAULT_CHROME)
    parser.add_argument("--renderer", type=Path, required=True)
    parser.add_argument("--states", type=Path, default=STATES)
    parser.add_argument("--results-dir", type=Path, default=ROOT / "out/component-states")
    parser.add_argument("--evidence", type=Path)
    parser.add_argument("--picture", action="append", default=[])
    parser.add_argument("--profile", action="append", default=[])
    parser.add_argument("--repository-commit",
                        help="commit to record when git cannot run here (a Windows worktree in WSL)")
    args = parser.parse_args(argv)
    args.results_dir = args.results_dir.resolve()
    states = load_states(args.states)
    unknown = set(args.picture) - {picture["id"] for picture in states["pictures"]}
    if unknown:
        raise SystemExit(f"no picture {sorted(unknown)} in {args.states.name}")
    version = harness.chromium_version(args.chrome)
    if version != harness.EXPECTED_CHROMIUM:
        raise SystemExit(f"Chromium {version} is not the pinned {harness.EXPECTED_CHROMIUM}")
    repository = harness.repository_identity(args.repository_commit)
    profiles = [p for p in harness.census_profiles() if not args.profile or p.name in args.profile]
    with tempfile.TemporaryDirectory(prefix="div-popup-pages-") as scratch:
        popup_pages = harness.stage_popup_pages(Path(scratch))
        with concurrent.futures.ThreadPoolExecutor(max_workers=len(profiles)) as pool:
            rows = [row for part in pool.map(
                lambda profile: run_profile(profile, states, args, popup_pages), profiles)
                for row in part]
    evidence = {
        "schema": RESULTS_SCHEMA,
        "measured_on": datetime.date.today().isoformat(),
        "complete": not args.picture and not args.profile,
        "repository": repository,
        "chromium": {"version": version, "binary_sha256": harness.sha256_file(args.chrome),
                     "font_profile": harness.FONT_PROFILE, "flags": states["chromium_flags"]},
        "reference": {
            "states_sha256": harness.sha256_file(args.states),
            "manifest_sha256": harness.sha256_file(harness.MANIFEST),
            "popup_provenance_sha256": harness.sha256_file(harness.POPUP_PAGES / "provenance.json"),
        },
        "openui": {"renderer_sha256": harness.sha256_file(args.renderer),
                   "raster_configuration": harness.RASTER_CONFIGURATION},
        "profiles": [harness.profile_entry(profile) for profile in profiles],
        "summary": summarize(rows),
        "results": rows,
    }
    harness.write_json(args.evidence or args.results_dir / "results.json", evidence)
    summary = evidence["summary"]
    print(f"{summary['exact']}/{summary['comparisons']} exact, {summary['text_only']} differ in text only, "
          f"{summary['outside_text']} differ outside text, {summary['error']} errors")
    for row in rows:
        if verdict(row) in ("outside_text", "error"):
            print(f"  {row['picture'] or 'rest ' + row['fixture']}-{row['theme']} {row['profile']}: "
                  f"{row.get('outside_text_pixels', row.get('error'))} of "
                  f"{row.get('mismatched_pixels')} px outside text, "
                  f"max {row.get('max_channel_delta')}, box {row.get('diff_bbox')}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
