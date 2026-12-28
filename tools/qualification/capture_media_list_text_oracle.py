#!/usr/bin/env python3
"""Capture how pinned Chromium 147 serializes media lists.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_media_list_text_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300
and 1x, through the browser of the offset-metrics capture. For each media
list text, a fresh `<style>` element whose `media` attribute is the text
(set with `setAttribute`, the sheet holding one `@media` rule with the same
prelude) is appended to an empty document, and the page records:

- `sheet`: `style.sheet.media.mediaText`, `.length` and each `item(i)`;
- `rule`: `cssRules[0].media.mediaText` of an `@media <text> {}` rule, or
  `null` when the sheet has no such rule (the prelude was dropped);
- `rule_condition`: that rule's `conditionText`;
- `match_media`: `matchMedia(text).media` and `.matches`;
- `active`: whether the sheet applies, from `getComputedStyle` of a probe
  that the sheet gives `order: 1`.

The texts cover several queries, `not`, `only`, ranges, `and` chains, odd
white space and comments, case, invalid queries, unknown media types and
features, and empty lists. `match-media-v1` (Windows) records
`matchMedia().media` for its own query list; this fixture adds the
style-sheet `MediaList` and the `@media` rule serialization. The capture
runs twice and the two runs must match.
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
FIXTURE = ROOT / "tests/fidelity/fixtures/media-list-text-v1/chromium-linux.json"

TEXTS = [
    "", " ", "\t\n", "all", "ALL", "screen", "SCREEN", "Screen", "print", "speech", "tv", "handheld",
    "unknown", "foo-bar", "screen, print", "screen,print", "screen ,  print", " screen , print ",
    "screen, , print", ",", ", screen", "screen,", "screen,,", "all, all",
    "not screen", "NOT screen", "not  screen", "not all", "not", "not not screen", "only screen",
    "ONLY SCREEN", "only", "only not screen", "not only screen", "only all", "only print, not tv",
    "screen and (min-width: 100px)", "screen AND (min-width: 100px)", "screen and(min-width: 100px)",
    "screen and (min-width:100px)", "screen  and  (  min-width  :  100px  )",
    "(min-width: 100px) and (max-width: 500px)", "(min-width: 100px) and (max-width: 500px) and (orientation: landscape)",
    "screen and (min-width: 100px) and (max-width: 500px)", "(min-width: 100px) or (max-width: 50px)",
    "(min-width: 100px) and (max-width: 500px) or (color)", "not (color)", "not (color) and (hover)",
    "screen and not (color)", "(not (color))", "((min-width: 100px))", "((min-width: 100px) and (color))",
    "not ((color) or (hover))", "(color) and ((hover) or (pointer: fine))",
    "(width >= 100px)", "(width>=100px)", "(100px <= width <= 500px)", "(500px >= width > 100px)",
    "(100px < width < 50px)", "(width = 400px)", "(400px = width)", "(width <= 100px <= 500px)",
    "(width < = 100px)", "(width >= 100PX)", "(WIDTH >= 100px)", "(min-WIDTH: 100Px)",
    "(min-width: 0)", "(min-width: 0px)", "(min-width: 1e2px)", "(min-width: +100px)",
    "(min-width: 100.0px)", "(min-width: 6.25em)", "(min-width: calc(50px + 50px))",
    "(min-width: calc(100px))", "(aspect-ratio: 4/3)", "(aspect-ratio: 4 / 3)", "(aspect-ratio: 1.333)",
    "(min-aspect-ratio: 16/9)", "(resolution: 1dppx)", "(resolution: 96dpi)", "(min-resolution: 1x)",
    "(orientation: LANDSCAPE)", "(color)", "(color: 0)", "(min-color: 1)", "(monochrome)",
    "(grid)", "(grid: 0)", "(hover)", "(hover: hover)", "(pointer: fine)", "(any-pointer: coarse)",
    "(prefers-color-scheme: dark)", "(prefers-reduced-motion)", "(display-mode: browser)",
    "(scripting: enabled)", "(update: fast)", "(dynamic-range: standard)", "(forced-colors: none)",
    "(unknown-feature)", "(unknown: 1)", "(min-width)", "(width: )", "(width: 100)",
    "(min-width: 100px", "min-width: 100px", "(min-width: 100px))", "screen and", "and screen",
    "screen and or (color)", "screen or (color)", "(color) and screen", "screen (color)",
    "screen and (color), print and (monochrome)", "screen, (min-width: invalid), print",
    "garbage!, print", "@media screen", "{screen}", "[screen]", "screen;", "screen; print",
    "screen /* c */ and (color)", "/* c */", "screen\\,print", "\"screen\"", "url(x)",
    "not (min-width: 100px) and (max-width: 500px)", "only (color)", "not only (color)",
    "screen and (min-width: 100px) and (min-width: 100px)", "(max-width: 1e3px)",
    "(height < 300.5px)", "(min-height: 300px)", "(device-width: 400px)", "(min-device-width: 1px)",
    "(-webkit-min-device-pixel-ratio: 1)", "(-webkit-device-pixel-ratio: 1)", "(transform-3d)",
    "(-webkit-transform-3d)", "(width: 400px) , (height: 300px)", "layer", "and", "or", "only only",
    "not, screen", "SCREEN AND (COLOR)", "screen\tand\n(color)", "(color)and(hover)",
]


PAGE = """<!doctype html><meta charset=utf-8><body><div id=probe></div><script>
window.measure = (text) => {
  for (const s of [...document.querySelectorAll('style')]) s.remove();
  const style = document.createElement('style');
  style.setAttribute('media', text);
  style.textContent = '#probe { order: 1 }';
  document.head.appendChild(style);
  const list = style.sheet.media;
  const items = [];
  for (let i = 0; i < list.length; i++) items.push(list.item(i));
  const active = getComputedStyle(document.getElementById('probe')).order === '1';
  style.remove();
  const inner = document.createElement('style');
  inner.textContent = '@media ' + text + ' { #probe { order: 2 } }';
  document.head.appendChild(inner);
  const rules = inner.sheet.cssRules;
  const rule = rules.length && rules[0] instanceof CSSMediaRule ? rules[0] : null;
  const ruleActive = getComputedStyle(document.getElementById('probe')).order === '2';
  inner.remove();
  const m = matchMedia(text);
  return {
    sheet: {mediaText: list.mediaText, length: list.length, items},
    active,
    rule: rule ? {mediaText: rule.media.mediaText, length: rule.media.length,
                  conditionText: rule.conditionText, active: ruleActive} : null,
    rule_count: rules.length,
    match_media: {media: m.media, matches: m.matches},
  };
};
</script>"""


def capture(chrome: Path, directory: Path) -> list:
    path = directory / "page.html"
    path.write_text(PAGE, encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(path)
        return [browser.evaluate(f"measure({json.dumps(text)})") for text in TEXTS]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    if len(set(TEXTS)) != len(TEXTS):
        raise SystemExit("duplicate texts")
    with tempfile.TemporaryDirectory(prefix="div-media-list-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network, default emulated media; "
                  "for each text a fresh <style media=text> and a fresh <style> holding "
                  "`@media text { }`, then matchMedia(text)",
        "viewport": [offsets.WIDTH, offsets.HEIGHT],
        "page": PAGE,
        "record": "sheet: the style element's MediaList (mediaText, length, items); active: the "
                  "sheet applies; rule: the @media rule's MediaList and conditionText and whether "
                  "it applies, null if the sheet has no media rule; rule_count: rules in that sheet; "
                  "match_media: MediaQueryList media and matches",
        "results": [{"text": t, **v} for t, v in zip(TEXTS, first)],
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output} ({len(TEXTS)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
