#!/usr/bin/env python3
"""Capture intrinsic text geometry in pinned Linux Chrome.

Run in a network namespace with only loopback:
    unshare --user --map-root-user --net sh -c 'ip link set lo up && exec \
        python3 tools/qualification/capture_intrinsic_text_oracle.py --chrome ...'
"""

import argparse
import base64
import json
from pathlib import Path
import tempfile

from capture_accessibility_tree_oracle import chromium_page, chromium_version, evaluate
from capture_device_pixel_boxes_oracle import AHEM, CHROMIUM_VERSION, ROOT, only_loopback, sha256

FIXTURE = ROOT / "tests/fidelity/fixtures/intrinsic-text-v1/chromium-linux.json"
PAGE = """<!doctype html><meta charset="utf-8"><title>intrinsic text</title>
<style>
@font-face {{ font-family: Ahem; src: url(data:font/ttf;base64,{font}); }}
body {{ margin: 0; font: 16px/1 Ahem; }}
</style>
<div style="display:grid;width:10px">
  <img id="missing" src="gone.png" alt="Image download support must be enabled"
       style="display:inline;height:100px">
</div>
"""
MEASURE = """(async () => {
  const [font] = await document.fonts.load('16px Ahem');
  if (font?.status !== 'loaded' || document.getElementById('missing').naturalWidth !== 0)
    throw new Error('expected loaded Ahem and a broken image');
  const size = element => {
    const {width, height} = element.getBoundingClientRect();
    return [width, height];
  };
  const results = {missingImage: size(document.getElementById('missing')),
                   minContent: {}, flex: {}};
  for (const text of ['download a', 'a download a', 'a download', 'XX XXX']) {
    const box = document.createElement('div');
    box.style.width = 'min-content';
    box.textContent = text;
    document.body.append(box);
    results.minContent[text] = size(box)[0];
    box.remove();
  }
  results.afterAtomic = {};
  for (const width of [0, 4]) {
    results.afterAtomic[width] = {};
    for (const nested of [false, true]) {
      const box = document.createElement('span');
      Object.assign(box.style, {display: 'inline-block', width: 'min-content'});
      const child = document.createElement('span');
      Object.assign(child.style, {display: 'inline-block', width: `${width}px`});
      box.append(child);
      const text = document.createTextNode(' X');
      if (nested) {
        const span = document.createElement('span');
        span.append(text);
        box.append(span);
      } else box.append(text);
      document.body.append(box);
      results.afterAtomic[width][nested ? 'nested' : 'direct'] = size(box)[0];
      box.remove();
    }
  }
  for (const whiteSpace of ['break-spaces', 'pre']) {
    results.flex[whiteSpace] = {};
    for (const width of ['min-content', 'max-content']) {
      const box = document.createElement('div');
      Object.assign(box.style, {display: 'inline-flex', width, whiteSpace, gap: '5px'});
      const text = document.createTextNode('   ');
      box.append(text);
      document.body.append(box);
      const blank = size(box);
      for (let i = 0; i < 2; i++) {
        const child = document.createElement('div');
        Object.assign(child.style, {width: '10px', height: '10px'});
        if (i === 0) box.prepend(child);
        else box.append(child);
      }
      results.flex[whiteSpace][width] = {blank, betweenItems: size(box)};
      box.remove();
    }
  }
  return results;
})()"""


def capture(chrome: Path, page: Path) -> dict:
    with chromium_page(chrome) as client:
        client.command("Page.navigate", {"url": page.as_uri()})
        for _ in range(400):
            state = evaluate(client, "[location.href, document.readyState]", returnByValue=True)
            if state.get("value") == [page.as_uri(), "complete"]:
                return evaluate(client, MEASURE, returnByValue=True)["value"]
        raise SystemExit("the page did not load")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    args = parser.parse_args()
    only_loopback()
    chrome = args.chrome.resolve()
    version = chromium_version(chrome)
    if version != CHROMIUM_VERSION:
        raise SystemExit(f"expected Chromium {CHROMIUM_VERSION}, found {version}")
    font = base64.b64encode(AHEM.read_bytes()).decode("ascii")
    with tempfile.TemporaryDirectory() as directory:
        page = Path(directory) / "intrinsic-text.html"
        page.write_text(PAGE.format(font=font), encoding="utf-8", newline="\n")
        first = capture(chrome, page)
        second = capture(chrome, page)
        if first != second:
            raise SystemExit(f"the two captures differ: {first!r} vs {second!r}")
        document = {
            "chromium": version,
            "sha256": {"chrome": sha256(chrome), "Ahem.ttf": sha256(AHEM), "page": sha256(page),
                       "capture": sha256(Path(__file__))},
            "results": first,
        }
    FIXTURE.parent.mkdir(parents=True, exist_ok=True)
    FIXTURE.write_text(json.dumps(document, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(f"Both captures identical; wrote {FIXTURE}: {first}")


if __name__ == "__main__":
    main()
