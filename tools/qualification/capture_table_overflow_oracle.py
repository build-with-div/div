#!/usr/bin/env python3
"""Capture `overflow` on table boxes in pinned Chromium 147.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_table_overflow_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300
and 1x, through the browser of the offset-metrics capture. Each case is a
`display` value of the target (`#t`) and an `overflow` pair, declared as
`overflow: X Y`. The target sits in the markup of `STRUCTURES` (a table
part sits inside the parents it needs) at the top left of the page, at
100px by 50px where the display sizes it; inside it a `#tail` box is
relatively offset by 200px to the right and 200px down, so it overflows
the target without growing it. The page records:

- `computed`: `getComputedStyle(#t).overflowX` and `overflowY`;
- `rect`: the target's `getBoundingClientRect()` as [x, y, width, height];
- `client` and `scroll`: `clientWidth`, `clientHeight`, `scrollWidth`,
  `scrollHeight`;
- `scroll_set`: `scrollTop` and `scrollLeft` read back after setting both
  to 20;
- `hit`: the id of `document.elementFromPoint` at the centre of `#tail`
  (after resetting the scroll offsets to 0), which shows whether the
  target clips the overflow for hit testing.

Each case is rendered alone, by replacing the page's content. Block and
`<table>` element cases are controls. The capture runs twice and the two
runs must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/table-overflow-v1/chromium-linux.json"

TAIL = '<div id=tail style="position: relative; left: 200px; top: 200px; width: 40px; height: 20px"></div>'
SIZE = "width: 100px; height: 50px"

# Markup per display; `{s}` is the target's style.
STRUCTURES = {
    "block": f'<div id=t style="display: block; {SIZE}; {{s}}">{TAIL}</div>',
    "table": f'<div id=t style="display: table; {SIZE}; {{s}}">{TAIL}</div>',
    "inline-table": f'<div id=t style="display: inline-table; {SIZE}; {{s}}">{TAIL}</div>',
    "table-row": ('<div style="display: table"><div id=t style="display: table-row; {s}">'
                  f'<div style="display: table-cell; {SIZE}">{TAIL}</div></div></div>'),
    "table-row-group": ('<div style="display: table"><div id=t style="display: table-row-group; {s}">'
                        f'<div style="display: table-row"><div style="display: table-cell; {SIZE}">{TAIL}'
                        '</div></div></div></div>'),
    "table-cell": ('<div style="display: table"><div id=t style="display: table-cell; '
                   f'{SIZE}; {{s}}">{TAIL}</div></div>'),
    "table-element": (f'<table id=t style="{SIZE}; border-spacing: 0; {{s}}"><tr><td style="padding: 0">'
                      f'{TAIL}</td></tr></table>'),
    "td-element": (f'<table style="border-spacing: 0"><tr><td id=t style="padding: 0; {SIZE}; {{s}}">'
                   f'{TAIL}</td></tr></table>'),
}

PAIRS = ["visible visible", "hidden hidden", "hidden visible", "scroll scroll", "auto auto", "clip clip",
         "hidden clip", "scroll hidden", "visible hidden", "clip visible", "visible clip", "auto visible"]

PAGE = """<!doctype html><meta charset=utf-8><style>
body { margin: 0 } #slot { position: absolute; left: 0; top: 0 }
</style><body><div id=slot></div><script>
window.measure = (markup) => {
  const slot = document.getElementById('slot');
  slot.innerHTML = markup;
  const t = document.getElementById('t'), tail = document.getElementById('tail');
  const s = getComputedStyle(t);
  const r = t.getBoundingClientRect();
  const out = {
    computed: [s.overflowX, s.overflowY],
    rect: [r.x, r.y, r.width, r.height],
    client: [t.clientWidth, t.clientHeight],
    scroll: [t.scrollWidth, t.scrollHeight],
  };
  t.scrollTop = 20; t.scrollLeft = 20;
  out.scroll_set = [t.scrollTop, t.scrollLeft];
  t.scrollTop = 0; t.scrollLeft = 0;
  const q = tail.getBoundingClientRect();
  const hit = document.elementFromPoint(q.x + q.width / 2, q.y + q.height / 2);
  out.hit = hit ? (hit.id || hit.tagName.toLowerCase()) : null;
  return out;
};
</script>"""


def cases() -> list[tuple[str, str, str]]:
    found = []
    for display, markup in STRUCTURES.items():
        for pair in PAIRS:
            found.append((display, pair, markup.replace("{s}", f"overflow: {pair}")))
    return found


def capture(chrome: Path, directory: Path, all_cases) -> list:
    path = directory / "page.html"
    path.write_text(PAGE, encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(path)
        return [browser.evaluate(f"measure({json.dumps(markup)})") for _d, _p, markup in all_cases]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    all_cases = cases()
    with tempfile.TemporaryDirectory(prefix="div-table-overflow-") as directory:
        first = capture(args.chrome, Path(directory), all_cases)
        second = capture(args.chrome, Path(directory), all_cases)
    if first != second:
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network; each case's markup "
                  "replaces the content of an absolutely positioned slot at the top left",
        "page": PAGE,
        "record": "computed: overflowX, overflowY; rect: target border box [x, y, w, h]; client: "
                  "[clientWidth, clientHeight]; scroll: [scrollWidth, scrollHeight]; scroll_set: "
                  "[scrollTop, scrollLeft] after setting both to 20; hit: elementFromPoint id (or "
                  "tag) at the centre of #tail with scroll offsets reset to 0",
        "results": [{"display": d, "overflow": p, "markup": m, **r}
                    for (d, p, m), r in zip(all_cases, first)],
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output} ({len(all_cases)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
