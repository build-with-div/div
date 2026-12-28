#!/usr/bin/env python3
"""Capture which of two rules wins on specificity in pinned Chromium 147.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_specificity_pairs_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300
and 1x, through the browser of the offset-metrics capture. The document is
`MARKUP`; the probe is `#x` (or its `::before`, `::after` or
`::first-letter` when a case names that `pseudo`). Each case is two rules,
A and B, that set `color` to `rgb(1, 0, 0)` and `rgb(2, 0, 0)`. One
`<style>` element holds them, A then B, and then B then A; the page reads
the probe's computed color each time, and each rule alone, to check that
both match. The record:

- `a_then_b` / `b_then_a`: which rule's color the probe has, `A`, `B` or
  `none`;
- `a_alone` / `b_alone`: whether each rule alone applies;
- `winner`: `A` or `B` when the same rule wins in both orders, `tie` when
  the later rule wins in both orders (equal specificity), otherwise
  `inconsistent`.

Cases cover `:is()`, `:not()`, `:where()` and `:has()` with lists, repeated
classes, ids and attributes, pseudo-elements, nesting with `&`, very long
compound selectors (255, 256, 300 and 1000 simple selectors, which probe
any clamping of a specificity component), selector lists at the rule level
and `:nth-child(of)`. `selector-specificity-v1` (Windows) records the
specificity DevTools reports for most of these forms; this fixture records
the cascade outcome and adds pseudo-elements, rule-level lists and the
clamping pairs. The capture runs twice and the two runs must match.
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
FIXTURE = ROOT / "tests/fidelity/fixtures/specificity-pairs-v1/chromium-linux.json"

MARKUP = ('<section id=s class=p><article class=q><div id=x class="a b c" data-k=v lang=en>'
          'Xy<span id=y class=d></span></div><i id=z class=e></i></article></section>')


def rep(unit: str, count: int) -> str:
    return unit * count


# (name, A, B, pseudo). A and B are selectors, or full rule texts when they contain `{`
# with `$` where the declaration goes.
PAIRS = [
    ("classes 3 vs 2", ".a.a.a", ".a.b", None),
    ("repeat vs distinct", ".a.a", ".a.b", None),
    ("id vs 3 classes", "#x", ".a.b.c", None),
    ("id twice vs id", "#x#x", "#x", None),
    ("attr vs class", "[data-k]", ".a", None),
    ("attr value vs class", "[data-k=v]", ".a", None),
    ("attr id vs id", "[id=x]", "#x", None),
    ("two attrs vs two classes", "[data-k][lang]", ".a.b", None),
    ("type vs universal", "div", "*", None),
    ("type vs class", "div", ".a", None),
    ("ancestors types vs class", "section article div", ".a", None),
    ("is list max id", ":is(.a, #x)", "#x", None),
    ("is list max unmatched id", ":is(.a, #nope)", "#x", None),
    ("is list vs class", ":is(div, .zz)", ".a", None),
    ("is list vs type", ":is(div, .zz)", "div", None),
    ("is nested", ":is(:is(.a, #nope))", "#x", None),
    ("not list max", ":not(.zz, #nope)", "#x", None),
    ("not class vs class", ":not(.zz)", ".a", None),
    ("not type vs class", ":not(span)", ".a", None),
    ("where id vs type", ":where(#x)", "div", None),
    ("where id vs universal", ":where(#x)", "*", None),
    ("where list in compound", "div:where(#x, .a)", "div", None),
    ("has id vs id", ":has(#y)", "#x", None),
    ("has list vs id", "div:has(.d, #nope)", "#x", None),
    ("has child type vs type", ":has(> span)", "div", None),
    ("has relative class vs class", ".a:has(+ .e)", ".a.b", None),
    ("nth-child of id vs id", ":nth-child(1 of #x)", "#x", None),
    ("nth-child plain vs class", ":nth-child(1)", ".a", None),
    ("255 classes vs id", rep(".a", 255), "#x", None),
    ("256 classes vs id", rep(".a", 256), "#x", None),
    ("300 classes vs id", rep(".a", 300), "#x", None),
    ("1000 classes vs id", rep(".a", 1000), "#x", None),
    ("256 classes vs 255 classes", rep(".a", 256), rep(".a", 255), None),
    ("300 classes vs 299 classes", rep(".a", 300), rep(".a", 299), None),
    ("256 classes vs 255 classes and type", rep(".a", 256), "div" + rep(".a", 255), None),
    ("255 classes vs 254 classes", rep(".a", 255), rep(".a", 254), None),
    ("256 ids vs 255 ids", rep("#x", 256), rep("#x", 255), None),
    ("300 ids vs 299 ids", rep("#x", 300), rep("#x", 299), None),
    ("256 types vs 255 types", "div" + rep(":is(div)", 255), "div" + rep(":is(div)", 254), None),
    ("256 types vs class", rep(":is(div)", 256), ".a", None),
    ("300 types vs class", rep(":is(div)", 300), ".a", None),
    ("300 attrs vs id", rep("[data-k]", 300), "#x", None),
    ("256 attrs vs 255 attrs", rep("[data-k]", 256), rep("[data-k]", 255), None),
    ("is 300 classes vs id", f":is({rep('.a', 300)})", "#x", None),
    ("256 pseudo-classes vs 255", rep(":first-child", 256), rep(":first-child", 255), None),
    ("255 classes and id vs 2 ids", rep(".a", 255) + "#x", "#x#x", None),
    ("rule list matched id", ".a, #x", ".a.b", None),
    ("rule list unmatched id", ".a, #nope", ".a.b", None),
    ("rule list both match", ".a, .a.b.c", ".a.b", None),
    ("rule list order", "#x, .a", ".a.b", None),
    ("nest amp compound", ".a { &.b { $ } }", ".a.b", None),
    ("nest implicit descendant", ".p { .a { $ } }", ".p .a", None),
    ("nest implicit vs two classes", ".p { .a { $ } }", ".a.b", None),
    ("nest list parent max", "#s, .p { .a { $ } }", "#x", None),
    ("nest list parent vs id class", "#s, .p { .a { $ } }", "#s .a", None),
    ("nest amp twice", ".a { & & { $ } }", ".a.b", None),
    ("nest amp twice vs 3", ".a { & & { $ } }", ".a.b.c", None),
    ("nest two levels", ".p { .q { .a { $ } } }", ".a.b.c", None),
    ("nest declarations on parent", ".a { $ }", ".b", None),
    ("nest amp suffix", ".q { & > .a { $ } }", ".a.b", None),
    ("nest where parent", ":where(#s) { .a { $ } }", ".a", None),
    ("nest is parent", ":is(#s) { .a { $ } }", "#x", None),
    ("top-level amp", "& .a", ".a.b", None),
    ("top-level amp vs class", "& .a", ".a", None),
    ("before id vs classes", "#x::before", ".a.b.c::before", "::before"),
    ("before type vs class", "div::before", ".a::before", "::before"),
    ("before bare vs type", "::before", "div::before", "::before"),
    ("before universal vs bare", "*::before", "::before", "::before"),
    ("before compound type vs class", "div.a::before", ".a.b::before", "::before"),
    ("before vs two types", ".a::before", "article div::before", "::before"),
    ("before is list", ":is(.a, #x)::before", "#x::before", "::before"),
    ("before where", ":where(#x)::before", "::before", "::before"),
    ("before 256 classes vs id", rep(".a", 256) + "::before", "#x::before", "::before"),
    ("after type vs class", "div::after", ".a::after", "::after"),
    ("after vs before rule", "div::after", "div::before", "::after"),
    ("first-letter type vs class", "div::first-letter", ".a::first-letter", "::first-letter"),
    ("first-letter vs element id", "div::first-letter", "#x", "::first-letter"),
    ("first-letter legacy colon", "div:first-letter", "div::first-letter", "::first-letter"),
    ("before legacy colon vs double", ".a:before", ".a::before", "::before"),
]

def rule(selector: str, declaration: str) -> str:
    if "{" in selector:
        return selector.replace("$", declaration)
    return f"{selector} {{ {declaration} }}"


PAGE = """<!doctype html><meta charset=utf-8><style>
#x::before, #x::after { content: "b" } body { margin: 0; color: rgb(0, 0, 0) }
</style><style id=sheet></style><body>""" + MARKUP + """<script>
window.probe = (css, pseudo) => {
  document.getElementById('sheet').textContent = css;
  const c = getComputedStyle(document.getElementById('x'), pseudo || null).color;
  return c === 'rgb(1, 0, 0)' ? 'A' : c === 'rgb(2, 0, 0)' ? 'B' : 'none';
};
</script>"""


def capture(chrome: Path, directory: Path) -> list:
    path = directory / "page.html"
    path.write_text(PAGE, encoding="utf-8")
    out = []
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(path)
        for _name, a, b, pseudo in PAIRS:
            ra, rb = rule(a, "color: rgb(1, 0, 0)"), rule(b, "color: rgb(2, 0, 0)")
            p = json.dumps(pseudo)
            ab = browser.evaluate(f"probe({json.dumps(ra + chr(10) + rb)}, {p})")
            ba = browser.evaluate(f"probe({json.dumps(rb + chr(10) + ra)}, {p})")
            a_alone = browser.evaluate(f"probe({json.dumps(ra)}, {p})") == "A"
            b_alone = browser.evaluate(f"probe({json.dumps(rb)}, {p})") == "B"
            winner = ("A" if ab == ba == "A" else "B" if ab == ba == "B"
                      else "tie" if (ab, ba) == ("B", "A") else "inconsistent")
            out.append({"a_then_b": ab, "b_then_a": ba, "a_alone": a_alone, "b_alone": b_alone,
                        "winner": winner})
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    names = [p[0] for p in PAIRS]
    if len(set(names)) != len(names):
        raise SystemExit("duplicate case names")
    with tempfile.TemporaryDirectory(prefix="div-specificity-pairs-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    results = []
    for (name, a, b, pseudo), value in zip(PAIRS, first):
        results.append({"name": name, "a": rule(a, "color: rgb(1, 0, 0)"),
                        "b": rule(b, "color: rgb(2, 0, 0)"), "pseudo": pseudo, **value})
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network; one <style> holds A then B, "
                  "then B then A, then each alone; getComputedStyle(#x, pseudo).color",
        "page": PAGE,
        "record": "a_then_b / b_then_a: rule whose color the probe has (A, B, none); a_alone / "
                  "b_alone: the rule applies alone; winner: A or B when it wins in both orders, tie "
                  "when the later rule wins in both, else inconsistent",
        "results": results,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output} ({len(results)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
