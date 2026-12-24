#!/usr/bin/env python3
"""Record pinned Chromium 147's geometry of the html and body elements.

S6c builds a Div document's root as the HTML Standard's `html` and `body`
elements under the viewport. This script records what pinned Chromium 147
computes for them on standards-mode pages with no style sheet, at a 640x360
viewport (a size no other oracle uses), so the native test
`crates/divui/tests/document_root_oracle.rs` can compare a Div document under
`StylePreset::BROWSER`. Chromium is the oracle only: none of its source is
read.

Each case is one page whose body gets the case's children, made with
`document.createElement` and sized with a `style` attribute: no child, a
100px block, a 1000px block that overflows the viewport, a `p` holding a
20px block (its margins collapse with the body's), and a body with an author
`margin: 0`. For `html` and `body` the script records the bounding client
rectangle, the client, scroll and offset sizes and offsets, and the computed
margins, width and height.

It runs the pinned Linux Chromium (pass it with --chrome) as the census
harness launches it, with the harness's own environment and CDP helpers.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import tempfile
import urllib.request

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fidelity/fixtures/document-root-v1"
HARNESS = ROOT / "tools/accountability/run_all_pixel_comparisons.py"
CHROMIUM_VERSION = "147.0.7727.50"
WIDTH, HEIGHT = 640, 360

# (case id, body attributes, children). Each child is (tag, style, children).
CASES: list[tuple[str, dict[str, str], list]] = [
    ("empty", {}, []),
    ("block-100", {}, [("div", "height: 100px", [])]),
    ("block-1000", {}, [("div", "height: 1000px", [])]),
    ("p-block-20", {}, [("p", "", [("div", "height: 20px", [])])]),
    ("body-margin-0", {"style": "margin: 0"}, [("div", "height: 100px", [])]),
]

PAGE = "<!DOCTYPE html><html><head><title>root</title></head><body></body></html>"

SCRIPT = """
(() => {
  const [bodyAttributes, children] = %s;
  const build = (parent, [tag, style, kids]) => {
    const element = document.createElement(tag);
    if (style) element.setAttribute('style', style);
    for (const kid of kids) build(element, kid);
    parent.append(element);
  };
  for (const [key, value] of Object.entries(bodyAttributes)) document.body.setAttribute(key, value);
  for (const child of children) build(document.body, child);
  const measure = (element) => {
    const rect = element.getBoundingClientRect();
    const style = getComputedStyle(element);
    const values = {
      rect: [rect.x, rect.y, rect.width, rect.height],
      client: [element.clientLeft, element.clientTop, element.clientWidth, element.clientHeight],
      scroll: [element.scrollWidth, element.scrollHeight],
      offset: [element.offsetLeft, element.offsetTop, element.offsetWidth, element.offsetHeight],
    };
    for (const name of ['margin-top', 'margin-right', 'margin-bottom', 'margin-left',
                        'width', 'height', 'display']) {
      values[name] = style.getPropertyValue(name);
    }
    return values;
  };
  return JSON.stringify({
    html: measure(document.documentElement),
    body: measure(document.body),
    viewport: [innerWidth, innerHeight],
  });
})()
"""


class LinuxChrome:
    """Headless Linux Chrome over CDP, launched as the census harness launches it."""

    def __init__(self, chrome: Path):
        spec = importlib.util.spec_from_file_location("run_all_pixel_comparisons", HARNESS)
        self.harness = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.harness)
        self.chrome = chrome
        self.profile = tempfile.TemporaryDirectory(prefix="div-root-oracle-")
        self.process = None
        self.client = None

    def __enter__(self) -> "LinuxChrome":
        h = self.harness
        flags, override = h.device_scale_launch(WIDTH, HEIGHT, 1.0)
        self.process = subprocess.Popen(
            [str(self.chrome), "--headless", "--disable-gpu", "--no-sandbox", "--no-first-run",
             "--no-default-browser-check", "--remote-debugging-port=0",
             f"--user-data-dir={self.profile.name}", *flags, "about:blank"],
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
        metrics = self.evaluate("({width: innerWidth, height: innerHeight, dpr: devicePixelRatio})")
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
    ids = [case_id for case_id, _, _ in CASES]
    if len(set(ids)) != len(ids):
        raise SystemExit("case ids repeat")
    if args.output.exists():
        raise SystemExit(f"{args.output} exists")
    cases = {}
    with tempfile.TemporaryDirectory(prefix="div-root-oracle-pages-") as directory:
        with LinuxChrome(args.chrome) as chrome:
            for case_id, body_attributes, children in CASES:
                page = Path(directory) / f"{case_id}.html"
                page.write_text(PAGE, encoding="utf-8")
                chrome.load(page)
                result = json.loads(chrome.evaluate(
                    SCRIPT % json.dumps([body_attributes, children])))
                if result.pop("viewport") != [WIDTH, HEIGHT]:
                    raise SystemExit(f"{case_id}: the viewport changed")
                cases[case_id] = {
                    "body_attributes": body_attributes,
                    "children": children,
                    **result,
                }
    record = {
        "chromium": CHROMIUM_VERSION,
        "platform": "linux",
        "viewport": [WIDTH, HEIGHT],
        "cases": cases,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with open(args.output, "x", encoding="utf-8", newline="\n") as output:
        output.write(json.dumps(record, indent=1) + "\n")
    print(f"{len(cases)} cases")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
