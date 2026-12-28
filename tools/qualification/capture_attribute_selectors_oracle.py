#!/usr/bin/env python3
"""Capture which elements pinned Chromium 147 matches with attribute selectors.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_attribute_selectors_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300
and 1x, through the browser of the offset-metrics capture. One HTML document
(`MARKUP`, parsed by the HTML parser) holds probe elements with an `id`
each. Their attribute values cover empty values, white-space lists (spaces,
tabs, line feeds), hyphen prefixes, ASCII and non-ASCII case differences,
attribute names written in upper case, and the HTML attributes whose values
the HTML specification makes ASCII case-insensitive in HTML documents
(`type`, `lang`, `dir`, ...) next to ones it does not (`id`-like `data-*`,
`title`), on HTML elements and on an SVG element.

For each selector the page records the ids `document.querySelectorAll`
returns, in document order, their count, and the ids of the probe elements
for which `element.matches()` holds. A selector Chrome rejects records
`"throws"` with the exception name. The selectors are every operator
(`[a]`, `=`, `~=`, `|=`, `^=`, `$=`, `*=`) with each test value, without a
flag and with the ` i` and ` s` flags, plus hand-written cases.

The capture runs twice in the same way and the two runs must match.
`selector-matching-v1` (Windows) holds a few attribute selectors among other
selectors; this fixture is the systematic matrix.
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
FIXTURE = ROOT / "tests/fidelity/fixtures/attribute-selectors-v1/chromium-linux.json"

MARKUP = """<!doctype html><meta charset=utf-8><body>
<div id=v a="v"></div>
<div id=V a="V"></div>
<div id=empty a=""></div>
<div id=bare a></div>
<div id=list a="x v y"></div>
<div id=listtab a="x&#9;v&#10;y"></div>
<div id=pad a="  v  "></div>
<div id=hy a="v-x"></div>
<div id=HY a="V-x"></div>
<div id=hyonly a="v-"></div>
<div id=vx a="vx"></div>
<div id=xv a="xv"></div>
<div id=xvx a="xvx"></div>
<div id=auml a="&auml;"></div>
<div id=Auml a="&Auml;"></div>
<div id=eacute a="&eacute;-x"></div>
<div id=kelvin a="&#x212A;"></div>
<div id=k a="k"></div>
<div id=sharp a="&szlig;"></div>
<div id=dotI a="&#x130;"></div>
<div id=upname A="v"></div>
<div id=none></div>
<input id=itext type="TEXT">
<input id=ilow type="text">
<div id=dtype type="TEXT"></div>
<div id=len lang="EN-us"></div>
<div id=lenlow lang="en"></div>
<div id=drtl dir="RTL"></div>
<div id=dtitle title="Hello"></div>
<div id=ddata data-x="Hello"></div>
<svg id=svg type="TEXT" viewBox="0 0 1 1" a="V"></svg>
</body>"""

VALUES = ["v", "V", "", "x", "y", "x v", "v-", "-x", " v", "ä", "Ä", "é", "É", "k", "K", "ß", "i", "İ"]
OPERATORS = ["=", "~=", "|=", "^=", "$=", "*="]
FLAGS = ["", " i", " s", " I", " S"]

EXTRA = [
    "[A]", "[a]", "[a i]", "[a=v x]", "[a=\"v\" q]", "[a=v ii]", "[*|a]", "[|a]", "[a='v'i]",
    "[a=\"v\"i]", "[a = v]", "[ a ]", "[a=-x]", "[a=\\76]", "[a=\"\\76\"]", "[a=v-x]",
    "[type=text]", "[type=TEXT]", "[type=text s]", "[type=TEXT s]", "[type=text i]",
    "[type^=te]", "[type^=TE]", "[type$=XT]", "[type*=ex]", "[type~=text]",
    "input[type=text]", "div[type=text]", "svg[type=text]", "svg[type=TEXT]",
    "[lang=en-us]", "[lang|=en]", "[lang|=EN]", "[lang|=en s]", "[lang^=en]", "[lang^=EN]",
    "[dir=rtl]", "[dir=rtl s]", "[dir=RTL]", "[title=hello]", "[title=hello i]",
    "[data-x=hello]", "[data-x=hello i]", "[data-X]", "[DATA-X=Hello]",
    "[viewBox]", "[viewbox]", "[VIEWBOX]", "svg[viewBox]", "svg[viewbox]",
    "[id=V]", "[id=v]", "[id=v i]", "[a][a=v]", "[a]:not([a=v])", "[a~=\"\"]", "[a^=\"\"]",
    "[a$=\"\"]", "[a*=\"\"]", "[a|=\"\"]", "[a~=\"x v\"]", "[a~=\"\\9 v\"]",
]


def selectors() -> list[str]:
    found = []
    for flag in FLAGS:
        found.append(f"[a{flag}]")
    for operator in OPERATORS:
        for value in VALUES:
            for flag in FLAGS:
                found.append(f"[a{operator}{json.dumps(value, ensure_ascii=False)}{flag}]")
    return found + EXTRA


RECORD = """((selectors) => {
  const probes = [...document.querySelectorAll('[id]')];
  return selectors.map(s => {
    try {
      const all = [...document.querySelectorAll(s)].map(e => e.id);
      const matched = probes.filter(e => e.matches(s)).map(e => e.id);
      return {count: all.length, query: all, matches: matched};
    } catch (e) {
      return {throws: e.name};
    }
  });
})(%s)"""


def capture(chrome: Path, directory: Path, cases: list[str]) -> list:
    path = directory / "page.html"
    path.write_text(MARKUP, encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(path)
        ids = browser.evaluate("[...document.querySelectorAll('[id]')].map(e => e.id)")
        values = browser.evaluate(RECORD % json.dumps(cases, ensure_ascii=False))
    return [ids, values]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    cases = selectors()
    with tempfile.TemporaryDirectory(prefix="div-attribute-selectors-") as directory:
        first = capture(args.chrome, Path(directory), cases)
        second = capture(args.chrome, Path(directory), cases)
    if first != second:
        raise RuntimeError("the two captures differ")
    ids, values = first
    if len(values) != len(cases):
        raise RuntimeError("the page lost cases")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network; one HTML document parsed "
                  "from `markup`; querySelectorAll and matches() per selector",
        "record": "query: ids querySelectorAll returns in document order; count: their number; "
                  "matches: probe ids (elements with an id) for which matches() holds; "
                  "throws: the exception name when the selector is rejected",
        "markup": MARKUP,
        "probes": ids,
        "results": [{"selector": s, **v} for s, v in zip(cases, values)],
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output} ({len(cases)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
