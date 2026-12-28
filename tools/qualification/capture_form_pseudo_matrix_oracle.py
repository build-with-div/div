#!/usr/bin/env python3
"""Capture which form pseudo-classes match in pinned Chromium 147.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_form_pseudo_matrix_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 400x300
and 1x, through the browser of the offset-metrics capture. There is no
input: every state change is a script. Each case sets the `innerHTML` of one
container to its markup, so the HTML parser builds the controls, then runs
its scripts one by one (`$` is `document.getElementById`). Before the first
script and after each one the page asks `element.matches(p)` for every
pseudo-class in `PSEUDOS` and every element with an `id` in the container,
in document order. The record lists, per element, the pseudo-classes that
match; a pseudo-class whose `matches()` throws would be listed as
`throws:<name>` (none does in this capture). The capture runs twice and the
two runs must match.

The cases cover inputs of every type, with `required`, `readonly`,
`disabled`, `placeholder`, `min`, `max` and invalid values; `textarea`;
single and multiple `select` with selected and unselected options, a
placeholder option and a disabled `optgroup`; `option` on its own;
`progress` with and without a value; a disabled `fieldset` (with a control
in its first `legend`); `:default` submit buttons in forms; editable and
plain elements; and form validity. Scripts change `.checked`,
`.indeterminate`, `.value`, `selectedIndex`, `.selected`, `.disabled`,
`.readOnly`, attributes and custom validity.

`form-state-pseudo-classes-v1` (Windows, `querySelectorAll` per selector)
already covers `:checked`, `:indeterminate`, `:enabled`, `:disabled`,
`:required`, `:read-only`, `:read-write` and `:placeholder-shown` on one
tree; it has no `:default`, `:optional`, `:valid`, `:invalid`,
`:in-range`, `:out-of-range` or `:autofill`. This capture is the Linux
matrix for all of them.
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
FIXTURE = ROOT / "tests/fidelity/fixtures/form-pseudo-matrix-v1/chromium-linux.json"

PSEUDOS = (":checked", ":indeterminate", ":default", ":enabled", ":disabled", ":required",
           ":optional", ":read-only", ":read-write", ":placeholder-shown", ":valid", ":invalid",
           ":in-range", ":out-of-range", ":autofill")

# (name, markup, scripts). Every script runs after the previous one, in the same tree.
CASES = [
    ("text",
     '<input id=a><input id=b value=x><input id=c placeholder=p><input id=d placeholder=p value=x>'
     '<input id=e placeholder=""><input id=f required><input id=g required value=x>'
     '<input id=h readonly><input id=i disabled><input id=j readonly disabled>'
     '<input id=k required readonly><input id=l required disabled><input id=m pattern="[0-9]+" value=a>'
     '<input id=n placeholder="&#10;">',
     ["$('c').value = 'y'", "$('c').value = ''", "$('f').value = 'z'", "$('h').readOnly = false",
      "$('i').disabled = false", "$('d').value = ''", "$('k').readOnly = false",
      "$('m').value = '12'", "$('a').setAttribute('placeholder', 'q')"]),
    ("email",
     '<input type=email id=a value="x@y"><input type=email id=b value=nope><input type=email id=c>'
     '<input type=email id=d required><input type=email id=e multiple value="a@b, c@d">'
     '<input type=email id=f value="a@b, c@d">',
     ["$('b').value = 'ok@x'", "$('a').value = 'bad'", "$('d').value = 'a@b'"]),
    ("number",
     '<input type=number id=a min=0 max=10 value=5><input type=number id=b min=0 max=10 value=20>'
     '<input type=number id=c min=0 max=10 value=-1><input type=number id=d min=0 max=10>'
     '<input type=number id=e value=5><input type=number id=f step=2 value=3>'
     '<input type=number id=g min=10 max=0 value=5><input type=number id=h readonly min=0 max=10 value=20>'
     '<input type=number id=i disabled min=0 max=10 value=20><input type=number id=j min=0 value=-5 required>'
     '<input type=number id=k placeholder=p min=0 max=10>',
     ["$('a').value = '11'", "$('b').value = '3'", "$('d').value = 'abc'", "$('d').value = '0'",
      "$('i').disabled = false", "$('h').readOnly = false", "$('b').setAttribute('max', '2')",
      "$('j').removeAttribute('min')"]),
    ("range",
     '<input type=range id=a><input type=range id=b min=0 max=10 value=20>'
     '<input type=range id=c min=10 max=0><input type=range id=d required disabled>',
     ["$('a').value = '200'", "$('b').setAttribute('max', '5')"]),
    ("date",
     '<input type=date id=a min=2020-01-01 max=2020-12-31 value=2020-06-01>'
     '<input type=date id=b min=2020-01-01 max=2020-12-31 value=2021-01-01>'
     '<input type=date id=c value=bogus><input type=date id=d required><input type=date id=e readonly>'
     '<input type=date id=f placeholder=p><input type=date id=g min=2020-01-01>',
     ["$('b').value = '2020-02-02'", "$('d').value = '2020-01-01'", "$('g').value = '2019-01-01'"]),
    ("other-types",
     '<input type=password id=pw placeholder=p><input type=search id=se placeholder=p>'
     '<input type=tel id=te placeholder=p required><input type=url id=ur value=nope>'
     '<input type=time id=ti min=10:00 max=12:00 value=13:00><input type=datetime-local id=dl value=2020-01-01T10:00>'
     '<input type=month id=mo min=2020-01 value=2019-12><input type=week id=wk value=2020-W10>'
     '<input type=color id=co placeholder=p required><input type=file id=fi required>'
     '<input type=hidden id=hi required><input type=submit id=su required><input type=reset id=re>'
     '<input type=button id=bu readonly><input type=image id=im alt=x><input type=checkbox id=cb placeholder=p readonly>'
     '<input type=radio id=ra readonly><input type=bogus id=bo placeholder=p><input type=TEXT id=up readonly>',
     ["$('ur').value = 'https://x'", "$('ti').value = '11:00'", "$('pw').value = 's'",
      "$('bo').type = 'number'", "$('hi').type = 'text'"]),
    ("checkbox",
     '<input type=checkbox id=a><input type=checkbox id=b checked><input type=checkbox id=c required>'
     '<input type=checkbox id=d required checked><input type=checkbox id=e disabled checked>'
     '<input type=checkbox id=f readonly><input type=checkbox id=g checked disabled required>',
     ["$('a').checked = true", "$('a').indeterminate = true", "$('b').checked = false",
      "$('b').removeAttribute('checked')", "$('a').checked = false", "$('c').checked = true",
      "$('f').setAttribute('checked', '')", "$('a').indeterminate = false",
      "$('e').indeterminate = true", "$('c').setAttribute('checked', '')"]),
    ("radio",
     '<input type=radio name=g id=a><input type=radio name=g id=b checked>'
     '<input type=radio name=r id=c required><input type=radio name=r id=d>'
     '<input type=radio name=s id=e><input type=radio id=f><input type=radio name=t id=h disabled required>',
     ["$('a').checked = true", "$('d').checked = true", "$('e').indeterminate = true",
      "$('e').checked = true", "$('b').checked = true", "$('d').checked = false",
      "$('f').checked = true", "$('a').removeAttribute('name')"]),
    ("textarea",
     '<textarea id=a></textarea><textarea id=b>x</textarea><textarea id=c placeholder=p></textarea>'
     '<textarea id=d required></textarea><textarea id=e readonly></textarea><textarea id=f disabled></textarea>'
     '<textarea id=g maxlength=1>abc</textarea><textarea id=h required readonly></textarea>'
     '<textarea id=i placeholder=p>&#10;</textarea>',
     ["$('c').value = 'x'", "$('d').value = 'y'", "$('e').readOnly = false", "$('c').value = ''",
      "$('f').disabled = false"]),
    ("select-single",
     '<select id=a><option id=a1>1<option id=a2>2</select>'
     '<select id=b><option id=b1>1<option id=b2 selected>2</select>'
     '<select id=c required><option id=c1 value="">pick<option id=c2>x</select>'
     '<select id=d disabled><option id=d1>1</select>'
     '<select id=e><optgroup id=eg disabled label=g><option id=e1>1</optgroup>'
     '<option id=e2 disabled>2<option id=e3>3</select>'
     '<select id=f required size=2><option id=f1 value="">-<option id=f2>x</select>'
     '<select id=g required><option id=g1 value="" disabled selected>-<option id=g2>x</select>'
     '<select id=h></select><select id=i required></select>',
     ["$('a').selectedIndex = 1", "$('a').selectedIndex = -1", "$('c').selectedIndex = 1",
      "$('c').value = ''", "$('b').selectedIndex = 0", "$('eg').disabled = false",
      "$('f').selectedIndex = 1", "$('g').selectedIndex = 1", "$('b2').removeAttribute('selected')",
      "$('a1').setAttribute('selected', '')"]),
    ("select-multiple",
     '<select id=a multiple><option id=a1>1<option id=a2>2</select>'
     '<select id=b multiple required><option id=b1>1<option id=b2 selected>2</select>'
     '<select id=c multiple required><option id=c1>1</select>'
     '<select id=d multiple><optgroup id=dg label=g disabled><option id=d1 selected>1</optgroup></select>',
     ["$('a1').selected = true", "$('b2').selected = false", "$('c').selectedIndex = 0",
      "$('a').selectedIndex = -1", "$('a2').selected = true", "$('dg').disabled = false"]),
    ("option-alone",
     '<option id=o1 selected>x</option><option id=o2 disabled>y</option>'
     '<optgroup id=og disabled><option id=o3>z</option></optgroup>'
     '<datalist id=dl><option id=o4 value=v selected></datalist>',
     ["$('o2').selected = true"]),
    ("progress-meter-output",
     '<progress id=a></progress><progress id=b value=0.5></progress><progress id=c max=10 value=20></progress>'
     '<meter id=m value=0.5></meter><output id=o>x</output><label id=l>x</label>',
     ["$('b').removeAttribute('value')", "$('a').value = 0.3"]),
    ("fieldset",
     '<form id=f><fieldset id=fs disabled><legend id=lg><input id=li></legend><input id=a required>'
     '<button id=bt>b</button><select id=s><option id=s1>1</select><textarea id=t></textarea>'
     '<fieldset id=inner><input id=ii></fieldset></fieldset>'
     '<fieldset id=fs2><input id=b required></fieldset></form>',
     ["$('fs').disabled = false", "$('b').value = 'x'", "$('a').value = 'x'", "$('fs').disabled = true",
      "$('inner').disabled = true"]),
    ("buttons-default",
     '<form id=f><button id=b1 type=button>x</button><button id=b2>s</button><input type=submit id=s3>'
     '<button id=b4 disabled>d</button><button id=b5 type=reset>r</button></form><button id=out>o</button>'
     '<form id=f2><input type=submit id=t1 disabled><input type=image id=t2 alt=i></form>'
     '<form id=f3><button id=u1 type=menu>m</button><button id=u2 type=bogus>b</button></form>',
     ["$('b2').type = 'button'", "$('s3').type = 'text'", "$('t1').disabled = false"]),
    ("editable",
     '<div id=a>x</div><div id=b contenteditable>x</div><div id=c contenteditable=false>x</div>'
     '<div contenteditable id=p><span id=d>x</span></div><p id=e contenteditable=plaintext-only>x</p>'
     '<div id=f tabindex=0>x</div><a id=g href=#>x</a><button id=h>x</button><input id=i>'
     '<div contenteditable id=q><input id=j readonly><span id=k contenteditable=false>x</span></div>',
     ["$('b').contentEditable = 'false'", "$('a').contentEditable = 'true'"]),
    ("form-validity",
     '<form id=f><input id=a required></form><form id=g novalidate><input id=b required></form>'
     '<form id=h><input id=c disabled required></form>',
     ["$('a').value = 'x'", "$('a').setCustomValidity('bad')", "$('a').setCustomValidity('')",
      "$('b').value = 'x'", "$('c').setCustomValidity('bad')"]),
]

PAGE = """<!doctype html><meta charset=utf-8><style>body{margin:0;font:10px 'DejaVu Sans'}</style>
<body><div id=box></div><script>
const $ = id => document.getElementById(id);
const PSEUDOS = %s;
window.probe = () => {
  const out = [];
  for (const e of document.getElementById('box').querySelectorAll('[id]')) {
    const hit = [];
    for (const p of PSEUDOS) {
      try { if (e.matches(p)) hit.push(p); } catch (x) { hit.push('throws:' + p); }
    }
    out.push([e.id, hit]);
  }
  return out;
};
window.runCase = (markup, scripts) => {
  const box = document.getElementById('box');
  box.innerHTML = markup;
  const states = [probe()];
  for (const s of scripts) { (0, eval)(s); states.push(probe()); }
  box.innerHTML = '';
  return states;
};
</script>"""


def capture(chrome: Path, directory: Path) -> list:
    path = directory / "page.html"
    path.write_text(PAGE % json.dumps(list(PSEUDOS)), encoding="utf-8")
    out = []
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(path)
        for _name, markup, scripts in CASES:
            out.append(browser.evaluate(f"runCase({json.dumps(markup)}, {json.dumps(scripts)})"))
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-form-pseudo-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    results = []
    for (name, markup, scripts), states in zip(CASES, first):
        steps = [{"script": None, "matches": dict(states[0])}]
        for script, state in zip(scripts, states[1:]):
            steps.append({"script": script, "matches": dict(state)})
        results.append({"name": name, "markup": markup, "steps": steps})
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP at 400x300 and 1x, no input, no network; each case's markup is set "
                  "as the innerHTML of one div, then its scripts run in order ($ is "
                  "document.getElementById); element.matches(p) for every pseudo-class before the "
                  "first script and after each",
        "pseudo_classes": list(PSEUDOS),
        "record": "per step, for every element with an id in document order, the pseudo-classes "
                  "it matches; 'throws:<p>' when matches() threw",
        "results": results,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    probes = sum(len(step["matches"]) for case in results for step in case["steps"])
    print(f"wrote {args.output} ({len(results)} cases, "
          f"{sum(len(c['steps']) for c in results)} steps, {probes} element probes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
