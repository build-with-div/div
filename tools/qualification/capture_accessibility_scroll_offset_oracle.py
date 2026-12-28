#!/usr/bin/env python3
"""Capture how pinned Chromium 147 reads back fractional and negative scroll offsets.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_accessibility_scroll_offset_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300,
at device scales 1 and 1.25 (real zoom, `--force-device-scale-factor`),
through `scaled_capture.Browser`. There is no input and no text.

Scrollers (`SCROLLERS`), each 200x150 px with 1000x1000 px of content at
the viewport origin: `overflow: scroll` with classic scrollbars, the same
with `scrollbar-width: none`, `direction: rtl` (scrollLeft runs from
negative to 0), `writing-mode: vertical-rl` and `vertical-lr`, and the root
scroller (`document.scrollingElement`, the body holding 1000x1000 px).

For each value in `VALUES` the page sets `scrollLeft` and `scrollTop` to it
(three ways: the two properties, `scrollTo(x, y)`, and `scrollBy` from 0),
and records the `[scrollLeft, scrollTop]` read back at once and again after
two animation frames, exactly as the properties return them (no rounding
by the script).

Accessibility: after each property set the script asks CDP for the
scroller's accessibility node (`Accessibility.getPartialAXTree` on its DOM
node, and the root web area from `Accessibility.getFullAXTree`) and records
the names of the node's properties. Chromium 147's CDP accessibility model
has no scroll position properties (no `scrollX`/`scrollY` or similar) and no
scroll actions; the capture records the property names so that absence is
pinned, and fails if any name contains "scroll".

The capture runs twice, each run with fresh browsers, and the two runs must
match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import scaled_capture  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/accessibility-scroll-offset-v1/chromium-linux.json"
WIDTH, HEIGHT = 400, 300
SCALES = (1.0, 1.25)
VALUES = (0, 0.3, 0.4, 0.5, 0.6, 0.7, 1.5, 10.3, 10.5, 10.7, 99.49, 99.5, 99.51, -0.3, -0.5,
          -0.7, -5, -10.5, -1e9, 1e9)
BOX = "position:absolute;left:0;top:0;width:200px;height:150px;overflow:scroll"
SCROLLERS = {
    "classic": BOX,
    "no-scrollbar": BOX + ";scrollbar-width:none",
    "rtl": BOX + ";direction:rtl",
    "vertical-rl": BOX + ";writing-mode:vertical-rl",
    "vertical-lr": BOX + ";writing-mode:vertical-lr",
    "root": None,
}

PAGE = """<!doctype html><meta charset=utf-8><style>
html, body { margin: 0 }
#content { width: 1000px; height: 1000px; background: linear-gradient(green, blue) }
</style><body><script>
const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
const settle = () => frame().then(frame);
let target = null;
window.setup = async style => {
  document.body.textContent = '';
  if (style === null) {
    const c = document.createElement('div'); c.id = 'content';
    document.body.append(c);
    target = document.scrollingElement;
  } else {
    target = document.createElement('div'); target.id = 'sc';
    target.setAttribute('style', style);
    const c = document.createElement('div'); c.id = 'content';
    target.append(c);
    document.body.append(target);
  }
  await settle();
  return {client: [target.clientWidth, target.clientHeight],
          scroll: [target.scrollWidth, target.scrollHeight]};
};
const read = () => [target.scrollLeft, target.scrollTop];
window.set = async (how, v) => {
  target.scrollLeft = 0; target.scrollTop = 0;
  await settle();
  if (how === 'properties') { target.scrollLeft = v; target.scrollTop = v; }
  else if (how === 'scrollTo') target.scrollTo(v, v);
  else if (how === 'scrollBy') target.scrollBy(v, v);
  const immediate = read();
  await settle();
  return [immediate, read()];
};
</script>"""

WAYS = ("properties", "scrollTo", "scrollBy")


def ax_property_names(browser, root: bool) -> list:
    if root:
        nodes = browser.command("Accessibility.getFullAXTree")["nodes"]
        node = next(n for n in nodes if n.get("role", {}).get("value") == "RootWebArea")
    else:
        document = browser.command("DOM.getDocument", {"depth": 0})
        found = browser.command("DOM.querySelector",
                                {"nodeId": document["root"]["nodeId"], "selector": "#sc"})
        nodes = browser.command("Accessibility.getPartialAXTree",
                                {"nodeId": found["nodeId"], "fetchRelatives": False})["nodes"]
        node = nodes[0]
    names = sorted(p["name"] for p in node.get("properties", []))
    if any("scroll" in name.lower() for name in names):
        raise RuntimeError(f"accessibility node now has scroll properties: {names}")
    return [node.get("role", {}).get("value"), names]


def capture(chrome: Path, directory: Path) -> dict:
    page = directory / "page.html"
    page.write_text(PAGE, encoding="utf-8")
    result = {}
    for scale in SCALES:
        with scaled_capture.Browser(chrome, WIDTH, HEIGHT, scale) as browser:
            browser.load(page)
            browser.command("Accessibility.enable")
            scrollers = {}
            for name, style in SCROLLERS.items():
                record = browser.evaluate(f"setup({json.dumps(style)})")
                reads, ax = {}, set()
                for how in WAYS:
                    rows = []
                    for value in VALUES:
                        immediate, settled = browser.evaluate(f"set('{how}', {json.dumps(value)})")
                        rows.append([value, immediate, settled])
                        if how == "properties":
                            ax.add(json.dumps(ax_property_names(browser, style is None)))
                    reads[how] = rows
                record["reads"] = reads
                record["ax"] = [json.loads(entry) for entry in sorted(ax)]
                scrollers[name] = record
            result[f"{scale:g}"] = scrollers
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
        "method": "headless CDP at 400x300, --force-device-scale-factor above 1, no input, no "
                  "network; each scroller is reset to 0, 0, set by one way, read at once and "
                  "after two animation frames",
        "page": PAGE,
        "scrollers": SCROLLERS,
        "record": "per scroller: client, scroll sizes; reads[way] = [[value set, [scrollLeft, "
                  "scrollTop] read at once, the same after two frames]]; ax = distinct [role, "
                  "sorted CDP accessibility property names] of the scroller's node seen after "
                  "the property sets (CDP exposes no scroll position or scroll action)",
        "scales": scales,
    }
    scaled_capture.write_fixture(args.output, document)
    count = len(SCROLLERS) * len(WAYS) * len(VALUES)
    print(f"wrote {args.output} ({count} reads x {len(SCALES)} scales)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
