#!/usr/bin/env python3
"""Capture which installed font pinned Windows Chromium 147 uses for each generic family.

Run it on Windows with the pinned Chrome-for-Testing 147.0.7727.50:

    python tools/qualification/capture_generic_families_windows_oracle.py \
        --chrome PATH\\chrome.exe --profile-root DIR

It drives the browser headless through CDP at 800x600 and 1x, with no
input, loading only a local file. Every run starts Chrome with a new
profile folder under `--profile-root` (the folder must not exist yet) and
leaves it in place.

For each family in `FAMILIES` (and for no `font-family` declaration at all,
`null`), and each text sample in `SAMPLES`, a block holds the sample as its
only child text, with the sample's `lang` attribute (none for `latin`,
`cjk`, and the bare script samples). The record is:

- `fonts`: `CSS.getPlatformFontsForNode` on the block, the list of
  {familyName, postScriptName, isCustomFont, glyphCount} Chrome used for
  its text;
- `computed`: `getComputedStyle().fontFamily`;
- `width`: the block's text width (`Range.getBoundingClientRect().width` of
  its contents).

`SIZES` records `getComputedStyle().fontSize` for plain blocks, `<code>`,
`<pre>`, `<kbd>`, `<samp>`, `<tt>` and blocks with monospace and other
family lists, which shows Chrome's default and default monospace sizes.

The fixture records the Windows build (`ver`) and `navigator.languages`;
the fonts depend on the fonts installed on the capturing system. `style-facts-v1` records
only whether each generic keyword parses, on Linux. The capture runs twice
and the two runs must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import windows_chrome  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/generic-families-windows-v1/chromium-windows.json"
WIDTH, HEIGHT = 800, 600
EXTRA_FLAGS = ("--disable-background-networking", "--disable-component-update", "--disable-sync",
               "--metrics-recording-only", "--disable-default-apps")

FAMILIES = [None, "serif", "sans-serif", "monospace", "cursive", "fantasy", "system-ui", "ui-serif",
            "ui-sans-serif", "ui-monospace", "ui-rounded", "math", "emoji", "fangsong"]

# name -> (lang attribute or None, text)
SAMPLES = {
    "latin": (None, "Hamburgefonstiv 0123"),
    "cjk": (None, "汉字"),
    "cjk-zh-CN": ("zh-CN", "汉字"),
    "cjk-ja": ("ja", "汉字"),
    "cjk-ko": ("ko", "汉字"),
    "cjk-zh-TW": ("zh-TW", "汉字"),
    "arabic": (None, "مرحبا بالعالم"),
    "arabic-ar": ("ar", "مرحبا بالعالم"),
    "cyrillic": (None, "Привет мир"),
    "cyrillic-ru": ("ru", "Привет мир"),
    "greek": (None, "Γειά σου κόσμε"),
    "greek-el": ("el", "Γειά σου κόσμε"),
    "hebrew": (None, "שלום עולם"),
    "hebrew-he": ("he", "שלום עולם"),
    "thai": (None, "สวัสดีชาวโลก"),
    "thai-th": ("th", "สวัสดีชาวโลก"),
}

# id -> markup; each element with that id is read
SIZES = {
    "div": "<div id=div>x</div>",
    "div-medium": '<div id=div-medium style="font-size:medium">x</div>',
    "code": "<div><code id=code>x</code></div>",
    "pre": "<pre id=pre>x</pre>",
    "kbd": "<div><kbd id=kbd>x</kbd></div>",
    "samp": "<div><samp id=samp>x</samp></div>",
    "tt": "<div><tt id=tt>x</tt></div>",
    "monospace": '<div id=monospace style="font-family:monospace">x</div>',
    "monospace-monospace": '<div id=monospace-monospace style="font-family:monospace, monospace">x</div>',
    "monospace-serif": '<div id=monospace-serif style="font-family:monospace, serif">x</div>',
    "serif-monospace": '<div id=serif-monospace style="font-family:serif, monospace">x</div>',
    "ui-monospace": '<div id=ui-monospace style="font-family:ui-monospace">x</div>',
    "courier-new": '<div id=courier-new style="font-family:\'Courier New\'">x</div>',
    "monospace-medium": '<div id=monospace-medium style="font-family:monospace;font-size:medium">x</div>',
    "monospace-1em": '<div id=monospace-1em style="font-family:monospace;font-size:1em">x</div>',
    "monospace-child": '<div style="font-family:monospace"><span id=monospace-child '
                       'style="font-family:serif">x</span></div>',
    "code-serif": '<div><code id=code-serif style="font-family:serif">x</code></div>',
    "code-in-20px": '<div style="font-size:20px"><code id=code-in-20px>x</code></div>',
}


def cases() -> list[tuple[str | None, str]]:
    return [(family, sample) for family in FAMILIES for sample in SAMPLES]


def page() -> str:
    parts = []
    for i, (family, sample) in enumerate(cases()):
        lang, text = SAMPLES[sample]
        attrs = f" lang={lang}" if lang else ""
        if family is not None:
            attrs += f' style="font-family:{family}"'
        parts.append(f"<div id=c{i}{attrs}>{text}</div>")
    return ("<!doctype html><meta charset=utf-8><style>html, body { margin: 0 } "
            "div[id^=c] { white-space: nowrap }</style><body>" + "".join(parts)
            + "".join(SIZES.values()) + "</body>")


class ProfileChrome(windows_chrome.WindowsChrome):
    """The pinned browser with a given new profile folder, which is kept."""

    def __init__(self, chrome: Path, profile: Path):
        self._harness = windows_chrome._harness()
        self.chrome = windows_chrome.verify_chrome(chrome)
        self.width, self.height, self.scale = WIDTH, HEIGHT, 1.0
        self.extra_args = EXTRA_FLAGS
        self.process = None
        self.client = None
        profile.mkdir(parents=True, exist_ok=False)
        self.profile = str(profile)

    def __exit__(self, *_exc) -> None:
        if self.client is not None:
            try:
                self.client.command("Browser.close")
            except Exception:
                pass
            self._harness._close_chromium_client(self.client)
        if self.process is not None:
            try:
                self.process.wait(timeout=30)
            except subprocess.TimeoutExpired:
                subprocess.run(["taskkill", "/F", "/PID", str(self.process.pid)], capture_output=True)
                self.process.wait(timeout=10)


def capture(chrome: Path, profile: Path, page_path: Path) -> dict:
    with ProfileChrome(chrome, profile) as browser:
        browser.load(page_path)
        client = browser.client
        client.command("DOM.enable")
        client.command("CSS.enable")
        root = client.command("DOM.getDocument", {"depth": 0})["root"]["nodeId"]
        results = []
        for i in range(len(cases())):
            node = client.command("DOM.querySelector", {"nodeId": root, "selector": f"#c{i}"})["nodeId"]
            fonts = client.command("CSS.getPlatformFontsForNode", {"nodeId": node})["fonts"]
            info = browser.evaluate(
                f"(() => {{ const e = document.getElementById('c{i}'); const r = new Range();"
                f" r.selectNodeContents(e); return {{computed: getComputedStyle(e).fontFamily,"
                f" width: r.getBoundingClientRect().width}}; }})()")
            results.append({"fonts": fonts, **info})
        sizes = browser.evaluate(
            "(ids => Object.fromEntries(ids.map(id => { const e = document.getElementById(id);"
            " const cs = getComputedStyle(e); return [id, {font_size: cs.fontSize,"
            " font_family: cs.fontFamily}]; })))(" + json.dumps(list(SIZES)) + ")")
        version = client.command("Browser.getVersion")
        languages = browser.evaluate("navigator.languages")
    return {"results": results, "sizes": sizes, "user_agent": version.get("userAgent"),
            "languages": languages}


def windows_build() -> str:
    out = subprocess.run(["cmd", "/c", "ver"], capture_output=True, text=True, check=True).stdout
    return out.strip()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, default=windows_chrome.DEFAULT_CHROME)
    parser.add_argument("--profile-root", type=Path, required=True,
                        help="a folder for new browser profiles; each run makes run-N in it")
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    root = args.profile_root.resolve()
    root.mkdir(parents=True, exist_ok=True)
    page_path = root / "page.html"
    html = page()
    if page_path.exists():
        if page_path.read_text(encoding="utf-8") != html:
            raise SystemExit(f"{page_path} exists with other content")
    else:
        page_path.write_text(html, encoding="utf-8", newline="\n")
    runs = sorted(int(p.name[4:]) for p in root.glob("run-*") if p.name[4:].isdigit())
    start = (runs[-1] if runs else 0) + 1
    first = capture(args.chrome, root / f"run-{start}", page_path)
    second = capture(args.chrome, root / f"run-{start + 1}", page_path)
    if first != second:
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": windows_chrome.CHROMIUM_VERSION,
        "platform": "windows",
        "windows_build": windows_build(),
        "user_agent": first["user_agent"],
        "navigator_languages": first["languages"],
        "method": "headless CDP at 800x600 and 1x, no input, local file only; flags as in "
                  "windows_chrome.WindowsChrome plus " + " ".join(EXTRA_FLAGS),
        "page": html,
        "samples": {name: {"lang": lang, "text": text} for name, (lang, text) in SAMPLES.items()},
        "record": "fonts = CSS.getPlatformFontsForNode on the block (familyName, postScriptName, "
                  "isCustomFont, glyphCount); computed = getComputedStyle fontFamily; width = "
                  "Range.getBoundingClientRect width of the block's text; family null = no "
                  "font-family declared",
        "results": [{"family": family, "sample": sample, **r}
                    for (family, sample), r in zip(cases(), first["results"])],
        "sizes": [{"id": key, "markup": markup, **first["sizes"][key]} for key, markup in SIZES.items()],
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output} ({len(cases())} font cases, {len(SIZES)} size cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
