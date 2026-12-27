#!/usr/bin/env python3
"""Capture how pinned Chromium 147 restyles a page when the system turns dark.

For each `color-scheme` of the root element, one page is opened with the
system set to light. Then only `prefers-color-scheme` changes: to dark, back
to light and to dark again. No style sheet of the page has a media query, so
what changes comes from `light-dark()`, the system colors and the browser's
own styles. After each change the capture reads the computed colors of every
element of `BODY`.

The capture needs no input. Run it in a network namespace whose only
interface is loopback, which CDP needs: `unshare --user --map-root-user
--net`, then bring `lo` up. It runs twice, and both runs must match. The test
`crates/divui/tests/color_scheme_change_oracle.rs` reads the JSON.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import sys
import tempfile

# `python -I` leaves the script's directory off the path; the CDP browser
# comes from the offset-metrics capture.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/color-scheme-change-v1/chromium-linux.json"

ROOTS = ["normal", "light", "dark", "light dark", "only light"]
CHANGES = ["light", "dark", "light", "dark"]
STYLE = """
:root {
    --surface: light-dark(rgb(250, 251, 252), rgb(10, 11, 12));
    --ink: light-dark(rgb(20, 21, 22), rgb(230, 231, 232));
}
body { background-color: var(--surface); color: var(--ink) }
#direct { color: light-dark(rgb(1, 2, 3), rgb(101, 102, 103)) }
#line { border: 1px solid; color: light-dark(rgb(4, 5, 6), rgb(104, 105, 106)) }
#system { background-color: Canvas; color: CanvasText }
#light { color-scheme: light; background-color: var(--surface) }
#dark { color-scheme: dark; background-color: var(--surface) }
#both { color-scheme: light dark; background-color: var(--surface) }
#fixed { background-color: rgb(7, 8, 9) }
"""
BODY = (
    '<p id="inherits">text</p><p id="direct">text <b id="child">bold</b></p><p id="line">text</p>'
    '<p id="system">text</p><div id="light"><p id="in-light">text</p><button id="light-button">b</button></div>'
    '<div id="dark"><p id="in-dark">text</p><button id="dark-button">b</button></div>'
    '<div id="both"><p id="in-both">text</p><button id="both-button">b</button><input id="field"></div>'
    '<p id="fixed">text</p><button id="button">b</button><a id="link" href="#x">link</a>'
)
READ = """
(() => {
  const read = element => {
    const style = getComputedStyle(element);
    return [style.color, style.backgroundColor, style.borderTopColor];
  };
  const out = {body: read(document.body)};
  for (const element of document.body.querySelectorAll('[id]')) out[element.id] = read(element);
  return out;
})()
"""


def capture(chrome: Path, directory: Path) -> dict:
    pages = {}
    with offsets.LinuxChrome(chrome) as browser:
        def prefer(scheme: str) -> None:
            browser.client.command("Emulation.setEmulatedMedia", {
                "features": [{"name": "prefers-color-scheme", "value": scheme}]})

        for scheme in ROOTS:
            page = directory / "scheme.html"
            page.write_text(
                f"<!DOCTYPE html><html style=\"color-scheme: {scheme}\"><head>"
                f"<style>{STYLE}</style></head><body>{BODY}</body></html>", encoding="utf-8")
            prefer("light")
            browser.load(page)
            states = []
            for change in CHANGES:
                prefer(change)
                states.append([change, browser.evaluate(READ)])
            pages[scheme] = states
    return pages


def dump(document: dict) -> str:
    """One line per state, so a changed record shows as one line."""
    def line(value) -> str:
        return json.dumps(value, ensure_ascii=False, separators=(",", ":"))

    out = ["{"]
    for key in ("chromium", "chrome_sha256", "platform", "method", "style", "body"):
        out.append(f' "{key}": {line(document[key])},')
    pages = [f'  "{scheme}": [\n' + ",\n".join(f"   {line(state)}" for state in states) + "\n  ]"
             for scheme, states in document["pages"].items()]
    out.append(' "pages": {\n' + ",\n".join(pages) + "\n }\n}\n")
    return "\n".join(out)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-color-scheme-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    text = dump({
        "chromium": offsets.CHROMIUM_VERSION,
        "chrome_sha256": hashlib.sha256(args.chrome.read_bytes()).hexdigest(),
        "platform": "linux",
        "method": "headless CDP, prefers-color-scheme by Emulation.setEmulatedMedia, no network",
        "style": STYLE,
        "body": BODY,
        "pages": first,
    })
    if json.loads(text)["pages"] != first:
        raise RuntimeError("the written JSON does not read back")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
