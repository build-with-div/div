#!/usr/bin/env python3
"""Capture which element pinned Chromium 147 focuses when a `dialog` opens.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_dialog_focus_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 1x, with
no input. Each case loads a fresh page, puts its markup into `#host`, waits
two animation frames, takes the focus off any element and opens the dialog by
script, then records `document.activeElement` straight afterwards: `#id`, or
`body` when no element is focused. The capture runs twice and the two runs
must match. The groups:

- `nested`: an outer dialog (`#outer`) that holds another dialog (`#inner`),
  open or closed, with and without `autofocus`;
- `dialog_autofocus`: `autofocus` on the dialog that opens, with two controls;
- `scroller`: a dialog (`#d`) whose scroll container (`#sc`) overflows or not;
- `skipped_by_tab`: a first focusable descendant that sequential navigation
  skips (`tabindex="-1"`), with a `tabindex="0"` control.

Each of these opens the dialog once with `showModal()` and once with
`show()`. The group `inert` opens `#A` with `showModal()` and then calls
`show()` on `#B`, outside or inside `#A`, and records the focus after each
call and whether `#B` is open. The group `not_rendered` first opens `#A`
with `showModal()` or focuses `#outside`, then opens `#B`, which is not
rendered (`display: none` or `visibility: hidden`), and records the same.

The unit tests in `crates/div-engine/src/dialog.rs` hold these values.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

# `python -I` leaves the script's directory off the path; the CDP browser
# comes from the offset-metrics capture.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/dialog-focus-v1/chromium-linux.json"

PAGE = """<!doctype html><meta charset=utf-8><style>
body{margin:0;font:16px sans-serif} dialog{margin:4px} button{display:block;margin:4px}
.sc{overflow:auto;width:120px;height:40px;white-space:nowrap;border:1px solid #000}
.wide{display:inline-block;width:600px}
.none{display:none} .hidden{visibility:hidden}
</style><div id=host></div>"""

OPENED = {
    "nested": ("outer", {
        "closed-inner-autofocus-then-button":
            "<dialog id=outer><dialog id=inner><button id=ia autofocus>ia</button></dialog><button id=ob>ob</button></dialog>",
        "closed-inner-autofocus-only":
            "<dialog id=outer><dialog id=inner><button id=ia autofocus>ia</button></dialog></dialog>",
        "closed-inner-button-then-button":
            "<dialog id=outer><dialog id=inner><button id=ib>ib</button></dialog><button id=ob>ob</button></dialog>",
        "closed-inner-button-only":
            "<dialog id=outer><dialog id=inner><button id=ib>ib</button></dialog></dialog>",
        "open-inner-autofocus-then-button":
            "<dialog id=outer><dialog id=inner open><button id=ia autofocus>ia</button></dialog><button id=ob>ob</button></dialog>",
        "open-inner-autofocus-only":
            "<dialog id=outer><dialog id=inner open><button id=ia autofocus>ia</button></dialog></dialog>",
        "open-inner-button-then-button":
            "<dialog id=outer><dialog id=inner open><button id=ib>ib</button></dialog><button id=ob>ob</button></dialog>",
        "open-inner-button-only":
            "<dialog id=outer><dialog id=inner open><button id=ib>ib</button></dialog></dialog>",
        "button-then-closed-inner-autofocus":
            "<dialog id=outer><button id=ob>ob</button><dialog id=inner><button id=ia autofocus>ia</button></dialog></dialog>",
        "button-then-open-inner-autofocus":
            "<dialog id=outer><button id=ob>ob</button><dialog id=inner open><button id=ia autofocus>ia</button></dialog></dialog>",
        "outer-autofocus-attr-with-open-inner-autofocus":
            "<dialog id=outer autofocus><dialog id=inner open><button id=ia autofocus>ia</button></dialog><button id=ob>ob</button></dialog>",
        "inner-dialog-autofocus-attr":
            "<dialog id=outer><dialog id=inner open autofocus><button id=ib>ib</button></dialog><button id=ob>ob</button></dialog>",
        "autofocus-after-open-inner":
            "<dialog id=outer><dialog id=inner open><button id=ib>ib</button></dialog><button id=oa autofocus>oa</button></dialog>",
        "autofocus-after-closed-inner":
            "<dialog id=outer><dialog id=inner><button id=ib>ib</button></dialog><button id=oa autofocus>oa</button></dialog>",
        "no-focusable":
            "<dialog id=outer><dialog id=inner open><p>text</p></dialog><p>text</p></dialog>",
    }),
    "dialog_autofocus": ("outer", {
        "dialog-autofocus-with-button": "<dialog id=outer autofocus><button id=ob>ob</button></dialog>",
        "dialog-autofocus-no-focusable": "<dialog id=outer autofocus><p>text</p></dialog>",
        "control-no-autofocus-with-button": "<dialog id=outer><button id=ob>ob</button></dialog>",
        "control-no-autofocus-no-focusable": "<dialog id=outer><p>text</p></dialog>",
    }),
    "scroller": ("d", {
        "a-scroller-with-text-then-button":
            "<dialog id=d><div class=sc id=sc><span class=wide>plain text</span></div><button id=b1>b1</button></dialog>",
        "b-scroller-with-button-then-button":
            "<dialog id=d><div class=sc id=sc><button id=in>in</button><span class=wide>w</span></div><button id=b2>b2</button></dialog>",
        "c-scroller-with-text-only":
            "<dialog id=d><div class=sc id=sc><span class=wide>plain text</span></div></dialog>",
        "control-no-overflow-text-then-button":
            "<dialog id=d><div class=sc id=sc><span>short</span></div><button id=b1>b1</button></dialog>",
    }),
    "skipped_by_tab": ("d", {
        "a-tabindex-minus-one-div-then-button":
            "<dialog id=d><div id=t tabindex=-1>t</div><button id=b>b</button></dialog>",
        "b-tabindex-minus-one-button-then-button":
            "<dialog id=d><button id=t tabindex=-1>t</button><button id=b>b</button></dialog>",
        "c-tabindex-minus-one-div-only":
            "<dialog id=d><div id=t tabindex=-1>t</div></dialog>",
        "d-tabindex-minus-one-in-span-then-input":
            "<dialog id=d><span><a id=t href=#x tabindex=-1>t</a></span><input id=b></dialog>",
        "control-tabindex-zero-div-then-button":
            "<dialog id=d><div id=t tabindex=0>t</div><button id=b>b</button></dialog>",
    }),
}
INERT = {
    "B-outside-modal-A":
        "<dialog id=A><button id=a1>a1</button></dialog><dialog id=B><button id=b1>b1</button></dialog>",
    "B-inside-modal-A":
        "<dialog id=A><button id=a1>a1</button><dialog id=B><button id=b1>b1</button></dialog></dialog>",
}
NOT_RENDERED = {
    "modal-A-then-show-display-none-B": ("A", "show",
        "<dialog id=A><button id=a1>a1</button></dialog><dialog id=B class=none><button id=b1>b1</button></dialog>"),
    "modal-A-then-show-visibility-hidden-B": ("A", "show",
        "<dialog id=A><button id=a1>a1</button></dialog><dialog id=B class=hidden><button id=b1>b1</button></dialog>"),
    "outside-then-show-display-none-B": ("outside", "show",
        "<button id=outside>outside</button><dialog id=B class=none><button id=b1>b1</button></dialog>"),
    "outside-then-show-visibility-hidden-B": ("outside", "show",
        "<button id=outside>outside</button><dialog id=B class=hidden><button id=b1>b1</button></dialog>"),
    "outside-then-show-display-none-B-nothing-focusable": ("outside", "show",
        "<button id=outside>outside</button><dialog id=B class=none><p>text</p></dialog>"),
    "outside-then-showModal-display-none-B": ("outside", "showModal",
        "<button id=outside>outside</button><dialog id=B class=none><button id=b1>b1</button></dialog>"),
    "outside-then-showModal-visibility-hidden-B": ("outside", "showModal",
        "<button id=outside>outside</button><dialog id=B class=hidden><button id=b1>b1</button></dialog>"),
    "modal-A-then-showModal-display-none-B": ("A", "showModal",
        "<dialog id=A><button id=a1>a1</button></dialog><dialog id=B class=none><button id=b1>b1</button></dialog>"),
    "control-outside-then-show-rendered-B": ("outside", "show",
        "<button id=outside>outside</button><dialog id=B><button id=b1>b1</button></dialog>"),
}

PREPARE = """(async () => {{
  document.getElementById('host').innerHTML = {markup};
  await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
  if (document.activeElement && document.activeElement !== document.body) document.activeElement.blur();
}})()"""
FOCUSED = """(() => {{ const e = document.activeElement;
  return !e || e === document.body ? 'body' : (e.id ? '#' + e.id : e.localName); }})()"""
OPEN = "document.getElementById({dialog}).{method}()"


def capture(chrome: Path, directory: Path) -> dict:
    page = directory / "page.html"
    page.write_text(PAGE, encoding="utf-8")
    focused = FOCUSED.format()
    results: dict = {}
    with offsets.LinuxChrome(chrome) as browser:
        for group, (dialog, cases) in OPENED.items():
            for method in ("showModal", "show"):
                for case, markup in cases.items():
                    browser.load(page)
                    browser.evaluate(PREPARE.format(markup=json.dumps(markup)), await_promise=True)
                    browser.evaluate(OPEN.format(dialog=json.dumps(dialog), method=method))
                    results.setdefault(group, {})[f"{method}/{case}"] = browser.evaluate(focused)
        for case, markup in INERT.items():
            browser.load(page)
            browser.evaluate(PREPARE.format(markup=json.dumps(markup)), await_promise=True)
            browser.evaluate(OPEN.format(dialog=json.dumps("A"), method="showModal"))
            after_a = browser.evaluate(focused)
            browser.evaluate(OPEN.format(dialog=json.dumps("B"), method="show"))
            results.setdefault("inert", {})[case] = {
                "focused_after_A_showModal": after_a,
                "focused_after_B_show": browser.evaluate(focused),
                "B_open": browser.evaluate("document.getElementById('B').open"),
            }
        for case, (first, method, markup) in NOT_RENDERED.items():
            browser.load(page)
            browser.evaluate(PREPARE.format(markup=json.dumps(markup)), await_promise=True)
            if first == "A":
                browser.evaluate(OPEN.format(dialog=json.dumps("A"), method="showModal"))
            else:
                browser.evaluate("document.getElementById('outside').focus()")
            before = browser.evaluate(focused)
            browser.evaluate(OPEN.format(dialog=json.dumps("B"), method=method))
            results.setdefault("not_rendered", {})[case] = {
                "focused_before": before,
                "focused_after_B": browser.evaluate(focused),
                "B_open": browser.evaluate("document.getElementById('B').open"),
            }
    return results


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-dialog-focus-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP, script calls only, no input, no network",
        "page": PAGE,
        "record": "document.activeElement right after the call: '#id', or 'body' when no element is focused",
        "cases": {
            "opened": {group: {"dialog": "#" + dialog, "markup": cases} for group, (dialog, cases) in OPENED.items()},
            "inert": {"steps": "A.showModal(), then B.show()", "markup": INERT},
            "not_rendered": {
                "steps": "A.showModal() or #outside focused, then B opened by the named method",
                "cases": {case: {"first": first, "B": method, "markup": markup}
                          for case, (first, method, markup) in NOT_RENDERED.items()},
            },
        },
        "results": first,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
