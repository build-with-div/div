#!/usr/bin/env python3
"""Capture which characters get a `text-emphasis` mark in pinned Chromium 147.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_emphasis_marks_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300
and 1x, through the browser of the offset-metrics capture. Each sample
character sits alone in a 40x40 cell, built by script so that the HTML
parser changes no character, with `white-space: pre`, black text in
`20px "DejaVu Sans"`, and `text-emphasis: filled dot rgb(0, 0, 255)`
placed over the text. The capture takes a screenshot through CDP, decodes it
in the page, and counts the pure blue pixels (blue at least 200, red and
green at most 60) in each cell: a cell with any such pixel has a mark. The
same cells are also captured with no `text-emphasis`, which must show no
blue pixel, so a glyph's own colour is never taken for a mark. The capture
runs twice and the two runs must match.

The samples cover every Unicode general category, the characters the CSS
Text Decoration specifications name (word separators, spaces, controls,
format characters, punctuation, symbols) and a few clusters: a letter with
a combining mark, a ZWJ emoji sequence, a regional-indicator flag and an
emoji with a skin-tone modifier. Each sample character's general category
is the one in Unicode 16.0's UnicodeData.txt, which Chrome 147's character
properties follow.

`--set capture-1` and `--set capture-2` write `chromium-linux-capture-1.json`
and `chromium-linux-capture-2.json` beside the fixture, with the same cells
and colours. Set 1 holds more lone nonspacing marks, the punctuation the
specifications list as symbols with their compatibility forms, and sequences
of a base with marks; set 2 holds clusters of spacing and enclosing marks,
keycaps, Thai, Hangul jamo, a skin-tone modifier and a flag; `--set capture-3`
holds lone Hangul vowel and final jamo, Thai sara am and a regional
indicator, and those jamo after other characters; `--set capture-4` holds
ligatures, right-to-left text and Devanagari in a font that has it, and
records the font of each case (Noto Sans Devanagari comes from this
repository through `@font-face`). For each cell
they also record the groups of pure blue pixels that touch (8-connected),
with each group's horizontal extent in the cell: one group is one mark.
"""

from __future__ import annotations

import argparse
import base64
import json
from pathlib import Path
import sys
import tempfile

# `python -I` leaves the script's directory off the path; the CDP browser
# comes from the offset-metrics capture.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/emphasis-marks-v1/chromium-linux.json"

# Sample characters by Unicode 16.0 general category.
SAMPLES = {
    "Cc": [0x01, 0x09, 0x7F, 0x85],
    "Cf": [0xAD, 0x200B, 0x200C, 0x200D, 0x200E, 0x2060, 0x600, 0xFEFF, 0x110BD],
    "Cn": [0x378],
    "Co": [0xE000],
    "Ll": [0x61, 0xDF, 0x3B1, 0x10428],
    "Lm": [0x2B0, 0x3005, 0x30FC, 0xFF70],
    "Lo": [0xAA, 0x5D0, 0x627, 0x4E00, 0x3042, 0xAC00, 0x10000],
    "Lt": [0x1C5, 0x1F88],
    "Lu": [0x41, 0xC9, 0x10400],
    "Mc": [0x903, 0x93E],
    "Me": [0x20DD, 0x488],
    "Mn": [0x300, 0x301, 0x5B8, 0x94D],
    "Nd": [0x30, 0x660, 0xFF10, 0x104A0],
    "Nl": [0x2160, 0x3007, 0x16EE],
    "No": [0xB2, 0xBD, 0x2460, 0x10107],
    "Pc": [0x5F, 0x203F, 0xFF3F],
    "Pd": [0x2D, 0x2010, 0x2014, 0x301C, 0x30A0],
    "Pe": [0x29, 0x5D, 0x7D, 0x300D, 0xFF09],
    "Pf": [0xBB, 0x2019, 0x201D],
    "Pi": [0xAB, 0x2018, 0x201C],
    "Po": [0x21, 0x22, 0x23, 0x25, 0x26, 0x27, 0x2A, 0x2C, 0x2E, 0x3A, 0x3F, 0x40, 0x5C, 0xA1,
           0xB7, 0xBF, 0x2022, 0x2026, 0x3001, 0x3002, 0x60C, 0x5C3, 0x964, 0x10100],
    "Ps": [0x28, 0x5B, 0x7B, 0x201A, 0x201E, 0x300C, 0xFF08],
    "Sc": [0x24, 0xA2, 0x20AC, 0x11FDD],
    "Sk": [0x5E, 0x60, 0xA8, 0x1F3FB],
    "Sm": [0x2B, 0x3C, 0x7E, 0x2212, 0x10D8E],
    "So": [0xA6, 0xA9, 0x2190, 0x2600, 0x3012, 0x1F600],
    "Zl": [0x2028],
    "Zp": [0x2029],
    "Zs": [0x20, 0xA0, 0x1680, 0x2003, 0x202F, 0x3000],
}

CLUSTERS = {
    "letter_combining": "e\u0301",
    "emoji_zwj_sequence": "\U0001f468\u200d\U0001f469\u200d\U0001f467",
    "flag": "\U0001f1ef\U0001f1f5",
    "emoji_modifier": "\U0001f44d\U0001f3fd",
    "devanagari_conjunct": "\u0915\u094d\u0937",
    "hangul_jamo": "\u1100\u1161\u11a8",
}

COLUMNS, ROWS, CELL = 10, 7, 40

PAGE = """<!doctype html><meta charset=utf-8><style>
body{margin:0;background:#fff}
.cell{position:absolute;width:40px;height:40px;overflow:hidden;white-space:pre;
  font:20px/40px "DejaVu Sans";color:#000;text-align:center}
.on{text-emphasis:filled dot rgb(0, 0, 255);text-emphasis-position:over right}
</style><body><script>
const texts = %s, marked = %s;
for (const [index, text] of texts.entries()) {
  const div = document.createElement('div');
  div.className = marked ? 'cell on' : 'cell';
  div.style.left = (index %% %d) * %d + 'px';
  div.style.top = Math.floor(index / %d) * %d + 'px';
  div.appendChild(document.createTextNode(text));
  document.body.appendChild(div);
}
</script>"""

COUNT = """(async () => {
  const image = new Image();
  image.src = 'data:image/png;base64,%s';
  await image.decode();
  const canvas = document.createElement('canvas');
  canvas.width = image.width; canvas.height = image.height;
  const context = canvas.getContext('2d');
  context.drawImage(image, 0, 0);
  const pixels = context.getImageData(0, 0, image.width, image.height).data;
  const counts = [];
  for (let index = 0; index < %d; index++) {
    const x0 = (index %% %d) * %d, y0 = Math.floor(index / %d) * %d;
    let blue = 0;
    for (let y = y0; y < y0 + %d; y++)
      for (let x = x0; x < x0 + %d; x++) {
        const at = (y * image.width + x) * 4;
        if (pixels[at + 2] >= 200 && pixels[at] <= 60 && pixels[at + 1] <= 60) blue++;
      }
    counts.push(blue);
  }
  return counts;
})()"""


def samples() -> list[dict]:
    result = []
    for category, code_points in SAMPLES.items():
        for code_point in code_points:
            result.append({"category": category, "sample": format(code_point, "x"),
                           "text": chr(code_point)})
    for name, text in CLUSTERS.items():
        result.append({"category": None, "sample": name, "text": text})
    return result


def capture_chunk(browser, directory: Path, texts: list[str], marked: bool) -> list[int]:
    page = directory / "page.html"
    page.write_text(PAGE % (json.dumps(texts), "true" if marked else "false",
                            COLUMNS, CELL, COLUMNS, CELL), encoding="utf-8")
    browser.load(page)
    shot = browser.client.command("Page.captureScreenshot", {"format": "png"})["data"]
    base64.b64decode(shot, validate=True)
    return browser.evaluate(COUNT % (shot, len(texts), COLUMNS, CELL, COLUMNS, CELL, CELL, CELL),
                            await_promise=True)


def capture(chrome: Path, directory: Path, cases: list[dict]) -> list[list[int]]:
    per_page = COLUMNS * ROWS
    texts = [case["text"] for case in cases]
    marked, unmarked = [], []
    with offsets.LinuxChrome(chrome) as browser:
        for start in range(0, len(texts), per_page):
            chunk = texts[start:start + per_page]
            marked += capture_chunk(browser, directory, chunk, True)
            unmarked += capture_chunk(browser, directory, chunk, False)
    if any(unmarked):
        raise RuntimeError("a cell without text-emphasis has blue pixels")
    return [marked, unmarked]


CAPTURE_1_MN = [0x951, 0x93C, 0x941, 0x962, 0xBCD, 0xD3B, 0xF84, 0x1039, 0xA806, 0xE3A, 0xE31, 0xE48,
                0x5B0, 0x64E, 0x334, 0x20D0, 0xF71, 0x3099, 0x302A, 0xFE0F, 0x34F]
CAPTURE_1_PO = [0x2030, 0x2031, 0x66A, 0x609, 0x60A, 0x204A, 0xA7, 0xB6, 0x204B, 0x2053, 0x303D,
                0xFF03, 0xFF05, 0xFF06, 0xFF20, 0xFE5F, 0xFE6A, 0xFE60, 0xFE6B]
CAPTURE_1_SEQUENCES = [[0x61, 0x94D], [0x915, 0x94D], [0x915, 0x941], [0x915, 0x951], [0x20, 0x301],
                       [0xA0, 0x301], [0x3000, 0x3099], [0x61, 0x300, 0x301], [0xE01, 0xE31],
                       [0x5D0, 0x5B8], [0x915, 0x94D, 0x937]]
CAPTURE_2_SEQUENCES = [[0x915, 0x93E], [0x915, 0x903], [0x61, 0x903], [0x65, 0x20DD], [0x65, 0x488],
                       [0x31, 0x20E3], [0x31, 0xFE0F, 0x20E3], [0xE01, 0xE33], [0x1100, 0x1161],
                       [0x1F44D, 0x1F3FD], [0x1F1EF, 0x1F1F5]]
CAPTURE_SETS = {
    "capture-1": [("Mn", [c]) for c in CAPTURE_1_MN] + [("Po", [c]) for c in CAPTURE_1_PO]
    + [("sequence", cps) for cps in CAPTURE_1_SEQUENCES],
    "capture-2": [("sequence", cps) for cps in CAPTURE_2_SEQUENCES],
    "capture-3": [("Lo", [0x1161]), ("Lo", [0x11A8]), ("Lo", [0xE33]), ("So", [0x1F1F5]),
                  ("sequence", [0x61, 0x1161]), ("sequence", [0xAC00, 0x11A8])],
    "capture-4": [("ligature", [0x66, 0x69]), ("ligature", [0x66, 0x66, 0x69]),
                  ("ligature", [0x66, 0x6C]), ("ligature", [0x61, 0x66, 0x69]),
                  ("ligature", [0x66, 0x69, 0x61]), ("ligature", [0x66, 0x66, 0x69, 0x61]),
                  ("ligature", [0x61, 0x66, 0x69, 0x62]), ("ligature", [0x66, 0x69, 0x20, 0x66, 0x69]),
                  ("ligature", [0x66, 0x69, 0x2E]), ("ligature", [0x66, 0x69, 0x301, 0x61]),
                  ("ligature", [0x66, 0x69, 0x915]), ("ligature", [0x66, 0x69, 0x20]),
                  ("ligature", [0x66, 0x69, 0xFF]), ("ligature", [0x66, 0x69, 0x153]),
                  ("ligature", [0x131, 0x66, 0x66, 0x69]), ("ligature", [0x66, 0x69, 0x0A, 0x153]),
                  ("ligature", [0x644, 0x627]), ("ligature", [0x628, 0x644, 0x627]),
                  ("ligature", [0x644, 0x627, 0x628]), ("ligature", [0x644, 0x627, 0x20, 0x644, 0x627]),
                  ("ligature", [0x644, 0x64E, 0x627, 0x628]),
                  ("rtl", [0x5E9, 0x5DC]), ("rtl", [0x5E9, 0x5B8, 0x5DC]), ("rtl", [0x628, 0x628]),
                  ("devanagari", [0x915, 0x94D, 0x937]), ("devanagari", [0x915, 0x93F]),
                  ("devanagari", [0x930, 0x94D, 0x915]), ("devanagari", [0x915, 0x94D, 0x930]),
                  ("devanagari", [0x915, 0x94D, 0x915]), ("devanagari", [0x915, 0x94D, 0x200D, 0x937]),
                  ("devanagari", [0x915, 0x92E]), ("devanagari", [0x915, 0x94D, 0x937, 0x915]),
                  ("devanagari", [0x915, 0x94D, 0x930, 0x92E]), ("devanagari", [0x915, 0x93F, 0x92E]),
                  ("devanagari", [0x915, 0x94D, 0x937, 0x93F])],
}
DEVANAGARI = ROOT / "crates/div-text/fonts/NotoSansDevanagari-Regular.ttf"

GROUPS = """(async () => {
  const image = new Image();
  image.src = 'data:image/png;base64,%s';
  await image.decode();
  const canvas = document.createElement('canvas');
  canvas.width = image.width; canvas.height = image.height;
  const context = canvas.getContext('2d');
  context.drawImage(image, 0, 0);
  const px = context.getImageData(0, 0, image.width, image.height).data;
  const blue = (x, y) => {
    const a = (y * image.width + x) * 4;
    return px[a + 2] >= 200 && px[a] <= 60 && px[a + 1] <= 60;
  };
  const out = [];
  for (let index = 0; index < %d; index++) {
    const x0 = (index %% %d) * %d, y0 = Math.floor(index / %d) * %d, size = %d;
    const seen = new Set(); const groups = []; let count = 0;
    for (let y = y0; y < y0 + size; y++) for (let x = x0; x < x0 + size; x++) {
      if (!blue(x, y)) continue;
      count++;
      const key = y * 100000 + x;
      if (seen.has(key)) continue;
      let lo = x, hi = x; const stack = [[x, y]]; seen.add(key);
      while (stack.length) {
        const [cx, cy] = stack.pop(); lo = Math.min(lo, cx); hi = Math.max(hi, cx);
        for (let dy = -1; dy <= 1; dy++) for (let dx = -1; dx <= 1; dx++) {
          const nx = cx + dx, ny = cy + dy;
          if (nx < x0 || ny < y0 || nx >= x0 + size || ny >= y0 + size || !blue(nx, ny)) continue;
          const k = ny * 100000 + nx;
          if (!seen.has(k)) { seen.add(k); stack.push([nx, ny]); }
        }
      }
      groups.push([lo - x0, hi - x0]);
    }
    out.push([count, groups]);
  }
  return out;
})()"""


def groups_chunk(browser, directory: Path, texts: list[str], marked: bool, devanagari: bool) -> list:
    page = directory / "page.html"
    html = PAGE % (json.dumps(texts), "true" if marked else "false", COLUMNS, CELL, COLUMNS, CELL)
    if devanagari:
        font = base64.b64encode(DEVANAGARI.read_bytes()).decode()
        html = html.replace('"DejaVu Sans"', "Deva").replace(
            "body{", "@font-face{font-family:Deva;src:url(data:font/ttf;base64," + font + ")}body{", 1)
    page.write_text(html, encoding="utf-8")
    browser.load(page)
    if devanagari and browser.evaluate("document.fonts.load('20px Deva').then(f => f.length)",
                                       await_promise=True) != 1:
        raise RuntimeError("the Devanagari font did not load")
    shot = browser.client.command("Page.captureScreenshot", {"format": "png"})["data"]
    base64.b64decode(shot, validate=True)
    return browser.evaluate(GROUPS % (shot, len(texts), COLUMNS, CELL, COLUMNS, CELL, CELL),
                            await_promise=True)


def capture_groups(chrome: Path, directory: Path, texts: list[str], devanagari: bool = False) -> list:
    per_page = COLUMNS * ROWS
    marked, unmarked = [], []
    with offsets.LinuxChrome(chrome) as browser:
        for start in range(0, len(texts), per_page):
            chunk = texts[start:start + per_page]
            marked += groups_chunk(browser, directory, chunk, True, devanagari)
            unmarked += groups_chunk(browser, directory, chunk, False, devanagari)
    if any(count for count, _ in unmarked):
        raise RuntimeError("a cell without text-emphasis has blue pixels")
    return marked


def main_capture_set(chrome: Path, name: str, output: Path) -> int:
    # The cases in the Devanagari font come last, on pages of their own.
    cases = CAPTURE_SETS[name]
    first = []
    for devanagari in (False, True):
        texts = ["".join(chr(c) for c in cps) for kind, cps in cases
                 if (kind == "devanagari") == devanagari]
        with tempfile.TemporaryDirectory(prefix="div-emphasis-marks-") as directory:
            runs = [capture_groups(chrome, Path(directory), texts, devanagari) for _ in range(2)]
        if runs[0] != runs[1]:
            raise RuntimeError("the two captures differ")
        first += runs[0]
    results = []
    for (kind, cps), (count, groups) in zip(cases, first):
        results.append({"kind": kind, "input": [format(c, "x") for c in cps], "mark": count > 0,
                        "blue_pixels": count, "marks": len(groups), "groups_x": groups})
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network; each sample alone in a "
                  "40x40 cell, white-space: pre, DejaVu Sans 20px" + (
                      " (kind devanagari: Noto Sans Devanagari)" if name == "capture-4" else "")
                  + ", text-emphasis: filled dot in "
                  "pure blue over the text; screenshot decoded in the page",
        "record": "input as code points in hexadecimal; mark is true when the cell has a pure blue "
                  "pixel; blue_pixels is their count; marks is the number of 8-connected groups of "
                  "them and groups_x each group's first and last column in the cell",
        "results": results,
    }
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                      encoding="utf-8", newline="\n")
    print(f"wrote {output} ({len(results)} cases)")
    return 0

def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--set", choices=("v1", *CAPTURE_SETS), default="v1")
    args = parser.parse_args()
    if args.set != "v1":
        output = args.output or FIXTURE.with_name(f"chromium-linux-{args.set}.json")
        return main_capture_set(args.chrome, args.set, output)
    args.output = args.output or FIXTURE
    cases = samples()
    with tempfile.TemporaryDirectory(prefix="div-emphasis-marks-") as directory:
        first = capture(args.chrome, Path(directory), cases)
        second = capture(args.chrome, Path(directory), cases)
    if first != second:
        raise RuntimeError("the two captures differ")
    results = []
    for case, blue in zip(cases, first[0]):
        record = {key: value for key, value in case.items() if key != "text"}
        record["input"] = [format(ord(c), "x") for c in case["text"]]
        record["mark"] = blue > 0
        record["blue_pixels"] = blue
        results.append(record)
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network; each sample alone in a "
                  "40x40 cell, white-space: pre, DejaVu Sans 20px, text-emphasis: filled dot in "
                  "pure blue over the text; screenshot decoded in the page",
        "record": "input as code points in hexadecimal; mark is true when the cell has a pure blue "
                  "pixel; blue_pixels is their count",
        "categories": "Unicode 16.0 general categories of the samples",
        "results": results,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output} ({len(results)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
