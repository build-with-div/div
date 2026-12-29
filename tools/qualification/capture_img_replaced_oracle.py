#!/usr/bin/env python3
"""Capture when pinned Chromium 147 lays out `<img>` as a replaced box.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_img_replaced_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300
and 1x, through the browser of the offset-metrics capture. Each case is the
attributes of one `<img>` (`SOURCES` x `ALTS` x `SIZES`) under one of the
`STYLES` (inline, or `display: block`). The source is absent, a valid
3x2 data: PNG, a data: URL whose bytes are not an image, or an empty
string; the alt is absent, empty or `Alt text`. Every image is written into
the page, the capture waits until each has fired `load` or `error` (or
has no source), then two more frames, and records:

- `event`: `load`, `error`, `timeout` (none within 5 s), or null without
  a source;
- `rect`: `getBoundingClientRect()` [width, height] with no CSS size;
- `natural`: `naturalWidth`, `naturalHeight`, and `complete`;
- `before_xx` / `after_xx`: the same rect after a class gives the image
  `::before` (or `::after`) `content: "xx"`, so a change in size shows
  that the pseudo-element is rendered;
- `before_block`: the rect after `::before` gets `content: ""; display:
  inline-block; width: 37px; height: 23px`;
- `pseudo_content`: `getComputedStyle(img, '::before').content` under the
  `content: "xx"` class, for reference only.

Text is DejaVu Sans 10px. Each case is measured alone in a slot at the top
left. `image-element-v1` holds `<img>` boxes while loading and for size
attributes and CSS sizes; this fixture adds the generated-content probes and
the alt combinations. The capture runs twice and the two runs must match.
"""

from __future__ import annotations

import argparse
import base64
import json
from pathlib import Path
import struct
import sys
import tempfile
import zlib

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/img-replaced-v1/chromium-linux.json"


def png(width: int, height: int) -> bytes:
    def chunk(kind: bytes, data: bytes) -> bytes:
        return (struct.pack(">I", len(data)) + kind + data
                + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF))
    raw = b"".join(b"\x00" + b"\xff\x00\x00" * width for _ in range(height))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


VALID = "data:image/png;base64," + base64.b64encode(png(3, 2)).decode()
BROKEN = "data:image/png;base64," + base64.b64encode(b"not an image at all").decode()

SOURCES = {"none": None, "valid": VALID, "broken": BROKEN, "empty": ""}
ALTS = {"none": None, "empty": "", "text": "Alt text"}
SIZES = {"none": {}, "attrs": {"width": "30", "height": "20"}, "width-only": {"width": "30"}}
STYLES = {"inline": "", "block": "display: block"}


def cases() -> list[dict]:
    found = []
    for style_name, style in STYLES.items():
        for source_name, source in SOURCES.items():
            for alt_name, alt in ALTS.items():
                for size_name, size in SIZES.items():
                    attributes = {}
                    if source is not None:
                        attributes["src"] = source
                    if alt is not None:
                        attributes["alt"] = alt
                    attributes.update(size)
                    if style:
                        attributes["style"] = style
                    found.append({"source": source_name, "alt": alt_name, "size": size_name,
                                  "style": style_name, "attributes": attributes})
    return found


PAGE = """<!doctype html><meta charset=utf-8><style>
body { margin: 0; font: 10px 'DejaVu Sans' }
.slot { position: absolute; left: 0; top: 0 }
.bxx::before { content: "xx" } .axx::after { content: "xx" }
.bblock::before { content: ""; display: inline-block; width: 37px; height: 23px }
</style><body><script>
window.build = (cases) => {
  const waits = [];
  cases.forEach((c, i) => {
    const slot = document.createElement('div');
    slot.className = 'slot';
    slot.id = 's' + i;
    slot.style.visibility = 'hidden';
    const img = document.createElement('img');
    img.id = 'i' + i;
    for (const [k, v] of Object.entries(c.attributes)) img.setAttribute(k, v);
    if (c.attributes.src !== undefined)
      waits.push(new Promise(r => {
        const done = (e) => { if (!img.dataset.event) img.dataset.event = e; r(); };
        img.onload = () => done('load'); img.onerror = () => done('error');
        setTimeout(() => done('timeout'), 5000);
      }));
    slot.appendChild(img);
    document.body.appendChild(slot);
  });
  return Promise.all(waits).then(() => new Promise(r =>
    requestAnimationFrame(() => requestAnimationFrame(() => r(waits.length)))));
};
window.measure = (i) => {
  const slots = document.querySelectorAll('.slot');
  for (const s of slots) s.style.display = 'none';
  const slot = document.getElementById('s' + i);
  slot.style.display = ''; slot.style.visibility = '';
  const img = document.getElementById('i' + i);
  const rect = () => { const r = img.getBoundingClientRect(); return [r.width, r.height]; };
  const out = {event: img.dataset.event || null, rect: rect(),
               natural: [img.naturalWidth, img.naturalHeight, img.complete]};
  img.className = 'bxx'; out.before_xx = rect();
  out.pseudo_content = getComputedStyle(img, '::before').content;
  img.className = 'axx'; out.after_xx = rect();
  img.className = 'bblock'; out.before_block = rect();
  img.className = '';
  slot.style.display = 'none';
  return out;
};
</script>"""


def capture(chrome: Path, directory: Path, all_cases) -> list:
    path = directory / "page.html"
    path.write_text(PAGE, encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(path)
        browser.evaluate(f"build({json.dumps(all_cases)})", await_promise=True)
        return [browser.evaluate(f"measure({i})") for i in range(len(all_cases))]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    all_cases = cases()
    with tempfile.TemporaryDirectory(prefix="div-img-replaced-") as directory:
        first = capture(args.chrome, Path(directory), all_cases)
        second = capture(args.chrome, Path(directory), all_cases)
    if first != second:
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network; every image built with "
                  "the DOM, settled after load/error and two frames, then measured alone",
        "sources": {"valid": VALID, "broken": BROKEN},
        "page": PAGE,
        "record": "event: load, error or timeout (5 s), null without src; rect: border box [width, height]; natural: [naturalWidth, naturalHeight, complete]; "
                  "before_xx / after_xx: rect with ::before / ::after content 'xx'; before_block: rect "
                  "with a 37x23 inline-block ::before; pseudo_content: computed ::before content",
        "results": [{k: v for k, v in c.items()} | r for c, r in zip(all_cases, first)],
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output} ({len(all_cases)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
