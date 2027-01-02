#!/usr/bin/env python3
"""Record pinned Chromium 147's default style for the text-and-sections part.

The browser style preset's sheet (`crates/divui/src/user_agent/html.css`) is
written from the HTML Standard's rendering section. This script records what
pinned Chromium 147 computes for the same elements with no author CSS, so the
native test `crates/divui/tests/ua_text_sections_oracle.rs` can compare Div's
preset with it. Chromium is the oracle only: none of its source is read.

Each case is one element on its own standards-mode page with no style sheet.
The script creates it with `document.createElement` (so `xmp`, `listing` and
`plaintext` need no parser), sets its attributes and gives it the text `x`.
It places one copy in the body and one inside a `<div hidden>`, each beside an
`x-ref` element: an unknown element, which no user-agent rule names. For
each copy it records every longhand `getComputedStyle` enumerates whose value
differs from the `x-ref` beside it.

- `computed` is the copy inside the hidden `div`. It is not rendered, so its
  resolved values are computed values; the native test compares these.
- `rendered` is the copy in the body, whose box sizes and margins resolve to
  used values. It is recorded as evidence and is not compared.

The `html` and `body` cases record the page's own root and body, against the
hidden `x-ref`. A case with ancestors builds them first, in both places, and
puts the element and its `x-ref` inside the innermost one: `h1` inside
sectioning elements, at depths 1 and 2.

It runs the pinned Linux Chromium (pass it with --chrome) as the census
harness launches it, with the harness's own environment and CDP helpers.
Computed values do not depend on the platform for these longhands, so there
is no Windows capture.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import urllib.request

sys.path.insert(0, str(Path(__file__).resolve().parent))
import mac_chrome  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fidelity/fixtures/ua-text-sections-v1"
HARNESS = ROOT / "tools/accountability/run_all_pixel_comparisons.py"
CHROMIUM_VERSION = "147.0.7727.50"
WIDTH, HEIGHT = 400, 300

# (case id, tag, attributes), in the sheet's order: 15.3.2 The page, 15.3.3
# Flow content, 15.3.4 Phrasing content, 15.3.6 Sections and headings and
# 15.3.11 The hr element.
CASES: list[tuple[str, str, dict[str, str]]] = [
    ("html", "html", {}),
    ("body", "body", {}),
    *((tag, tag, {}) for tag in (
        "address", "blockquote", "center", "div", "figure", "figcaption", "footer",
        "header", "hr", "listing", "main", "p", "plaintext", "pre", "search", "xmp",
    )),
    ("pre-wrap", "pre", {"wrap": ""}),
    *((tag, tag, {}) for tag in (
        "cite", "dfn", "em", "i", "var", "b", "strong", "code", "kbd", "samp", "tt",
        "big", "small", "sub", "sup", "mark", "abbr", "acronym",
    )),
    ("abbr-title", "abbr", {"title": "t"}),
    ("acronym-title", "acronym", {"title": "t"}),
    *((tag, tag, {}) for tag in ("ins", "u", "del", "s", "strike", "nobr")),
    *((tag, tag, {}) for tag in (
        "article", "aside", "h1", "h2", "h3", "h4", "h5", "h6", "hgroup", "nav", "section",
    )),
    ("hr-align-left", "hr", {"align": "left"}),
    ("hr-align-right", "hr", {"align": "RIGHT"}),
    ("hr-align-center", "hr", {"align": "center"}),
    ("hr-color", "hr", {"color": "red"}),
    ("hr-noshade", "hr", {"noshade": ""}),
]

# (case id, ancestors outermost first, tag): headings inside sectioning
# elements, whose default style browsers have changed over time.
NESTED: list[tuple[str, list[str], str]] = [
    (f"h1-in-{'-'.join(ancestors)}", ancestors, "h1")
    for section in ("article", "aside", "nav", "section")
    for ancestors in ([section], [section, section])
]

PAGE = "<!DOCTYPE html><html><head><title>ua</title></head><body></body></html>"

SCRIPT = """
(() => {
  const [tag, attributes, ancestors] = %s;
  const make = (name, attrs) => {
    const element = document.createElement(name);
    for (const [key, value] of Object.entries(attrs)) element.setAttribute(key, value);
    element.append('x');
    return element;
  };
  const all = (element) => {
    const style = getComputedStyle(element);
    const values = {};
    for (let i = 0; i < style.length; i++) {
      const name = style[i];
      values[name] = style.getPropertyValue(name);
    }
    return values;
  };
  const diff = (element, reference) => {
    const a = all(element), b = all(reference), out = {};
    for (const name of Object.keys(a).sort()) if (a[name] !== b[name]) out[name] = a[name];
    return out;
  };
  const chain = (parent) => {
    for (const name of ancestors) {
      const ancestor = document.createElement(name);
      parent.append(ancestor);
      parent = ancestor;
    }
    return parent;
  };
  const hidden = document.createElement('div');
  hidden.hidden = true;
  document.body.append(hidden);
  const hiddenParent = chain(hidden);
  const hiddenRef = make('x-ref', {});
  hiddenParent.append(hiddenRef);
  const result = {reference: all(hiddenRef)};
  if (tag === 'html' || tag === 'body') {
    const element = tag === 'html' ? document.documentElement : document.body;
    result.computed = diff(element, hiddenRef);
    return JSON.stringify(result);
  }
  const shown = make(tag, attributes), shownRef = make('x-ref', {});
  const shownParent = document.createElement('div');
  document.body.prepend(shownParent);
  chain(shownParent).append(shown, shownRef);
  const unshown = make(tag, attributes);
  hiddenParent.append(unshown);
  result.computed = diff(unshown, hiddenRef);
  result.rendered = diff(shown, shownRef);
  return JSON.stringify(result);
})()
"""


class LinuxChrome:
    """Headless Linux Chrome over CDP, launched as the census harness launches it."""

    def __init__(self, chrome: Path):
        spec = importlib.util.spec_from_file_location("run_all_pixel_comparisons", HARNESS)
        self.harness = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.harness)
        self.chrome = chrome
        self.profile = tempfile.TemporaryDirectory(prefix="div-ua-sheet-oracle-")
        self.process = None
        self.client = None

    def __enter__(self) -> "LinuxChrome":
        h = self.harness
        flags, override = h.device_scale_launch(WIDTH, HEIGHT, 1.0)
        self.process = subprocess.Popen(
            mac_chrome.launch_command([
                str(self.chrome), "--headless", "--disable-gpu", "--no-sandbox", "--no-first-run",
                "--no-default-browser-check", "--remote-debugging-port=0",
                f"--user-data-dir={self.profile.name}", *flags, "about:blank",
            ]),
            env=h.chrome_environment(str(self.chrome.parent)),
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True,
        )
        port = h._wait_for_devtools_endpoint(self.profile.name, self.process, timeout=30)
        self.client = h._CdpWebSocket(h._page_websocket_url(port, timeout=30))
        self.client.command("Page.enable")
        self.client.command("Emulation.setDeviceMetricsOverride", override)
        version = self.client.command("Browser.getVersion")
        if CHROMIUM_VERSION not in version.get("product", ""):
            raise SystemExit(f"unexpected browser version: {version}")
        return self

    def load(self, html: Path) -> None:
        url = "file:" + urllib.request.pathname2url(str(html.resolve()))
        self.client.command("Page.navigate", {"url": url})
        self.evaluate(
            "new Promise(resolve => { const done = () => document.fonts.ready.then(() => "
            "requestAnimationFrame(() => requestAnimationFrame(resolve)));"
            "if (document.readyState === 'complete') done();"
            "else addEventListener('load', done, {once: true}); })",
            await_promise=True,
        )
        # Over a browser scale such as 1.1 the emulated 1 reads 0.99999999.
        metrics = self.evaluate("({width: innerWidth, height: innerHeight, "
                                "dpr: Math.round(devicePixelRatio * 1e6) / 1e6})")
        if metrics != {"width": WIDTH, "height": HEIGHT, "dpr": 1}:
            raise RuntimeError(f"viewport emulation failed: {metrics}")

    def evaluate(self, expression: str, await_promise: bool = False):
        result = self.client.command("Runtime.evaluate", {
            "expression": expression, "awaitPromise": await_promise, "returnByValue": True,
        })
        if "exceptionDetails" in result:
            raise RuntimeError(json.dumps(result["exceptionDetails"])[:500])
        return result.get("result", {}).get("value")

    def __exit__(self, *_exc) -> None:
        if self.client is not None:
            self.harness._close_chromium_client(self.client)
        if self.process is not None:
            self.harness._stop_chromium_process(self.process)
        self.profile.cleanup()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES / "chromium-linux.json")
    args = parser.parse_args()
    if os.name == "nt":
        raise SystemExit("Linux only")

    cases_in = [(case_id, tag, attributes, []) for case_id, tag, attributes in CASES]
    cases_in += [(case_id, tag, {}, ancestors) for case_id, ancestors, tag in NESTED]
    ids = [case[0] for case in cases_in]
    if len(set(ids)) != len(ids):
        raise SystemExit("case ids repeat")
    if args.output.exists():
        raise SystemExit(f"{args.output} exists")
    cases = {}
    reference = None
    with tempfile.TemporaryDirectory(prefix="div-ua-sheet-oracle-pages-") as directory:
        with LinuxChrome(args.chrome) as chrome:
            for case_id, tag, attributes, ancestors in cases_in:
                page = Path(directory) / f"{case_id}.html"
                page.write_text(PAGE, encoding="utf-8")
                chrome.load(page)
                result = json.loads(chrome.evaluate(
                    SCRIPT % json.dumps([tag, attributes, ancestors])))
                if reference is None:
                    reference = result["reference"]
                case = {"tag": tag, "attributes": attributes}
                if ancestors:
                    case["ancestors"] = ancestors
                if result["reference"] != reference:
                    # Inside ancestors, x-ref may inherit other values; keep
                    # them, so the case's differences stay readable.
                    case["reference"] = {
                        name: value for name, value in result["reference"].items()
                        if reference.get(name) != value
                    }
                case["computed"] = result["computed"]
                if "rendered" in result:
                    case["rendered"] = result["rendered"]
                cases[case_id] = case
    record = {
        "chromium": CHROMIUM_VERSION,
        "platform": mac_chrome.PLATFORM,
        "viewport": [WIDTH, HEIGHT],
        "reference": reference,
        "cases": cases,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with open(args.output, "x", encoding="utf-8", newline="\n") as output:
        output.write(json.dumps(record, indent=1) + "\n")
    values = sum(len(case["computed"]) for case in cases.values())
    print(f"{len(cases)} cases, {len(reference)} longhands, "
          f"{values} computed values that differ from x-ref")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
