#!/usr/bin/env python3
"""The glyph pixels of pinned Chromium 147: text in HTML and in SVG, in web
fonts and in system fonts, over sizes, weights, fractions of a pixel, device
scales and transforms.

The rows are the .txt files in tests/fidelity/fixtures/text-raster-v1; the
pictures go beside them as <platform>/<page>-<scale>.png.
crates/divui/tests/text_raster_oracle.rs draws the same rows in Div and
compares every pixel.

On Linux the profile is the census's real-font one. The page "settings" is
also captured under other Fontconfig settings, which this script writes, one
folder for each: Chromium reads them for every system font, and for web fonts
the settings of its default font.

    unshare --user --map-root-user --net python3 \\
        tools/qualification/capture_text_raster_oracle.py --chrome CHROME [--check]

On Windows it captures the web fonts only, under RFC 0012's text raster pin.
It starts itself again on a desktop object of its own, so that nothing shows
on the screen:

    python tools/qualification/capture_text_raster_oracle.py --platform windows --chrome CHROME
"""

import argparse
import hashlib
import html
import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
EVIDENCE = ROOT / "tests/fidelity/fixtures/text-raster-v1"
FONTS = ROOT / "tests/fidelity/components/assets/fonts"
SYSTEM_FONTS = ROOT / "crates/div-text/fonts"
CHROMIUM = "147.0.7727.50"
WEB = {
    "Inter": FONTS / "inter/InterVariable.woff2",
    "Geist": FONTS / "geist/Geist-Variable.woff2",
    "Geist Mono": FONTS / "geist/GeistMono-Variable.woff2",
}
PAGES = {
    "linux": {
        "web": ["1", "1.25", "1.5", "2"],
        "system": ["1", "1.25", "1.5", "2"],
        "transform": ["1", "1.25", "2"],
    },
    "windows": {"web": ["1", "1.25", "1.5", "2"], "transform": ["1", "1.25", "2"]},
}
# Fontconfig settings, as `<edit>` elements for every font.
SETTINGS = {
    "grayscale": [("rgba", "const", "none")],
    "no-hinting": [("hinting", "bool", "false")],
    "medium-hinting": [("hintstyle", "const", "hintmedium")],
    "full-hinting": [("hintstyle", "const", "hintfull")],
    "autohint": [("autohint", "bool", "true"), ("hintstyle", "const", "hintmedium")],
    "bgr": [("rgba", "const", "bgr")],
    "vertical-rgb": [("rgba", "const", "vrgb")],
    "vertical-bgr": [("rgba", "const", "vbgr")],
    "aliased": [("antialias", "bool", "false")],
}
# The same without the system's own rules: no order of subpixels is set.
BARE_SETTINGS = {
    "no-rules": [],
    "no-order": [("hintstyle", "const", "hintslight")],
}
GENERIC = ["monospace", "sans-serif", "serif", "system-ui"]
METRICS_SCALES = ["1", "1.25", "1.5", "2"]
SETTINGS_SCALES = ["1", "1.5"]


def page(name: str) -> tuple[int, int, str]:
    lines = [
        line for line in (EVIDENCE / f"{name}.txt").read_text(encoding="utf-8").splitlines()
        if line.strip() and not line.startswith("#")
    ]
    width, height = map(int, lines[0].removeprefix("rows:").split())
    faces = "".join(
        f"@font-face{{font-family:'{family}';src:url('{path.as_uri()}') format('woff2');"
        "font-weight:100 900;font-display:block}"
        for family, path in WEB.items()
    )
    rows = []
    for index, line in enumerate(lines[1:]):
        element, family, css, x, y, text = (part.strip() for part in line.split("|", 5))
        top, style = index * height, f"font-family:'{family}';{css}"
        if element == "div":
            rows.append(
                f'<div style="position:absolute;left:{x}px;top:{top + float(y):g}px;'
                f'line-height:{height}px;white-space:pre;{style}">{html.escape(text)}</div>'
            )
        else:
            rows.append(
                f'<svg width="{width}" height="{height}" style="position:absolute;left:0;top:{top}px">'
                f'<text x="{x}" y="{y}" style="{style}">{html.escape(text)}</text></svg>'
            )
    return width, height * len(rows), (
        '<!DOCTYPE html><html><head><meta charset="utf-8"><style>' + faces
        + "html,body{margin:0;overflow:hidden;background:white;color:black}</style></head><body>"
        + "".join(rows) + "</body></html>"
    )


def fontconfig(edits: list[tuple[str, str, str]], system: bool) -> str:
    body = "".join(
        f'<edit name="{name}" mode="assign"><{kind}>{value}</{kind}></edit>'
        for name, kind, value in edits
    )
    include = '  <include ignore_missing="yes">/etc/fonts/fonts.conf</include>\n'
    return (
        '<?xml version="1.0"?>\n<!DOCTYPE fontconfig SYSTEM "fonts.dtd">\n<fontconfig>\n'
        + (include if system else "") +
        f"  <dir>{SYSTEM_FONTS}</dir>\n"
        f'  <match target="font">{body}</match>\n</fontconfig>\n'
    )


def capture_linux(chrome: Path, directory: Path, output: Path) -> None:
    version = subprocess.run([chrome, "--version"], capture_output=True, text=True).stdout
    if version.split()[-1:] != [CHROMIUM]:
        raise SystemExit(f"expected Chromium {CHROMIUM}, found {version!r}")
    path = ROOT / "tools/accountability/run_all_pixel_comparisons.py"
    spec = importlib.util.spec_from_file_location(path.stem, path)
    harness = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(harness)

    def render(name: str, scale: str, target: Path) -> None:
        width, height, text = page(name)
        source = directory / "page.html"
        source.write_text(text, encoding="utf-8")
        target.parent.mkdir(parents=True, exist_ok=True)
        if not harness.render_chrome(
            str(source), str(target), str(chrome), str(chrome.parent), use_real_font=True,
            logical_width=width, logical_height=height, device_scale=float(scale),
        ):
            raise SystemExit(f"the capture failed: {target.name}")

    for name, scales in PAGES["linux"].items():
        for scale in scales:
            render(name, scale, output / f"linux/{name}-{scale}.png")
    for setting, edits in (SETTINGS | BARE_SETTINGS).items():
        harness.REAL_FONTCONFIG = str(directory / f"{setting}.conf")
        Path(harness.REAL_FONTCONFIG).write_text(
            fontconfig(edits, setting in SETTINGS), encoding="utf-8")
        for scale in SETTINGS_SCALES:
            render("settings", scale, output / f"linux/settings-{setting}-{scale}.png")


def metrics_page(platform: str) -> str:
    """The lines of metrics.txt; `measure()` returns their numbers."""
    rows = [
        [cell.strip() for cell in line.split("|")]
        for line in (EVIDENCE / "metrics.txt").read_text(encoding="utf-8").splitlines()
        if line.strip() and not line.startswith("#")
    ]
    rows = [row for row in rows if row[0] in ("web", platform)]
    strut = next(family for kind, family, _ in rows if kind == platform)
    faces = "".join(
        f"@font-face {{ font-family: '{family}'; font-weight: 100 900; src: url('{path.as_uri()}') }}"
        for family, path in WEB.items()
    )
    # A generic family is a keyword, not a name in quotes.
    quoted = {family: family if family in GENERIC else f"'{family}'" for _, family, _ in rows}
    mark = '<b style="display:inline-block;width:1px;height:0"></b>'
    lines = "".join(
        f"<div style=\"font:{size}px/normal {quoted[family]}\"><span>Hg</span>{mark}</div>"
        f"<div style=\"font:15px/20px {quoted[strut]}\"><span style=\"font:{size}px/20px {quoted[family]}\">"
        "Hg</span></div>"
        for _, family, size in rows
    )
    return f"""<!DOCTYPE html><meta charset="utf-8"><style>{faces} body {{ margin: 0 }}</style>{lines}
<script>
const box = element => element.getBoundingClientRect();
function measure() {{
  const lines = [...document.querySelectorAll('div')], rows = [];
  for (let i = 0; i < lines.length; i += 2) {{
    const [text, mark] = lines[i].children;
    rows.push([box(text).height, box(mark).bottom - box(text).top, box(lines[i]).height,
      box(lines[i + 1]).height].map(value => Math.round(value * 1000) / 1000));
  }}
  return rows;
}}
</script>"""


def capture_windows(chrome: Path, directory: Path, output: Path) -> None:
    import windows_chrome

    source = directory / "metrics.html"
    source.write_text(metrics_page("windows"), encoding="utf-8")
    metrics = {}
    for scale in METRICS_SCALES:
        with windows_chrome.WindowsChrome(chrome, 800, 600, float(scale)) as browser:
            browser.load(source)
            metrics[scale] = browser.evaluate("document.fonts.ready.then(measure)", True)
    output.mkdir(parents=True, exist_ok=True)
    lines = ",\n".join(
        f' "{scale}": [\n' + ",\n".join(f"  {json.dumps(row)}" for row in rows) + "\n ]"
        for scale, rows in metrics.items()
    )
    (output / "windows").mkdir(exist_ok=True)
    (output / "windows/metrics.json").write_text(
        "{\n" + lines + "\n}\n", encoding="utf-8", newline="\n"
    )
    for name, scales in PAGES["windows"].items():
        width, height, text = page(name)
        source = directory / "page.html"
        source.write_text(text, encoding="utf-8")
        for scale in scales:
            target = output / f"windows/{name}-{scale}.png"
            target.parent.mkdir(parents=True, exist_ok=True)
            with windows_chrome.WindowsChrome(chrome, width, height, float(scale)) as browser:
                browser.load(source)
                target.write_bytes(browser.screenshot())


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run(args: argparse.Namespace) -> None:
    with tempfile.TemporaryDirectory(prefix="div-text-raster-") as name:
        directory = Path(name)
        output = directory / "out"
        capture = capture_windows if args.platform == "windows" else capture_linux
        capture(args.chrome.resolve(), directory, output)
        files = sorted(path.relative_to(output).as_posix() for path in output.rglob("*.*"))
        manifest = {
            "chromium": CHROMIUM,
            "platform": args.platform,
            "chrome_sha256": sha256(args.chrome),
            "text": "RFC 0012 pin" if args.platform == "windows"
            else "real-font profile (tools/accountability/run_all_pixel_comparisons.py)",
            "settings": SETTINGS | BARE_SETTINGS if args.platform == "linux" else {},
            "fonts": {path.name: sha256(path) for path in WEB.values()},
            "rows": {path.name: sha256(path) for path in sorted(EVIDENCE.glob("*.txt"))},
            "files": {file: sha256(output / file) for file in files},
        }
        committed = EVIDENCE / f"manifest-{args.platform}.json"
        if args.check:
            if json.loads(committed.read_text(encoding="utf-8")) != json.loads(json.dumps(manifest)):
                raise SystemExit("the recapture differs from the committed files")
            print(f"the recapture matches the {len(files)} committed files")
            return
        for file in files:
            (EVIDENCE / file).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(output / file, EVIDENCE / file)
        committed.write_text(json.dumps(manifest, indent=1) + "\n", encoding="utf-8", newline="\n")
        print(f"wrote {len(files)} files")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--platform", choices=["linux", "windows"], default="linux")
    parser.add_argument("--check", action="store_true", help="fail unless a recapture matches")
    parser.add_argument("--log", type=Path, help=argparse.SUPPRESS)  # Set for the private desktop.
    args = parser.parse_args()
    if args.platform == "linux":
        run(args)
        return
    import capture_native_keys_oracle as desktop

    desktop.DESKTOP = "div-text-raster-capture"
    if args.log is None:
        raise SystemExit(desktop.run_on_private_desktop(sys.argv[1:], Path(__file__)))
    if desktop.desktop_name() != desktop.DESKTOP:
        raise SystemExit("refusing to start a browser: this is not the private desktop")
    with args.log.open("w", encoding="utf-8") as log:
        sys.stdout = sys.stderr = log
        run(args)


if __name__ == "__main__":
    main()
