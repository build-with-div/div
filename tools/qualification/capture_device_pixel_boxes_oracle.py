#!/usr/bin/env python3
"""Capture pinned Chromium 147's box geometry and scroll progress at real zoom.

At a device scale above 1 Chromium lays out in device pixels and reports CSS
pixels (RFC 0011), so a box's rectangle, a scroll offset and a scroll
timeline's progress can differ from the values at scale 1. The engine and
`divui` tests that run at several scales take their expected values from this
fixture. Every page rebuilds the boxes of one of those tests.

It runs headless Linux Chrome through CDP with the census harness's launch
flags (`--force-device-scale-factor` above scale 1, RFC 0010) and its
deterministic Ahem Fontconfig profile, which turns antialiasing off. The pages
with text are captured again as `antialiased` with its real-font profile and
Ahem as a web font, which is how Div draws text by default. Run it in a network namespace whose
only interface is loopback, which CDP needs:

    unshare --user --map-root-user --net sh -c 'ip link set lo up && exec \\
        python3 tools/qualification/capture_device_pixel_boxes_oracle.py --chrome ...'

On a Mac it runs as it is, with Ahem as a web font on every page, and writes
`chromium-macos.json`.

Each scale is captured twice and must match. Rectangles are
`[x, y, width, height]` from getClientRects or getBoundingClientRect, as the
doubles the page reads.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import urllib.request

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/qualification"))
import mac_chrome  # noqa: E402

FIXTURE = ROOT / "tests/fidelity/fixtures/device-pixel-boxes-v1" / f"chromium-{mac_chrome.PLATFORM}.json"
HARNESS = ROOT / "tools/accountability/run_all_pixel_comparisons.py"
FONTS = ROOT / "tools/accountability/data/fonts"
AHEM = ROOT / "crates/div-text/fonts/Ahem.ttf"
CHROMIUM_VERSION = "147.0.7727.50"
SCALES = (1.0, 1.25, 1.5, 1.75, 2.0, 3.0)

PAGE = """<!DOCTYPE html><html><head><style>
html, body { margin: 0; padding: 0 }
</style></head><body>{body}</body></html>"""

HELPERS = """
const settle = () => new Promise(resolve =>
  requestAnimationFrame(() => requestAnimationFrame(resolve)));
const box = r => [r.x, r.y, r.width, r.height];
const el = id => document.getElementById(id);
const rects = e => [...e.getClientRects()].map(box);
const bounds = e => box(e.getBoundingClientRect());
const root = document.documentElement;
const dims = e => [e.clientWidth, e.clientHeight, e.scrollWidth, e.scrollHeight];
const steps = {};
"""

COLUMNS = "width:200px;height:{}px;column-count:2;column-gap:0;column-fill:auto"
FIXED = "position:fixed;left:0;top:0;width:8px;height:{}px"


def fragmented(height: int, top: int | None) -> tuple[str, str]:
    """`fragmented_client_geometry.rs` `simple`, then its mutations."""
    moved = f"position:relative;top:{top}px;" if top is not None else ""
    body = (f'<div style="{COLUMNS.format(40)}"><div id="outer" style="{moved}width:100px;'
            f'height:{height}px;transform:scale(0.5)"><div id="child" '
            f'style="{FIXED.format(8)}"></div></div></div>')
    script = """
      steps.outer = rects(el("outer")); steps.child = rects(el("child"));
      el("outer").style.height = "20px"; await settle();
      steps.child_short = rects(el("child"));
      el("outer").style.transform = "none"; await settle();
      steps.child_untransformed = rects(el("child"));
    """
    return body, script


NESTED = (
    f'<div style="{COLUMNS.format(50)}"><div id="outer" style="position:relative;top:7px;'
    'width:100px;height:68px;padding-top:12px;transform:scale(0.5)"><div id="inner" '
    'style="position:relative;top:11px;width:80px;height:50px;transform:scale(0.75)">'
    f'<div id="child" style="{FIXED.format(120)}"></div></div></div></div>',
    'for (const id of ["outer", "inner", "child"]) steps[id] = rects(el(id));',
)

TRANSFORMS = (
    '<div id="a" style="position:absolute;left:40px;top:40px;width:100px;height:40px"></div>'
    '<div id="b" style="width:100px;height:40px"></div>',
    """
      const a = el("a"), b = el("b");
      a.style.transform = "translate(50%,25%)"; steps.percent = bounds(a);
      a.style.width = "200px"; a.style.height = "80px"; steps.percent_resized = bounds(a);
      a.style.transform = "translate(1em,2em)";
      a.style.fontSize = "20px"; steps.em_20 = bounds(a);
      a.style.fontSize = "30px"; steps.em_30 = bounds(a);
      a.style.transform = "none"; steps.none = bounds(a);
      b.style.transform = "translate(50%,0px)"; steps.half = bounds(b);
      b.style.width = "200px"; steps.half_resized = bounds(b);
      b.style.width = "100px"; b.style.transform = "matrix(1,0,0,1,30,0)";
      steps.matrix = bounds(b);
      for (const width of [20, 22, 17, 27]) {
        b.style.transform = "none"; b.style.width = width + "px";
        steps["width_" + width] = bounds(b);
      }
    """,
)


def viewport_fixed(width: int) -> tuple[str, str]:
    """`viewport_fixed_scroll_overflow.rs`: a viewport-wide fixed box."""
    body = (f'<div id="fixed" style="position:fixed;left:0;top:0;width:{width}px;height:50px">'
            '</div><div id="tall" style="width:10px;height:1000px"></div>'
            '<div id="cb" style="display:none;width:800px;height:600px"></div>')
    script = """
      steps.tall = dims(root); steps.fixed = bounds(el("fixed"));
      el("cb").style.display = "block"; el("cb").style.transform = "scale(1)";
      el("cb").append(el("fixed")); await settle();
      steps.contained = dims(root); steps.fixed_contained = bounds(el("fixed"));
      el("tall").remove(); await settle();
      steps.contained_alone = dims(root); steps.fixed_contained_alone = bounds(el("fixed"));
    """
    return body, script


ATOMICS = "".join(
    f'<span id="{name}" style="display:inline-block"><span class="w40"></span>{control}'
    '<span class="w60"></span></span>'
    for name, control in (("plain", ""), ("wbr", "<wbr>"), ("br", "<br>"))
)
INLINE = (
    "<style>body{white-space:nowrap;font-family:Ahem}"
    ".w40,.w60{display:inline-block;height:10px}.w40{width:40px}.w60{width:60px}</style>"
    + ATOMICS,
    """
      for (const id of ["plain", "wbr", "br"]) for (const width of ["min", "max"]) {
        el(id).style.width = width + "-content"; steps[id + "_" + width] = bounds(el(id));
      }
    """,
)

CONTROL = ("display:block;position:absolute;left:20px;top:20px;margin:0;padding:0;border:0;"
           "font:16px Ahem;resize:none")
CONTROLS = (
    f'<input id="input" style="{CONTROL}">',
    """
      const input = el("input"); steps.input = bounds(input);
      for (const size of ["7", " \\t+3suffix", "0", "-3", "word", "2147483648"]) {
        input.setAttribute("size", size); steps["size=" + size.trim()] = bounds(input);
      }
      const area = document.createElement("textarea");
      area.style.cssText = input.style.cssText; input.replaceWith(area);
      steps.textarea = bounds(area);
      area.setAttribute("cols", "9"); steps.cols = bounds(area);
      area.setAttribute("rows", "3"); steps.cols_rows = bounds(area);
      area.style.writingMode = "vertical-rl"; steps.vertical = bounds(area);
      area.removeAttribute("cols"); area.removeAttribute("rows");
      steps.vertical_default = bounds(area);
    """,
)

TEXT = (
    '<div id="label" style="position:absolute;left:20px;top:20px;font:20px/1 Ahem">X</div>',
    """
      const label = el("label"); steps.before = bounds(label);
      label.style.fontSize = "24px"; label.textContent = "XX"; steps.after = bounds(label);
    """,
)

# `native_primitive_styles.rs`: the card's border widths are 4, 3, 1 and 2px.
CARD = (
    '<div id="card" style="position:absolute;left:2em;top:10vh;width:80px;height:40px;'
    'font-size:20px;border-style:solid;border-width:4px 3px 1px 2px"></div>',
    """
      steps.card = bounds(el("card"));
      el("card").style.left = "4em"; steps.card_moved = bounds(el("card"));
    """,
)

SCROLLED = (
    '<div id="scroller" style="width:80px;height:50px;overflow:hidden"><div id="target" '
    'style="width:120px;height:100px"></div></div>',
    """
      steps.original = bounds(el("target"));
      el("scroller").scrollTo(20, 30); await settle();
      steps.offset = [el("scroller").scrollLeft, el("scroller").scrollTop];
      steps.scrolled = bounds(el("target"));
      el("target").style.transform = "translate(15px,7px)";
      steps.transformed = bounds(el("target"));
    """,
)

# `v02_conformance.rs`: the scroller of examples/c/scroll_metrics.c.
INTEGER = (
    '<div id="scroller" style="width:100.5px;height:80.5px;border:2px solid black;'
    'overflow:scroll;scrollbar-width:auto"><div style="width:200.5px;height:160.5px"></div>'
    '</div>',
    """
      const scroller = el("scroller");
      steps.dims = dims(scroller); steps.bounds = bounds(scroller);
      scroller.style.transform = "scale(2,3)";
      steps.transformed_dims = dims(scroller); steps.transformed_bounds = bounds(scroller);
      scroller.style.overflow = "hidden"; steps.hidden_dims = dims(scroller);
    """,
)

STICKY = (
    "".join(
        f'<div id="{display}" style="display:{display};flex-direction:column;width:100px;'
        'height:80px;overflow:hidden"><div style="width:100px;height:300px;flex-shrink:0">'
        f'<div style="height:120px"></div><div id="{display}-subject" style="position:sticky;'
        'top:0;width:30px;height:20px"></div></div></div>'
        for display in ("block", "flex", "grid")
    ),
    """
      for (const id of ["block", "flex", "grid"]) {
        const port = el(id), subject = el(id + "-subject"), top = bounds(port)[1];
        steps[id] = [bounds(subject)[1] - top];
        port.scrollTo(0, 150); await settle(); steps[id].push(bounds(subject)[1] - top);
        port.scrollTo(0, 0); await settle(); steps[id].push(bounds(subject)[1] - top);
      }
      el("flex").remove(); el("grid").remove(); steps.alone = bounds(el("block-subject"));
    """,
)

# The source, subject and target of the three `divui` timeline tests.
TIMELINES = (
    '<div id="source" style="width:100px;height:80px;overflow:hidden"><div style="width:100px;'
    'height:180px"></div></div>'
    '<div id="viewport" style="width:100px;height:80px;overflow:hidden"><div style="width:100px;'
    'height:400px"><div style="height:120px"></div><div id="subject" style="height:20px"></div>'
    '</div></div>'
    '<div id="other" style="width:100px;height:100px;overflow:hidden"><div style="width:100px;'
    'height:200px"></div></div>'
    '<div id="target" style="width:40px;height:30px"></div>',
    """
      const target = el("target");
      const run = (timeline, range) => target.animate({opacity: [0, 1]},
        {fill: "both", timeline, ...range});
      const state = a => [getComputedStyle(target).opacity,
        a.currentTime === null ? null : a.currentTime.value,
        a.timeline.currentTime === null ? null : a.timeline.currentTime.value,
        a.effect.getComputedTiming().progress];
      const at = async (source, animation, offset) => {
        el(source).scrollTo(0, offset); await settle();
        return [el(source).scrollTop, ...state(animation)];
      };
      let a = run(new ScrollTimeline({source: el("source"), axis: "block"}), {});
      await a.ready;
      for (const y of [0, 25, 50, 75, 100]) steps["scroll_" + y] = await at("source", a, y);
      a.cancel();
      // A 10px offset in a script's range, which Chromium doesn't scale, and in a
      // script's inset and a style sheet's range, which it does.
      a = run(new ScrollTimeline({source: el("source"), axis: "block"}),
        {rangeStart: "10px", rangeEnd: "60px"});
      await a.ready; steps.range_script = await at("source", a, 40);
      a.cancel();
      a = run(new ViewTimeline({subject: el("subject"), axis: "block",
        inset: [CSS.px(10), CSS.px(0)]}), {});
      await a.ready; steps.inset_script = await at("viewport", a, 90);
      steps.inset_offsets = [a.timeline.startOffset.value, a.timeline.endOffset.value];
      a.cancel();
      const styled = async (range, fill) => {
        const sheet = document.createElement("style");
        sheet.textContent = "@keyframes fade { from { opacity: 0 } to { opacity: 1 } }" +
          "body { timeline-scope: --t } #source { scroll-timeline: --t block }" +
          `#target { animation: fade linear ${fill}; animation-timeline: --t;` +
          `animation-range: ${range} }`;
        document.head.append(sheet); await settle();
        const [animation] = target.getAnimations(); await animation.ready;
        return [sheet, animation];
      };
      let [sheet, b] = await styled("10px 60px", "both");
      steps.range_style = await at("source", b, 40);
      sheet.remove(); el("source").scrollTo(0, 0); await settle();
      // `animation_progress_timelines.rs`: a range that starts 1/32px after 0.
      [sheet, b] = await styled("0.03125px 100px", "none");
      steps.range_start = [getComputedStyle(target).opacity, b.currentTime.value];
      sheet.remove();
      a = run(new ViewTimeline({subject: el("subject"), axis: "block"}),
        {rangeStart: "entry 0%", rangeEnd: "entry 100%"});
      await a.ready;
      steps.entry_50 = await at("viewport", a, 50);
      a.rangeStart = "exit 0%"; a.rangeEnd = "exit 100%"; await settle();
      for (const y of [50, 130, 170]) steps["exit_" + y] = await at("viewport", a, y);
      a.cancel();
      a = run(new ScrollTimeline({source: el("other"), axis: "block"}), {});
      await a.ready;
      for (const y of [25, 75]) steps["other_" + y] = await at("other", a, y);
      a.cancel();
    """,
)

# name: (width, height, body, script)
CASES = {
    **{f"fragmented_{height}{'' if top is None else '_moved'}":
       (400, 240, *fragmented(height, top)) for height in (20, 100) for top in (None, 50)},
    "nested": (400, 240, *NESTED),
    "transforms": (400, 300, *TRANSFORMS),
    "viewport_fixed_800": (800, 600, *viewport_fixed(800)),
    "viewport_fixed_1280": (1280, 720, *viewport_fixed(1280)),
    "inline": (320, 240, *INLINE),
    "controls": (640, 360, *CONTROLS),
    "text": (128, 96, *TEXT),
    "card": (320, 240, *CARD),
    "scrolled": (320, 240, *SCROLLED),
    "integer": (320, 240, *INTEGER),
    "sticky": (200, 260, *STICKY),
    "timelines": (400, 400, *TIMELINES),
}


# The pages whose geometry depends on the font's raster settings.
TEXT_CASES = ("controls", "text")


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def only_loopback() -> None:
    # A Mac has no network namespaces; there `mac_chrome` keeps Chrome offline.
    if mac_chrome.PLATFORM == "macos":
        return
    names = [name for _, name in socket.if_nameindex()]
    if names != ["lo"]:
        raise SystemExit(f"run this in a network namespace with only loopback, not {names}")


def capture(chrome: Path, scale: float, directory: Path, antialiased: bool) -> dict:
    spec = importlib.util.spec_from_file_location("run_all_pixel_comparisons", HARNESS)
    h = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(h)
    flags, _ = h.device_scale_launch(1280, 720, scale)
    profile = tempfile.mkdtemp(prefix="div-device-pixel-boxes-")
    process = subprocess.Popen(
        mac_chrome.launch_command([str(chrome), "--headless", "--disable-gpu", "--no-sandbox", "--no-first-run",
         "--no-default-browser-check", "--disable-background-networking",
         "--disable-component-update", "--remote-debugging-port=0",
         f"--user-data-dir={profile}", *flags, "about:blank"]),
        env=h.chrome_environment(str(chrome.parent), use_ahem_noaa=not antialiased,
                                 use_real_font=antialiased),
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True,
    )
    client, result = None, {}
    font = base64.b64encode(AHEM.read_bytes()).decode("ascii")
    # Linux has Ahem installed through a fontconfig file, a Mac only from the page.
    face = ("<style>@font-face{font-family:Ahem;src:url(data:font/ttf;base64," + font
            + ")}</style>") if antialiased or mac_chrome.PLATFORM == "macos" else ""
    try:
        port = h._wait_for_devtools_endpoint(profile, process, timeout=30)
        client = h._CdpWebSocket(h._page_websocket_url(port, timeout=30))

        def evaluate(expression: str):
            answer = client.command("Runtime.evaluate", {
                "expression": expression, "awaitPromise": True, "returnByValue": True})
            if "exceptionDetails" in answer:
                raise RuntimeError(json.dumps(answer["exceptionDetails"])[:800])
            return answer["result"].get("value")

        client.command("Page.enable")
        product = client.command("Browser.getVersion").get("product", "")
        if CHROMIUM_VERSION not in product:
            raise SystemExit(f"unexpected browser version: {product}")
        for name, (width, height, body, script) in CASES.items():
            if antialiased and name not in TEXT_CASES:
                continue
            _, override = h.device_scale_launch(width, height, scale)
            client.command("Emulation.setDeviceMetricsOverride", override)
            page = directory / f"{name}.html"
            page.write_text(PAGE.replace("{body}", face + body), encoding="utf-8")
            url = "file:" + urllib.request.pathname2url(str(page.resolve()))
            client.command("Page.navigate", {"url": url})
            evaluate("new Promise(done => { if (document.readyState === 'complete') done(); "
                     "else addEventListener('load', done, {once: true}); })"
                     ".then(() => document.fonts.load('16px Ahem')).then(() => 0)")
            view = evaluate("[location.href, innerWidth, innerHeight, devicePixelRatio]")
            if not view[0].endswith(f"/{name}.html") or view[1:] != [width, height, scale]:
                raise RuntimeError(f"{name}: the page or viewport is wrong: {view}")
            result[name] = evaluate(
                "(async () => {" + HELPERS + "await settle();" + script + "return steps; })()")
    finally:
        if client is not None:
            h._close_chromium_client(client)
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        process.wait(timeout=10)
        shutil.rmtree(profile, ignore_errors=True)
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    only_loopback()
    scales = {}
    with tempfile.TemporaryDirectory(prefix="div-device-pixel-boxes-pages-") as directory:
        for scale in SCALES:
            pair = []
            for _ in range(2):
                pages = capture(args.chrome, scale, Path(directory), False)
                pages["antialiased"] = capture(args.chrome, scale, Path(directory), True)
                pair.append(pages)
            if pair[0] != pair[1]:
                raise RuntimeError(f"the two captures at {scale} differ")
            scales[f"{scale:g}"] = pair[0]
    document = {
        "chromium": CHROMIUM_VERSION,
        "platform": mac_chrome.PLATFORM,
        "method": "headless CDP, --force-device-scale-factor above 1, two equal captures",
        "sha256": {"chrome": sha256(args.chrome), "Ahem.ttf": sha256(AHEM),
                   "ahem_noaa.conf": sha256(FONTS / "ahem_noaa.conf"),
                   "sp16_real_font.conf": sha256(FONTS / "sp16_real_font.conf"), "script": sha256(Path(__file__))},
        "scales": scales,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
