#!/usr/bin/env python3
"""Capture pinned Chromium 147's scroll snapping to fractional and transformed snap areas.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_snap_geometry_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300,
at device scales 1 and 1.25 (real zoom, `--force-device-scale-factor`),
through `scaled_capture.Browser`. There is no text. The scroller `#sc` is
200x150 px at the viewport origin with `overflow: auto`,
`scrollbar-width: none`, `tabindex=0` and a 2000 px tall relatively
positioned content box; the snap areas `#a0`... are absolutely positioned
in it, 200 px wide.

Area sets (`AREAS`): fractional tops (100.3, 250.5, 400.7, 600.25,
800.75 px) aligned `start`, `center` and `end`; whole-pixel areas under
`transform: scale(1.5)` (about the centre and about the top left) and
`translateY(0.5px)`; fractional areas with a fractional `scroll-padding`
and `scroll-margin`. Each set runs with `scroll-snap-type: y mandatory` and
`y proximity`.

For each start in `STARTS` the page calls `#sc.scrollTo({top: start})`
(instant), waits two animation frames and records `scrollTop`; then, with
`#sc` focused (`focus({preventScroll: true})`), the script sends Page Down
twice and then Page Up as CDP `Input.dispatchKeyEvent` (`rawKeyDown` and
`keyUp`, virtual key 34 / 33), and after each key waits until `scrollTop`
has not changed for 20 animation frames (keyboard scrolls and snaps
animate), then records `scrollTop`. Each set also records every area's
`getBoundingClientRect()` top and height at `scrollTop` 0, and the
scroller's `scrollHeight` and `clientHeight`.

`keyboard-scroll-v1` uses real platform key input on scrollers without
snapping. The capture runs twice, each run with fresh browsers, and the two
runs must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import scaled_capture  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/snap-geometry-v1/chromium-linux.json"
WIDTH, HEIGHT = 400, 300
SCALES = (1.0, 1.25)
STARTS = (0, 0.4, 99.7, 175.5, 260.25, 333.3, 512.6)
SNAP_TYPES = ("y mandatory", "y proximity")
KEYS = (("PageDown", 34), ("PageDown", 34), ("PageUp", 33))

PAGE = """<!doctype html><meta charset=utf-8><style>
html, body { margin: 0 }
#sc { position: absolute; left: 0; top: 0; width: 200px; height: 150px; overflow: auto;
      scrollbar-width: none; outline: none }
#content { position: relative; height: 2000px }
#content div { position: absolute; left: 0; width: 200px; background: rgba(0, 0, 0, 0.2) }
</style><body><div id=sc tabindex=0><div id=content></div></div><script>
const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
const settle = () => frame().then(frame);
const sc = document.getElementById('sc');
window.setup = async (html, style) => {
  sc.scrollTop = 0;
  sc.setAttribute('style', style);
  document.getElementById('content').innerHTML = html;
  await settle();
  sc.scrollTop = 0;
  await settle();
  const areas = {};
  for (const e of document.querySelectorAll('#content [id]')) {
    const r = e.getBoundingClientRect();
    areas[e.id] = [r.top, r.height];
  }
  return {areas, scroll_height: sc.scrollHeight, client_height: sc.clientHeight,
          top: sc.scrollTop};
};
window.start = async top => {
  sc.scrollTo({top});
  await settle();
  sc.focus({preventScroll: true});
  await settle();
  return [sc.scrollTop, document.activeElement === sc];
};
window.stable = async () => {
  let last = sc.scrollTop, same = 0;
  for (let i = 0; i < 600 && same < 20; i++) {
    await frame();
    if (sc.scrollTop === last) same++; else { same = 0; last = sc.scrollTop; }
  }
  if (same < 20) throw new Error('scrollTop did not settle');
  return last;
};
</script>"""

FRACTIONAL_TOPS = ("100.3", "250.5", "400.7", "600.25", "800.75")


def areas(tops, style: str) -> str:
    return "".join(f'<div id=a{i} style="top:{top}px;height:50px;{style}"></div>'
                   for i, top in enumerate(tops))


AREAS = {
    "fractional-start": ("", areas(FRACTIONAL_TOPS, "scroll-snap-align:start")),
    "fractional-center": ("", areas(FRACTIONAL_TOPS, "scroll-snap-align:center")),
    "fractional-end": ("", areas(FRACTIONAL_TOPS, "scroll-snap-align:end")),
    "fractional-height": ("", "".join(
        f'<div id=a{i} style="top:{100 + 200 * i}px;height:{h}px;scroll-snap-align:center">'
        "</div>" for i, h in enumerate(("40.3", "40.5", "40.7")))),
    "scale-center-origin": ("", areas(("100", "300", "500"),
                                      "scroll-snap-align:start;transform:scale(1.5)")),
    "scale-top-left-origin": ("", areas(("100", "300", "500"),
                                        "scroll-snap-align:start;transform:scale(1.5);"
                                        "transform-origin:0 0")),
    "scale-end": ("", areas(("100", "300", "500"), "scroll-snap-align:end;transform:scale(1.5)")),
    "translate-half": ("", areas(("100", "300", "500"),
                                 "scroll-snap-align:start;transform:translateY(0.5px)")),
    "translate-half-fractional": ("", areas(FRACTIONAL_TOPS,
                                            "scroll-snap-align:start;"
                                            "transform:translateY(0.5px)")),
    "scroll-padding": ("scroll-padding-top:10.5px", areas(FRACTIONAL_TOPS,
                                                          "scroll-snap-align:start")),
    "scroll-margin": ("", areas(FRACTIONAL_TOPS, "scroll-snap-align:start;scroll-margin-top:0.3px")),
}


def key_event(browser, kind: str, key: str, code: int) -> None:
    event = {"type": kind, "key": key, "code": key, "windowsVirtualKeyCode": code,
             "nativeVirtualKeyCode": code}
    browser.command("Input.dispatchKeyEvent", event)


def capture(chrome: Path, directory: Path) -> dict:
    page = directory / "page.html"
    page.write_text(PAGE, encoding="utf-8")
    result = {}
    for scale in SCALES:
        with scaled_capture.Browser(chrome, WIDTH, HEIGHT, scale) as browser:
            browser.load(page)
            browser.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
            sets = {}
            for name, (extra, html) in AREAS.items():
                for snap in SNAP_TYPES:
                    style = f"scroll-snap-type:{snap};{extra}"
                    record = browser.evaluate(f"setup({json.dumps(html)}, {json.dumps(style)})")
                    runs = []
                    for start in STARTS:
                        top, focused = browser.evaluate(f"start({start})")
                        if not focused:
                            raise RuntimeError("#sc did not take focus")
                        steps = []
                        for key, code in KEYS:
                            key_event(browser, "rawKeyDown", key, code)
                            key_event(browser, "keyUp", key, code)
                            steps.append([key, browser.evaluate("stable()")])
                        runs.append({"start": start, "scroll_to": top, "keys": steps})
                    record["runs"] = runs
                    sets[f"{name} | {snap}"] = record
            result[f"{scale:g}"] = sets
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    scales = scaled_capture.run_twice(lambda directory: capture(args.chrome, directory))
    document = {
        "chromium": scaled_capture.CHROMIUM_VERSION,
        "platform": "linux",
        "sha256": {"chrome": scaled_capture.sha256(args.chrome)},
        "method": "headless CDP at 400x300, --force-device-scale-factor above 1, no network; "
                  "#sc's style = scroll-snap-type plus the set's extra style, #content's "
                  "innerHTML = the set's areas; scrollTo({top: start}) then Page Down, Page Down, "
                  "Page Up as CDP Input.dispatchKeyEvent (rawKeyDown + keyUp) with #sc focused",
        "page": PAGE,
        "record": "per set: areas = {id: [getBoundingClientRect top, height]} at scrollTop 0; "
                  "scroll_height, client_height; runs = [{start, scroll_to: scrollTop after "
                  "scrollTo, keys: [[key, scrollTop once settled]]}]",
        "sets": {name: {"extra_style": extra, "html": html} for name, (extra, html) in AREAS.items()},
        "scales": scales,
    }
    scaled_capture.write_fixture(args.output, document)
    count = len(AREAS) * len(SNAP_TYPES) * len(STARTS)
    print(f"wrote {args.output} ({count} runs x {len(SCALES)} scales)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
