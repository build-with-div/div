"""Record how pinned Chromium 147 runs scroll timelines, `@starting-style`,
`clip`, the `rect()` and `xywh()` shapes of `clip-path`, and animations of
transforms, filters, shapes, positions and grid tracks.

`tests/fidelity/fixtures/visual-effects-v1/cases.json` holds the cases:

- `syntax`: declarations, and whether `CSS.supports` takes each;
- `timelines`: a sheet, elements as `[id, parent]`, and scroll offsets of
  `#s`, some with a class for `#t` at each; the computed width of `#t` is read
  at each;
- `starting`: a sheet, elements and steps; a step sets a class or reads the
  opacity and width of `#t` with every effect paused at a time in
  milliseconds after it began;
- `clips`: a sheet for one element `#t`; for each pixel of a 100 by 100 area,
  whether `document.elementFromPoint` finds `#t` at its corner, as the runs
  of `[x, y, width]`; and the picture of that area, as `[count, color]`
  runs of its pixels in reading order;
- `motion`: a property and two values; its computed value at a quarter, half
  and three quarters of a linear animation between them, and whether a change
  from one to the other starts a transition;
- `tracks`: a sheet and elements; the boxes of the children of the grid `#t`
  at the same three times, as `[x, y, width, height]`;
- `popovers`: a sheet for the popover `#t` and the later element `#c` on top
  of it; a step shows or hides the popover, or reads, as in `starting`, the
  opacity and `overlay` of `#t`, and the element and the color at its middle.

The capture needs no input. Run it in a network namespace whose only
interface is loopback, which CDP needs: `unshare --user --map-root-user
--net`, then bring `lo` up. It runs twice, and both runs must match. The test
`crates/divui/tests/visual_effects_oracle.rs` reads the JSON.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import io
import json
from pathlib import Path
import sys
import tempfile

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).resolve().parent))

import capture_css_animations_oracle as animations  # noqa: E402
import capture_offset_metrics_oracle as offsets  # noqa: E402

FIXTURE = ROOT / "tests/fidelity/fixtures/visual-effects-v1"

# A width without an effect does not depend on the window.
PAGE = "body{margin:0;width:400px}"

FRAMES = "const frames = async () => { for (let i = 0; i < 3; i++) await new Promise(requestAnimationFrame); };"

TIMELINES = """
(async () => {
  %s
  const out = [];
  const s = document.getElementById('s'), t = document.getElementById('t');
  for (const [index, offset] of @CASE@.offsets.entries()) {
    if (@CASE@.classes) t.className = @CASE@.classes[index];
    s.scrollTop = offset;
    await frames();
    out.push([s.scrollTop, getComputedStyle(t).width]);
  }
  return out;
})()
""" % FRAMES

STARTING = """
(async () => {
  %s
  const out = [];
  const read = (time) => {
    for (const effect of document.getAnimations()) {
      effect.pause();
      const end = effect.effect.getComputedTiming().endTime;
      if (time >= end) effect.finish(); else effect.currentTime = time;
    }
    const style = getComputedStyle(document.getElementById('t'));
    out.push([style.opacity, style.width]);
  };
  // Out of the page and back: the first read sees a first style.
  const page = document.body.firstElementChild;
  page.remove();
  await frames();
  document.body.append(page);
  for (const step of @CASE@.steps) {
    if (step[0] === 'class') document.getElementById(step[1]).className = step[2];
    else read(step[1]);
  }
  return out;
})()
""" % FRAMES

CLIPS = """
(() => {
  const runs = [];
  for (let y = 0; y < 100; y++) {
    for (let x = 0; x < 100; x++) {
      const element = document.elementFromPoint(x, y);
      if (!element || element.id !== 't') continue;
      const last = runs[runs.length - 1];
      if (last && last[1] === y && last[0] + last[2] === x) last[2]++;
      else runs.push([x, y, 1]);
    }
  }
  return runs;
})()
"""


MOTION = """
(() => @CASE@.map(([property, from, to]) => {
  const t = document.getElementById('t');
  const sheet = document.createElement('style');
  sheet.textContent = `@keyframes k { from { ${property}: ${from} } to { ${property}: ${to} } }`;
  document.head.append(sheet);
  t.style.transition = 'none';
  t.style.animation = 'k 1s linear both paused';
  const values = [250, 500, 750].map((time) => {
    t.getAnimations()[0].currentTime = time;
    return getComputedStyle(t).getPropertyValue(property);
  });
  t.style.animation = 'none';
  sheet.remove();
  t.style.setProperty(property, from);
  getComputedStyle(t).getPropertyValue(property);
  t.style.transition = 'all 1s linear';
  t.style.setProperty(property, to);
  getComputedStyle(t).getPropertyValue(property);
  const starts = t.getAnimations().length > 0;
  t.style.transition = 'none';
  t.style.removeProperty(property);
  getComputedStyle(t).getPropertyValue(property);
  return [property, from, to, values, starts];
}))()
"""

TRACKS = """
(() => {
  const t = document.getElementById('t');
  return [250, 500, 750].map((time) => {
    t.getAnimations()[0].currentTime = time;
    return [...t.children].map((child) => {
      const box = child.getBoundingClientRect();
      return [box.x, box.y, box.width, box.height];
    });
  });
})()
"""

POPOVERS = """
(async () => {
  %s
  const t = document.getElementById('t'), step = @STEP@;
  if (!t.popover) {
    t.popover = 'manual';
    getComputedStyle(t).opacity;
  }
  if (step[0] === 'show') return t.showPopover();
  if (step[0] === 'hide') return t.hidePopover();
  getComputedStyle(t).opacity;
  for (const effect of document.getAnimations()) {
    effect.pause();
    const end = effect.effect.getComputedTiming().endTime;
    if (step[1] >= end) effect.finish(); else effect.currentTime = step[1];
  }
  // The picture shows a paused opacity once the pause has taken effect.
  await Promise.all(document.getAnimations().map((effect) => effect.ready));
  await frames();
  const top = document.elementFromPoint(50, 50), style = getComputedStyle(t);
  return [style.opacity, style.overlay, top ? top.id : null];
})()
""" % FRAMES


def color_at(browser, x: int, y: int) -> str:
    return bytes(screenshot(browser).getpixel((x, y))).hex()


def popover(browser, steps: list) -> list:
    """What the steps of a popover case read, each with the color painted at
    the middle of the popover."""
    out = []
    for step in steps:
        script = POPOVERS.replace("@STEP@", json.dumps(step))
        values = browser.evaluate(script, await_promise=True)
        if step[0] == "read":
            # A compositor may have drawn a first frame of its own by the time
            # an effect is paused at its start, so that picture is not kept.
            color = color_at(browser, 50, 50) if step[1] else None
            out.append([*values, color])
    return out


def screenshot(browser) -> Image.Image:
    """The first 100 by 100 pixels of the page."""
    shot = browser.client.command("Page.captureScreenshot", {
        "format": "png", "fromSurface": True,
        "clip": {"x": 0, "y": 0, "width": 100, "height": 100, "scale": 1},
    })
    return Image.open(io.BytesIO(base64.b64decode(shot["data"]))).convert("RGB")


def picture(browser) -> list:
    """The pixels of the area that `clips` looks at."""
    data = screenshot(browser).tobytes()
    runs: list = []
    for color in (data[start:start + 3].hex() for start in range(0, len(data), 3)):
        if runs and runs[-1][1] == color:
            runs[-1][0] += 1
        else:
            runs.append([1, color])
    return runs


def capture(chrome: Path, directory: Path, cases: dict) -> dict:
    out: dict = {}
    with offsets.LinuxChrome(chrome) as browser:
        syntax = cases["syntax"]
        valid = browser.evaluate(f"{json.dumps(syntax)}.map(([p, v]) => CSS.supports(p, v))")
        out["syntax"] = [[p, v, ok] for (p, v), ok in zip(syntax, valid, strict=True)]
        page = directory / "motion.html"
        page.write_text(
            f"<!DOCTYPE html><html><head><style>{PAGE}</style></head>"
            '<body><div id="t"></div></body></html>',
            encoding="utf-8",
        )
        browser.load(page)
        out["motion"] = browser.evaluate(MOTION.replace("@CASE@", json.dumps(cases["motion"])))
        out["pictures"] = {}
        cover = [["t", None], ["c", None]]
        for group, script in (
            ("timelines", TIMELINES), ("starting", STARTING), ("clips", CLIPS),
            ("tracks", TRACKS), ("popovers", None),
        ):
            out[group] = {}
            for name, test in cases[group].items():
                page = directory / f"{group}-{name}.html"
                html = animations.body(test.get("nodes", cover if group == "popovers" else [["t", None]]))
                page.write_text(
                    f"<!DOCTYPE html><html><head><style>{PAGE}{test['css']}</style></head>"
                    f"<body>{html}</body></html>",
                    encoding="utf-8",
                )
                browser.load(page)
                if group == "popovers":
                    out[group][name] = popover(browser, test["steps"])
                    continue
                out[group][name] = browser.evaluate(
                    script.replace("@CASE@", json.dumps(test)), await_promise=True
                )
                if group == "clips":
                    out["pictures"][name] = picture(browser)
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE / "chromium-linux.json")
    args = parser.parse_args()
    source = (FIXTURE / "cases.json").read_bytes()
    cases = json.loads(source)
    with tempfile.TemporaryDirectory(prefix="div-visual-effects-") as directory:
        first = capture(args.chrome, Path(directory), cases)
        second = capture(args.chrome, Path(directory), cases)
    if first != second:
        for group in first:
            if first[group] != second[group]:
                print(group, first[group], second[group], file=sys.stderr)
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "chrome_sha256": hashlib.sha256(args.chrome.read_bytes()).hexdigest(),
        "platform": "linux",
        "inputs": {"cases.json": hashlib.sha256(source).hexdigest()},
        **first,
    }
    args.output.write_text(json.dumps(document, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(", ".join(f"{len(first[group])} {group}" for group in first))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
