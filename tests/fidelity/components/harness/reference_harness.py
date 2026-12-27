#!/usr/bin/env python3
"""Compare Div components with shadcn/ui rendered by pinned Chromium.

The shadcn side is the static pages in tests/fidelity/components/reference/pages, built
from pinned sources by tests/fidelity/components/reference/build.mjs. The Div side is
the `div-components-render` binary, which renders the same fixture
IDs with the public `divui` crate. Both are rasterized at the census
profiles and compared pixel for pixel.

`trace` runs the input scripts of tests/fidelity/components/traces.json on
Radix in Chromium (the `trace-*.html` pages, which render the fixture with
React) and on Div, and compares the DOM state and focus after each step.

    reference_harness.py tokens --output tests/fidelity/components/evidence/theme-tokens-v1.json
    reference_harness.py fonts --output tests/fidelity/components/evidence/fonts-v1.json
    reference_harness.py compare --renderer PATH --evidence tests/fidelity/components/evidence/reference-v1.json
    reference_harness.py trace --renderer PATH --output tests/fidelity/components/evidence/traces-v1.json
    reference_harness.py compare --popups --renderer PATH --evidence tests/fidelity/components/evidence/popups-v1.json
    reference_harness.py trace --popups --renderer PATH

state_pictures.py compares the same components hovered, focused, pressed and
disabled.

Run it on Linux (WSL here) with the pinned Chrome-for-Testing 147. Chromium
uses the census real-font environment (`sp16_real_font.conf` and the
FreeType font path), and Div the matching `chromium-linux-lcd` raster
configuration with the pinned FreeType library.
"""

from __future__ import annotations

import argparse
import base64
import concurrent.futures
import datetime
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import urllib.request
from contextlib import ExitStack, contextmanager
from dataclasses import dataclass
from pathlib import Path

from PIL import Image, ImageChops

ROOT = Path(__file__).resolve().parents[4]
REFERENCE = ROOT / "tests/fidelity/components/reference"
PAGES = REFERENCE / "pages"
MANIFEST = PAGES / "manifest.json"
# The popup pages and Dialog traces a GitHub runner built from
# reference/popups (see .github/workflows/components-popups.yml).
POPUP_PAGES = REFERENCE / "popup-pages"
CONTRACT = ROOT / "docs/renderer/generated/qualification-contract-v2.json"
DEFAULT_CHROME = Path.home() / (
    "openui-oracle/chrome/linux-147.0.7727.50/chrome-linux64/chrome"
)
EXPECTED_CHROMIUM = "147.0.7727.50"
RASTER_CONFIGURATION = "chromium-linux-lcd"
FONT_PROFILE = "registered-real-font"
RESULTS_SCHEMA = "openui-components-reference-results-v1"
TOKENS_SCHEMA = "openui-components-theme-tokens-v1"
FONTS_SCHEMA = "openui-components-fonts-v1"
ASSETS_MANIFEST = ROOT / "tests/fidelity/components/assets/manifest.json"

sys.path.insert(0, str(ROOT / "tools/accountability"))
import run_all_pixel_comparisons as pixel_runner  # noqa: E402


@dataclass(frozen=True)
class Profile:
    name: str
    logical_width: int
    logical_height: int
    device_scale: float

    @property
    def physical_size(self) -> tuple[int, int]:
        return (
            int(self.logical_width * self.device_scale + 0.5),
            int(self.logical_height * self.device_scale + 0.5),
        )


def census_profiles() -> list[Profile]:
    """The four required census profiles, from the renderer contract."""
    contract = json.loads(CONTRACT.read_text(encoding="utf-8"))
    profiles = []
    for entry in contract["qualification_profiles"]:
        logical = entry["logical_size_css_px"]
        profiles.append(
            Profile(
                name=entry["name"],
                logical_width=int(logical["width"]),
                logical_height=int(logical["height"]),
                device_scale=float(entry["device_scale"]),
            )
        )
    return profiles


def profile_entry(profile: Profile) -> dict[str, object]:
    """A profile as the evidence records it, with how Chromium set its device
    scale: `none` at scale 1, `forced` (real zoom) above it (RFC 0010)."""
    return {
        "name": profile.name,
        "logical_size": [profile.logical_width, profile.logical_height],
        "device_scale": profile.device_scale,
        "physical_size": list(profile.physical_size),
        "device_scale_method": pixel_runner.device_scale_method(profile.device_scale),
    }


def sha256_bytes(value: bytes) -> str:
    return hashlib.sha256(value).hexdigest()


def sha256_file(path: Path) -> str:
    return sha256_bytes(path.read_bytes())


def load_manifest() -> dict:
    manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
    for name, digest in manifest["files"].items():
        if sha256_file(PAGES / name) != digest:
            raise ValueError(f"{name} does not match the reference manifest; rebuild the pages")
    return manifest


def dirty_paths(status: str) -> list[str]:
    """The paths in `git status --porcelain -z` output, sorted.

    Each record is `XY PATH`, unquoted and NUL-terminated; a rename or copy
    is followed by a second record with its source path, which is skipped.
    The status columns may begin with a space, so records are not stripped.
    """
    records = status.split("\0")
    paths = []
    index = 0
    while index < len(records):
        record = records[index]
        index += 1
        if not record:
            continue
        paths.append(record[3:])
        if record[0] in "RC":
            index += 1
    return sorted(paths)


def repository_identity(commit: str | None = None) -> dict[str, object]:
    """The measured commit and any uncommitted paths.

    A Windows git worktree cannot be read by git inside WSL; there the caller
    passes the commit it checked out (`--repository-commit`), and the dirty
    state is recorded as unknown.
    """
    def git(*args: str) -> str:
        return subprocess.run(
            ["git", *args], cwd=ROOT, check=True, capture_output=True, text=True
        ).stdout

    try:
        head = git("rev-parse", "HEAD").strip()
        dirty: object = dirty_paths(git("status", "--porcelain", "-z"))
    except (OSError, subprocess.CalledProcessError):
        if commit is None:
            raise SystemExit("git cannot read this checkout; pass --repository-commit")
        return {"commit": commit, "dirty_paths": "unknown: git unavailable to the harness"}
    if commit is not None and commit != head:
        raise SystemExit(f"--repository-commit {commit} is not HEAD {head}")
    return {"commit": head, "dirty_paths": dirty}


def chromium_version(chrome: Path) -> str:
    env = pixel_runner.chrome_environment(str(chrome.parent))
    output = subprocess.run(
        [str(chrome), "--version"], env=env, check=True, capture_output=True, text=True
    ).stdout
    match = re.search(r"\b(\d+\.\d+\.\d+\.\d+)\b", output)
    if not match:
        raise ValueError(f"cannot parse Chromium version from {output!r}")
    return match.group(1)


# ── Theme tokens ────────────────────────────────────────────────────────

# Chromium converts each token to sRGB through relative color syntax, so the
# stand-in values come from Chromium's own oklch conversion.
TOKENS_SCRIPT = r"""
new Promise(resolve => {
  const read = () => [...document.querySelectorAll('[data-token]')].map(el => {
    const name = el.dataset.token;
    const probe = document.createElement('span');
    probe.style.color = `color(from var(--${name}) srgb r g b / alpha)`;
    el.appendChild(probe);
    const style = getComputedStyle(el);
    return {
      theme: el.dataset.theme,
      token: name,
      specified: style.getPropertyValue(`--${name}`).trim(),
      srgb: getComputedStyle(probe).color,
    };
  });
  if (document.readyState === 'complete') resolve(read());
  else addEventListener('load', () => resolve(read()), {once: true});
})
"""

SRGB = re.compile(
    r"^color\(srgb (?P<r>[-0-9.e]+) (?P<g>[-0-9.e]+) (?P<b>[-0-9.e]+)"
    r"(?: / (?P<a>[-0-9.e]+))?\)$"
)


def parse_srgb(text: str) -> tuple[float, float, float, float]:
    match = SRGB.match(text)
    if not match:
        raise ValueError(f"unexpected sRGB serialization {text!r}")
    alpha = match.group("a")
    return (
        float(match.group("r")),
        float(match.group("g")),
        float(match.group("b")),
        1.0 if alpha is None else float(alpha),
    )


def to_u8(channel: float) -> int:
    return max(0, min(255, int(channel * 255.0 + 0.5)))


def token_entry(row: dict[str, str]) -> dict[str, object]:
    r, g, b, a = parse_srgb(row["srgb"])
    return {
        "theme": row["theme"],
        "token": row["token"],
        "specified": row["specified"],
        "chromium_srgb": row["srgb"],
        # Chromium paints with these unclamped floats: a translucent token
        # blends from them, so rounding them to 8 bits first changes pixels.
        "stand_in_rgba": [r, g, b, a],
        "rgb8": [to_u8(r), to_u8(g), to_u8(b)],
        "in_gamut": all(0.0 <= value <= 1.0 for value in (r, g, b)),
    }


@contextmanager
def chromium_page(chrome: Path, profile: Profile | None = None, flags: list[str] | None = None):
    """A headless pinned Chromium with one page, driven over CDP.

    With a `profile`, the browser is launched for its device scale as the
    shared pixel launcher does (`device_scale_launch`, RFC 0010): above
    scale 1 at real zoom (`--force-device-scale-factor`), which is a launch
    flag, so each profile needs its own browser. Set the viewport with
    `viewport_override(profile)`.
    """
    env = pixel_runner.chrome_environment(str(chrome.parent), use_real_font=True)
    scale_flags = (
        pixel_runner.device_scale_launch(
            profile.logical_width, profile.logical_height, profile.device_scale
        )[0]
        if profile
        else []
    )
    with tempfile.TemporaryDirectory(prefix="div-components-") as profile_dir, ExitStack() as stack:
        process = subprocess.Popen(
            [
                str(chrome),
                "--headless",
                "--disable-gpu",
                "--no-sandbox",
                "--no-first-run",
                "--no-default-browser-check",
                "--enable-features=FontDataServiceLinux:typeface/Freetype",
                "--remote-debugging-port=0",
                f"--user-data-dir={profile_dir}",
                *scale_flags,
                *(flags or []),
                "about:blank",
            ],
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
        )
        stack.callback(pixel_runner._stop_chromium_process, process)
        port = pixel_runner._wait_for_devtools_endpoint(profile_dir, process)
        client = pixel_runner._CdpWebSocket(pixel_runner._page_websocket_url(port))
        stack.callback(pixel_runner._close_chromium_client, client)
        client.command("Page.enable")
        yield client


def extract_tokens(chrome: Path) -> list[dict[str, object]]:
    page = PAGES / "theme-tokens.html"
    with chromium_page(chrome) as client:
        client.command(
            "Page.navigate", {"url": "file:" + urllib.request.pathname2url(str(page))}
        )
        result = client.command(
            "Runtime.evaluate",
            {"expression": TOKENS_SCRIPT, "awaitPromise": True, "returnByValue": True},
        )
    rows = result.get("result", {}).get("value")
    if not isinstance(rows, list) or not rows:
        raise RuntimeError(f"token extraction failed: {result!r}")
    return [token_entry(row) for row in rows]


def command_tokens(args: argparse.Namespace) -> int:
    manifest = load_manifest()
    version = chromium_version(args.chrome)
    if version != EXPECTED_CHROMIUM:
        raise SystemExit(f"Chromium {version} is not the pinned {EXPECTED_CHROMIUM}")
    tokens = extract_tokens(args.chrome)
    expected = {(theme, name) for theme in manifest["themes"] for name in manifest["tokens"]}
    if {(t["theme"], t["token"]) for t in tokens} != expected:
        raise SystemExit("token page does not list every theme token")
    evidence = {
        "schema": TOKENS_SCHEMA,
        "chromium": {"version": version, "binary_sha256": sha256_file(args.chrome)},
        "reference_manifest_sha256": sha256_file(MANIFEST),
        "method": (
            "getComputedStyle color of `color(from var(--token) srgb r g b / alpha)` "
            "on pages/theme-tokens.html; stand_in_rgba keeps the serialized "
            "floats unclamped, and rgb8 is round(clamp(channel) * 255) for reference"
        ),
        "tokens": tokens,
    }
    write_json(args.output, evidence)
    print(f"wrote {len(tokens)} tokens to {args.output}")
    return 0


# ── Fonts ───────────────────────────────────────────────────────────────

# Each font fixture and the bundled family its lines must be drawn with.
FONT_FIXTURES = {
    "font-geist": "Geist",
    "font-geist-mono": "Geist Mono",
    "font-inter": "Inter",
}

FONTS_READY_SCRIPT = r"""
new Promise(resolve => {
  const done = () => document.fonts.ready.then(() => resolve(
    [...document.fonts].map(face => ({family: face.family, status: face.status}))));
  if (document.readyState === 'complete') done();
  else addEventListener('load', done, {once: true});
})
"""


def platform_fonts(client, page: Path) -> dict[str, object]:
    """The faces Chromium used for each text line of a font fixture page."""
    client.command("Page.navigate", {"url": "file:" + urllib.request.pathname2url(str(page))})
    faces = client.command(
        "Runtime.evaluate",
        {"expression": FONTS_READY_SCRIPT, "awaitPromise": True, "returnByValue": True},
    ).get("result", {}).get("value")
    client.command("DOM.enable")
    client.command("CSS.enable")
    root = client.command("DOM.getDocument", {"depth": -1})["root"]["nodeId"]
    nodes = client.command(
        "DOM.querySelectorAll", {"nodeId": root, "selector": "main p"}
    )["nodeIds"]
    lines = []
    for node in nodes:
        used = client.command("CSS.getPlatformFontsForNode", {"nodeId": node})["fonts"]
        text = client.command("DOM.getOuterHTML", {"nodeId": node})["outerHTML"]
        lines.append({"element": text, "fonts": used})
    return {"document_fonts": faces, "lines": lines}


def font_problems(family: str, record: dict[str, object]) -> list[str]:
    """Why a page's text was not drawn entirely with `family`'s bundled face."""
    problems = []
    loaded = [f for f in record["document_fonts"] if f["family"] == family]
    if not loaded or any(f["status"] != "loaded" for f in loaded):
        problems.append(f"{family} is not loaded: {record['document_fonts']}")
    if not record["lines"]:
        problems.append("no text lines")
    for line in record["lines"]:
        used = line["fonts"]
        if len(used) != 1 or not used[0]["isCustomFont"]:
            problems.append(f"{line['element']} uses {used}")
    return problems


def command_fonts(args: argparse.Namespace) -> int:
    manifest = load_manifest()
    version = chromium_version(args.chrome)
    if version != EXPECTED_CHROMIUM:
        raise SystemExit(f"Chromium {version} is not the pinned {EXPECTED_CHROMIUM}")
    pages = {f["id"]: f for f in manifest["fixtures"] if f["component"] == "font"}
    expected_pages = {f"{base}-{theme}" for base in FONT_FIXTURES for theme in manifest["themes"]}
    if set(pages) != expected_pages:
        raise SystemExit(f"font fixtures {sorted(pages)} are not {sorted(expected_pages)}")
    records = []
    problems = []
    with chromium_page(args.chrome) as client:
        for page_id in sorted(pages):
            family = FONT_FIXTURES[page_id.rsplit("-", 1)[0]]
            record = platform_fonts(client, PAGES / pages[page_id]["page"])
            records.append({"fixture": page_id, "family": family, **record})
            problems += [f"{page_id}: {p}" for p in font_problems(family, record)]
    evidence = {
        "schema": FONTS_SCHEMA,
        "chromium": {"version": version, "binary_sha256": sha256_file(args.chrome)},
        "reference_manifest_sha256": sha256_file(MANIFEST),
        "assets_manifest_sha256": sha256_file(ASSETS_MANIFEST),
        "method": (
            "CDP CSS.getPlatformFontsForNode for each `main p` of the font fixture "
            "pages after document.fonts.ready; every line must use exactly one "
            "web font (isCustomFont) and the family's FontFace must be loaded"
        ),
        "problems": problems,
        "pages": records,
    }
    write_json(args.output, evidence)
    print(f"wrote {len(records)} pages to {args.output}; {len(problems)} problems")
    for problem in problems:
        print(f"  {problem}")
    return 1 if problems else 0


# ── Pixel comparison ────────────────────────────────────────────────────


def compare_images(chromium: Path, openui: Path) -> dict[str, object]:
    with Image.open(chromium) as expected_image, Image.open(openui) as actual_image:
        expected = expected_image.convert("RGBA")
        actual = actual_image.convert("RGBA")
    result: dict[str, object] = {
        "chromium_rgba_sha256": sha256_bytes(expected.tobytes()),
        "openui_rgba_sha256": sha256_bytes(actual.tobytes()),
    }
    if expected.size != actual.size:
        result.update(status="error", error="surface size mismatch",
                      chromium_size=list(expected.size), openui_size=list(actual.size))
        return result
    difference = ImageChops.difference(expected, actual)
    channels = difference.split()
    mask = channels[0]
    for channel in channels[1:]:
        mask = ImageChops.lighter(mask, channel)
    mismatched = sum(mask.point(lambda value: 255 if value else 0).histogram()[255:])
    result["mismatched_pixels"] = mismatched
    result["status"] = "exact" if mismatched == 0 else "different"
    if mismatched:
        result["diff_bbox"] = list(mask.getbbox())
        result["max_channel_delta"] = max(channel.getextrema()[1] for channel in channels)
    return result


def write_diff(chromium: Path, openui: Path, output: Path) -> None:
    with Image.open(chromium) as expected, Image.open(openui) as actual:
        difference = ImageChops.difference(expected.convert("RGB"), actual.convert("RGB"))
    mask = difference.convert("L").point(lambda value: 255 if value else 0)
    Image.composite(Image.new("RGB", mask.size, (255, 0, 0)),
                    Image.new("RGB", mask.size, (255, 255, 255)), mask).save(output)


def render_openui(renderer: Path, fixture: str, profile: Profile, output: Path) -> str | None:
    completed = subprocess.run(
        [
            str(renderer), "render", fixture, str(output),
            "--viewport", f"{profile.logical_width}x{profile.logical_height}",
            "--scale", f"{profile.device_scale:g}",
        ],
        env=pixel_runner.openui_environment(use_real_font=True),
        capture_output=True,
        text=True,
        timeout=120,
    )
    if completed.returncode != 0:
        return completed.stderr.strip() or f"exit {completed.returncode}"
    return None


def render_chromium(chrome: Path, page: Path, profile: Profile, output: Path) -> bool:
    return any(
        pixel_runner.render_chrome(
            str(page), str(output), str(chrome), str(chrome.parent),
            use_real_font=True,
            logical_width=profile.logical_width,
            logical_height=profile.logical_height,
            device_scale=profile.device_scale,
        )
        for _attempt in range(3)
    )


def compare_one(
    fixture: dict, profile: Profile, renderer: Path, chrome: Path, results_dir: Path,
    pages: Path = PAGES,
) -> dict[str, object]:
    directory = results_dir / profile.name / fixture["id"]
    directory.mkdir(parents=True, exist_ok=True)
    chromium_png = directory / "chromium.png"
    openui_png = directory / "openui.png"
    row: dict[str, object] = {
        "fixture": fixture["id"],
        "component": fixture["component"],
        "theme": fixture["theme"],
        "profile": profile.name,
    }
    error = render_openui(renderer, fixture["id"], profile, openui_png)
    if error is not None:
        return {**row, "status": "error", "error": f"Div render failed: {error}"}
    if not render_chromium(chrome, pages / fixture["page"], profile, chromium_png):
        return {**row, "status": "error", "error": "Chromium render failed"}
    for path in (chromium_png, openui_png):
        with Image.open(path) as image:
            if image.size != profile.physical_size:
                return {**row, "status": "error",
                        "error": f"{path.name} is {image.size}, expected {profile.physical_size}"}
    comparison = compare_images(chromium_png, openui_png)
    if comparison.get("status") == "different":
        write_diff(chromium_png, openui_png, directory / "diff.png")
    return {**row, **comparison}


def summarize(results: list[dict[str, object]]) -> dict[str, object]:
    def tally(key: str) -> dict[str, dict[str, int]]:
        table: dict[str, dict[str, int]] = {}
        for row in results:
            entry = table.setdefault(str(row[key]), {"exact": 0, "different": 0, "error": 0})
            entry[str(row["status"])] += 1
        return dict(sorted(table.items()))

    exact = sum(1 for row in results if row["status"] == "exact")
    return {
        "comparisons": len(results),
        "exact": exact,
        "different": sum(1 for row in results if row["status"] == "different"),
        "error": sum(1 for row in results if row["status"] == "error"),
        "by_component": tally("component"),
        "by_profile": tally("profile"),
        "by_theme": tally("theme"),
    }


def renderer_fixtures(renderer: Path, command: str = "list") -> list[str]:
    completed = subprocess.run(
        [str(renderer), command], check=True, capture_output=True, text=True,
        env=pixel_runner.openui_environment(use_real_font=True),
    )
    return completed.stdout.split()


def stage_popup_pages(scratch: Path) -> Path:
    """The committed popup pages, copied where their font URLs resolve: they
    name the fonts relative to a checkout's out/component-popups/pages.
    Returns the directory with the pages, their digests checked."""
    load_popup_pages(POPUP_PAGES / "pages")
    prefix = json.loads((POPUP_PAGES / "provenance.json").read_text(encoding="utf-8"))["fontPrefix"]
    pages = scratch / "out/component-popups/pages"
    pages.mkdir(parents=True)
    for source in (POPUP_PAGES / "pages").iterdir():
        (pages / source.name).write_bytes(source.read_bytes())
    fonts = Path(os.path.normpath(pages / prefix))
    fonts.parent.mkdir(parents=True)
    fonts.symlink_to(ASSETS_MANIFEST.parent, target_is_directory=True)
    return pages


def load_popup_pages(pages: Path) -> tuple[dict, list[dict]]:
    """The runner-built popup pages in `pages` (an extracted `component-popups`
    artifact): their provenance, checked file by file, and one fixture row per
    page, named as the renderer's `list-popups` names them."""
    provenance = json.loads((pages.parent / "provenance.json").read_text(encoding="utf-8"))
    for name, digest in provenance["outputs"].items():
        if sha256_file(pages.parent / name) != digest:
            raise ValueError(f"{name} does not match provenance.json")
    fixtures = []
    for entry in json.loads((pages / "manifest.json").read_text(encoding="utf-8")):
        for theme in ("light", "dark"):
            fixtures.append({
                "id": f"popup-{entry['id']}-{theme}",
                "component": entry["component"],
                "theme": theme,
                "page": f"popup-{entry['id']}-{theme}.html",
            })
    return provenance, fixtures


def command_compare(args: argparse.Namespace) -> int:
    if args.popups:
        with tempfile.TemporaryDirectory(prefix="div-popup-pages-") as scratch:
            args.popups, args.pages = False, stage_popup_pages(Path(scratch))
            # The digests are checked; the provenance stays with the pages.
            (args.pages.parent / "provenance.json").write_bytes(
                (POPUP_PAGES / "provenance.json").read_bytes())
            return command_compare(args)
    pages = args.pages or PAGES
    if args.pages:
        provenance, fixtures = load_popup_pages(args.pages)
        manifest = {"package_lock_sha256": provenance["inputs"]["package-lock.json"]}
        manifest_path = args.pages.parent / "provenance.json"
    else:
        manifest = load_manifest()
        fixtures = manifest["fixtures"]
        manifest_path = MANIFEST
    version = chromium_version(args.chrome)
    if version != EXPECTED_CHROMIUM:
        raise SystemExit(f"Chromium {version} is not the pinned {EXPECTED_CHROMIUM}")
    reference_ids = [fixture["id"] for fixture in fixtures]
    implemented = renderer_fixtures(args.renderer, "list-popups" if args.pages else "list")
    unknown = sorted(set(implemented) - set(reference_ids))
    if unknown:
        raise SystemExit(f"renderer fixtures missing from the reference: {unknown}")
    missing = sorted(set(reference_ids) - set(implemented))
    selected = [f for f in fixtures if f["id"] in implemented]
    if args.fixture:
        wanted = set(args.fixture)
        selected = [f for f in selected if f["id"] in wanted]
    profiles = census_profiles()
    if args.profile:
        by_name = {profile.name: profile for profile in profiles}
        profiles = [by_name[name] for name in args.profile]
    complete = not args.fixture and not args.profile and not missing
    repository = repository_identity(args.repository_commit)

    tasks = [(fixture, profile) for profile in profiles for fixture in selected]
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
        results = list(pool.map(
            lambda task: compare_one(task[0], task[1], args.renderer, args.chrome,
                                     args.results_dir, pages),
            tasks,
        ))
    results.sort(key=lambda row: (row["fixture"], row["profile"]))

    evidence = {
        "schema": RESULTS_SCHEMA,
        "measured_on": datetime.date.today().isoformat(),
        "complete": complete,
        "repository": repository,
        "chromium": {
            "version": version,
            "binary_sha256": sha256_file(args.chrome),
            "font_profile": FONT_PROFILE,
        },
        "reference": {
            "manifest_sha256": sha256_file(manifest_path),
            "package_lock_sha256": manifest["package_lock_sha256"],
        },
        "openui": {
            "renderer_sha256": sha256_file(args.renderer),
            "raster_configuration": RASTER_CONFIGURATION,
        },
        "profiles": [profile_entry(p) for p in profiles],
        "unimplemented_fixtures": missing,
        "summary": summarize(results),
        "results": results,
    }
    if args.evidence:
        write_json(args.evidence, evidence)
    summary = evidence["summary"]
    print(f"{summary['exact']}/{summary['comparisons']} exact, "
          f"{summary['different']} different, {summary['error']} errors")
    for row in results:
        if row["status"] != "exact":
            detail = row.get("mismatched_pixels", row.get("error"))
            print(f"  {row['status']}: {row['fixture']} {row['profile']} ({detail})")
    return 0


# ── Geometry ────────────────────────────────────────────────────────────

# The border box of `<main>` and of every element inside it, depth first,
# after the web fonts load: the same walk as the renderer's `geometry`.
GEOMETRY_SCRIPT = r"""
new Promise(resolve => {
  const collect = () => {
    const boxes = [];
    const walk = (element, depth) => {
      const r = element.getBoundingClientRect();
      boxes.push({depth, slot: element.getAttribute('data-slot'),
                  rect: [r.x, r.y, r.width, r.height]});
      for (const child of element.children) walk(child, depth + 1);
    };
    walk(document.querySelector('main'), 0);
    resolve(boxes);
  };
  const done = () => document.fonts.ready.then(collect);
  if (document.readyState === 'complete') done();
  else addEventListener('load', done, {once: true});
})
"""

# Chromium lays out in LayoutUnits of 1/64 px; a box is different when an
# edge or size moves by more than half of one.
GEOMETRY_TOLERANCE = 1 / 128


def viewport_override(profile: Profile) -> dict[str, object]:
    """The shared launcher's `Emulation.setDeviceMetricsOverride` for
    `profile`: the viewport only above scale 1, where the browser was
    launched at real zoom (`chromium_page(chrome, profile)`)."""
    return pixel_runner.device_scale_launch(
        profile.logical_width, profile.logical_height, profile.device_scale
    )[1]


def chromium_geometry(client, page: Path, profile: Profile) -> list[dict[str, object]]:
    """Border boxes on `page`, in a browser from `chromium_page(chrome, profile)`."""
    client.command("Emulation.setDeviceMetricsOverride", viewport_override(profile))
    client.command("Page.navigate", {"url": "file:" + urllib.request.pathname2url(str(page))})
    boxes = client.command(
        "Runtime.evaluate",
        {"expression": GEOMETRY_SCRIPT, "awaitPromise": True, "returnByValue": True},
    ).get("result", {}).get("value")
    if not isinstance(boxes, list) or not boxes:
        raise RuntimeError(f"geometry extraction failed for {page.name}: {boxes!r}")
    return boxes


def div_geometry(renderer: Path, fixture: str, profile: Profile) -> list[dict[str, object]]:
    completed = subprocess.run(
        [
            str(renderer), "geometry", fixture,
            "--viewport", f"{profile.logical_width}x{profile.logical_height}",
            "--scale", f"{profile.device_scale:g}",
        ],
        env=pixel_runner.openui_environment(use_real_font=True),
        capture_output=True,
        text=True,
        timeout=120,
    )
    if completed.returncode != 0:
        raise RuntimeError(completed.stderr.strip() or f"exit {completed.returncode}")
    return json.loads(completed.stdout)["boxes"]


def geometry_differences(
    chromium: list[dict[str, object]], openui: list[dict[str, object]]
) -> list[dict[str, object]]:
    """Each box whose rectangle differs, or one row if the trees differ."""
    shape = [(b["depth"], b["slot"]) for b in chromium]
    if shape != [(b["depth"], b["slot"]) for b in openui]:
        return [{"structure": {"chromium": shape,
                               "openui": [(b["depth"], b["slot"]) for b in openui]}}]
    differences = []
    for index, (expected, actual) in enumerate(zip(chromium, openui)):
        if actual["rect"] is None:
            # An element without a box (display: none): Chromium's
            # getBoundingClientRect is all zeros.
            if not any(expected["rect"]):
                continue
            differences.append({"index": index, "slot": expected["slot"],
                                "chromium": expected["rect"], "openui": None})
            continue
        delta = max(abs(a - e) for a, e in zip(actual["rect"], expected["rect"]))
        if delta > GEOMETRY_TOLERANCE:
            differences.append({"index": index, "depth": expected["depth"],
                                "slot": expected["slot"], "chromium": expected["rect"],
                                "openui": actual["rect"], "max_delta": delta})
    return differences


def command_geometry(args: argparse.Namespace) -> int:
    manifest = load_manifest()
    version = chromium_version(args.chrome)
    if version != EXPECTED_CHROMIUM:
        raise SystemExit(f"Chromium {version} is not the pinned {EXPECTED_CHROMIUM}")
    implemented = set(renderer_fixtures(args.renderer))
    fixtures = [f for f in manifest["fixtures"] if f["id"] in implemented]
    if args.fixture:
        fixtures = [f for f in fixtures if f["id"] in set(args.fixture)]
    profiles = census_profiles()
    if args.profile:
        by_name = {profile.name: profile for profile in profiles}
        profiles = [by_name[name] for name in args.profile]
    rows = []
    for profile in profiles:
        with chromium_page(args.chrome, profile) as client:
            for fixture in fixtures:
                row = {"fixture": fixture["id"], "profile": profile.name}
                try:
                    chromium = chromium_geometry(client, PAGES / fixture["page"], profile)
                    openui = div_geometry(args.renderer, fixture["id"], profile)
                except RuntimeError as error:
                    rows.append({**row, "status": "error", "error": str(error)})
                    continue
                differences = geometry_differences(chromium, openui)
                rows.append({**row, "status": "different" if differences else "same",
                             "differences": differences})
    if args.output:
        write_json(args.output, {
            "schema": "openui-components-geometry-v1",
            "chromium": {"version": version},
            "profiles": [profile_entry(p) for p in profiles],
            "renderer_sha256": sha256_file(args.renderer),
            "tolerance_css_px": GEOMETRY_TOLERANCE,
            "rows": rows,
        })
    same = sum(1 for row in rows if row["status"] == "same")
    print(f"{same}/{len(rows)} fixture layouts match")
    for row in rows:
        if row["status"] == "error":
            print(f"  error: {row['fixture']} {row['profile']}: {row['error']}")
        for difference in row.get("differences", []):
            print(f"  {row['fixture']} {row['profile']}: {difference}")
    return 0


# ── Behavior traces ─────────────────────────────────────────────────────

TRACES = ROOT / "tests/fidelity/components/traces.json"
TRACES_SCHEMA = "div-components-traces-v1"
TRACE_RESULTS_SCHEMA = "div-components-trace-results-v1"

# The state `div-components-render trace` records, read from the page: the
# elements with a data-slot under <main> (or under the traces file's
# `scope`, `body` for portaled popups), named slot#k in tree order, with
# the listed attributes (id references as names), their element children,
# and the focused element. Attributes outside the list are reported, so a
# Radix attribute the list misses cannot pass unseen.
TRACE_SNAPSHOT_SCRIPT = r"""
((attributes, references, scope) => {
  const elements = [...document.querySelector(scope ?? 'main').querySelectorAll('[data-slot]')];
  const counts = {}, names = new Map(), ids = {};
  for (const element of elements) {
    const slot = element.getAttribute('data-slot');
    const name = `${slot}#${counts[slot] ?? 0}`;
    counts[slot] = (counts[slot] ?? 0) + 1;
    names.set(element, name);
    if (element.id) ids[element.id] = name;
  }
  const known = new Set([...attributes, 'id', 'class', 'style', 'data-slot']);
  const focused = document.activeElement;
  return {
    focused: !focused || focused === document.body ? 'body' : (names.get(focused) ?? 'unnamed'),
    elements: elements.map(element => {
      const recorded = {};
      for (const attribute of attributes) {
        const value = element.getAttribute(attribute);
        if (value === null) continue;
        recorded[attribute] = references.includes(attribute)
          ? value.split(/\s+/).filter(Boolean).map(id => ids[id] ?? '?').join(' ')
          : value;
      }
      return {
        name: names.get(element),
        attributes: recorded,
        children: element.children.length,
        unlisted: [...element.attributes].map(a => a.name).filter(n => !known.has(n)),
      };
    }),
  };
})
"""

# Settles the page after an input: Radix moves focus in a setTimeout, and
# React commits before the next frame.
TRACE_SETTLE_SCRIPT = r"""
new Promise(resolve => setTimeout(
  () => requestAnimationFrame(() => setTimeout(resolve, 0)), 0))
"""

TRACE_READY_SCRIPT = r"""
new Promise((resolve, reject) => {
  const started = performance.now();
  const poll = () => {
    if (window.__divTraceReady) resolve(true);
    else if (performance.now() - started > 10000) reject(new Error('the page never got ready'));
    else setTimeout(poll, 10);
  };
  poll();
})
"""

# CDP key events for the keys the traces press: (key, code, virtual key
# code, text). Keys with text are `keyDown` (which also types it), the rest
# `rawKeyDown`, as Chromium's own input does.
CDP_KEYS = {
    "Tab": ("Tab", "Tab", 9, None),
    "Enter": ("Enter", "Enter", 13, "\r"),
    "Escape": ("Escape", "Escape", 27, None),
    " ": (" ", "Space", 32, " "),
    "PageUp": ("PageUp", "PageUp", 33, None),
    "PageDown": ("PageDown", "PageDown", 34, None),
    "End": ("End", "End", 35, None),
    "Home": ("Home", "Home", 36, None),
    "ArrowLeft": ("ArrowLeft", "ArrowLeft", 37, None),
    "ArrowUp": ("ArrowUp", "ArrowUp", 38, None),
    "ArrowRight": ("ArrowRight", "ArrowRight", 39, None),
    "ArrowDown": ("ArrowDown", "ArrowDown", 40, None),
}
CDP_SHIFT = 8


def load_traces(path: Path = TRACES) -> dict:
    traces = json.loads(path.read_text(encoding="utf-8"))
    if traces.get("schema") != TRACES_SCHEMA:
        raise SystemExit(f"{path} is not {TRACES_SCHEMA}")
    return traces


def evaluate(client, expression: str):
    response = client.command(
        "Runtime.evaluate",
        {"expression": expression, "awaitPromise": True, "returnByValue": True},
    )
    if "exceptionDetails" in response:
        raise RuntimeError(f"page script failed: {response['exceptionDetails']}")
    return response.get("result", {}).get("value")


def chromium_key_events(step: dict) -> list[dict[str, object]]:
    """The CDP `Input.dispatchKeyEvent` parameters that press one key."""
    key, code, virtual, text = CDP_KEYS[step["press"]]
    common = {
        "key": key, "code": code, "windowsVirtualKeyCode": virtual,
        "nativeVirtualKeyCode": virtual,
        "modifiers": CDP_SHIFT if step.get("shift") else 0,
    }
    down = {**common, "type": "keyDown", "text": text} if text else {**common, "type": "rawKeyDown"}
    return [down, {**common, "type": "keyUp"}]


def chromium_trace(client, script: dict, traces: dict, manifest: dict) -> list[dict]:
    pages = {trace["id"]: trace["page"] for trace in manifest.get("traces", [])}
    page = PAGES / pages[script["fixture"]]
    client.command("Emulation.setDeviceMetricsOverride", {
        "width": 800, "height": 600, "deviceScaleFactor": 1, "mobile": False,
    })
    client.command("Page.navigate", {"url": "file:" + urllib.request.pathname2url(str(page))})
    evaluate(client, TRACE_READY_SCRIPT)
    scope = traces.get("scope", "main")
    snapshot = (f"({TRACE_SNAPSHOT_SCRIPT})"
                f"({json.dumps(traces['attributes'])}, {json.dumps(traces['id_references'])},"
                f" {json.dumps(scope)})")
    snapshots = [evaluate(client, snapshot)]
    for step in script["steps"]:
        if "press" in step:
            for event in chromium_key_events(step):
                client.command("Input.dispatchKeyEvent", event)
        elif "click" in step:
            center = evaluate(client, (
                f"(() => {{ const s = {snapshot}; const name = {json.dumps(step['click'])};"
                f" const all = [...document.querySelector({json.dumps(scope)}).querySelectorAll('[data-slot]')];"
                " const element = all[s.elements.findIndex(e => e.name === name)];"
                " const r = element.getBoundingClientRect();"
                " return [r.x + r.width / 2, r.y + r.height / 2]; })()"
            ))
            x, y = center
            client.command("Input.dispatchMouseEvent", {"type": "mouseMoved", "x": x, "y": y})
            for kind in ("mousePressed", "mouseReleased"):
                client.command("Input.dispatchMouseEvent", {
                    "type": kind, "x": x, "y": y, "button": "left", "buttons": 1,
                    "clickCount": 1,
                })
        else:
            raise RuntimeError(f"unknown step {step}")
        evaluate(client, TRACE_SETTLE_SCRIPT)
        snapshots.append(evaluate(client, snapshot))
    return snapshots


def div_trace(renderer: Path, trace_id: str, traces_path: Path = TRACES) -> list[dict]:
    completed = subprocess.run(
        [str(renderer), "trace", str(traces_path), trace_id],
        env=pixel_runner.openui_environment(use_real_font=True),
        capture_output=True,
        text=True,
        timeout=120,
    )
    if completed.returncode != 0:
        raise RuntimeError(completed.stderr.strip() or f"exit {completed.returncode}")
    return json.loads(completed.stdout)["snapshots"]


def trace_differences(script: dict, chromium: list[dict], div: list[dict],
                      by_name: bool = False) -> list[dict]:
    """Each step after which the two sides' states differ. With `by_name`
    (body-scoped traces, where a popup sits in the top layer in place on one
    side and is portaled to the end of the body on the other) the elements
    are matched by name only; `slot#k` still keeps the order within a slot."""
    differences = []
    labels = ["ready", *(json.dumps(step, sort_keys=True) for step in script["steps"])]
    for index, label in enumerate(labels):
        expected = chromium[index] if index < len(chromium) else None
        actual = div[index] if index < len(div) else None
        if expected is None or actual is None:
            differences.append({"step": index, "input": label, "missing": True})
            continue
        found: dict[str, object] = {}
        unlisted = {e["name"]: e["unlisted"] for e in expected["elements"] if e["unlisted"]}
        if unlisted:
            found["unlisted_attributes"] = unlisted
        if expected["focused"] != actual["focused"]:
            found["focused"] = {"chromium": expected["focused"], "div": actual["focused"]}
        strip = [{k: v for k, v in e.items() if k != "unlisted"} for e in expected["elements"]]
        actual_elements = actual["elements"]
        if by_name:
            strip = sorted(strip, key=lambda e: e["name"])
            actual_elements = sorted(actual_elements, key=lambda e: e["name"])
        if strip != actual_elements:
            by_name = {e["name"]: e for e in actual["elements"]}
            elements = {}
            for element in strip:
                other = by_name.get(element["name"])
                if other != element:
                    elements[element["name"]] = {"chromium": element, "div": other}
            for name in by_name.keys() - {e["name"] for e in strip}:
                elements[name] = {"chromium": None, "div": by_name[name]}
            found["elements"] = elements
        if found:
            differences.append({"step": index, "input": label, **found})
    return differences


def command_trace(args: argparse.Namespace) -> int:
    if args.popups:
        args.traces = ROOT / "tests/fidelity/components/popup-traces.json"
        args.chromium_snapshots = POPUP_PAGES / "traces-chromium.json"
    traces_path = args.traces or TRACES
    traces = load_traces(traces_path)
    scripts = traces["traces"]
    if args.trace:
        scripts = [script for script in scripts if script["id"] in set(args.trace)]
    by_name = traces.get("scope", "main") == "body"
    rows = []
    if args.chromium_snapshots:
        # Snapshots recorded elsewhere (the runner's trace-popups.mjs), for
        # this very traces file.
        recorded = json.loads(args.chromium_snapshots.read_text(encoding="utf-8"))
        if recorded["traces_sha256"] != sha256_file(traces_path):
            raise SystemExit(f"{args.chromium_snapshots} was recorded for another {traces_path.name}")
        version = recorded["chrome"]
        chromium_rows = {row["trace"]: row for row in recorded["rows"]}
        for script in scripts:
            row = {"trace": script["id"], "fixture": script["fixture"],
                   "steps": len(script["steps"])}
            try:
                recorded_row = chromium_rows[script["id"]]
                if "error" in recorded_row:
                    raise RuntimeError(f"Chromium: {recorded_row['error']}")
                chromium = recorded_row["snapshots"]
                div = div_trace(args.renderer, script["id"], traces_path)
            except (RuntimeError, KeyError) as error:
                rows.append({**row, "status": "error", "error": str(error)})
                continue
            differences = trace_differences(script, chromium, div, by_name)
            rows.append({**row, "status": "different" if differences else "same",
                         "differences": differences, "chromium": chromium})
        source = {"version": version, "recorded": str(args.chromium_snapshots),
                  "recorded_sha256": sha256_file(args.chromium_snapshots),
                  "provenance": recorded.get("provenance")}
    else:
        manifest = load_manifest()
        version = chromium_version(args.chrome)
        if version != EXPECTED_CHROMIUM:
            raise SystemExit(f"Chromium {version} is not the pinned {EXPECTED_CHROMIUM}")
        with chromium_page(args.chrome) as client:
            for script in scripts:
                row = {"trace": script["id"], "fixture": script["fixture"],
                       "steps": len(script["steps"])}
                try:
                    chromium = chromium_trace(client, script, traces, manifest)
                    div = div_trace(args.renderer, script["id"], traces_path)
                except (RuntimeError, KeyError) as error:
                    rows.append({**row, "status": "error", "error": str(error)})
                    continue
                differences = trace_differences(script, chromium, div, by_name)
                rows.append({**row, "status": "different" if differences else "same",
                             "differences": differences, "chromium": chromium})
        source = {"version": version}
    if args.output:
        write_json(args.output, {
            "schema": TRACE_RESULTS_SCHEMA,
            "chromium": source,
            "renderer_sha256": sha256_file(args.renderer),
            "repository": repository_identity(args.repository_commit),
            "traces_sha256": sha256_file(traces_path),
            "interactive_sha256": (None if args.chromium_snapshots
                                   else sha256_file(PAGES / "interactive.js")),
            "rows": rows,
        })
    same = sum(1 for row in rows if row["status"] == "same")
    print(f"{same}/{len(rows)} behavior traces match")
    for row in rows:
        if row["status"] == "error":
            print(f"  error: {row['trace']}: {row['error']}")
        for difference in row.get("differences", []):
            print(f"  {row['trace']}: {json.dumps(difference)}")
    return 0 if same == len(rows) else 1


def write_json(path: Path, value: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2, sort_keys=False) + "\n", encoding="utf-8")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)

    tokens = sub.add_parser("tokens", help="record Chromium's sRGB values of the theme tokens")
    tokens.add_argument("--chrome", type=Path, default=DEFAULT_CHROME)
    tokens.add_argument("--output", type=Path, required=True)
    tokens.set_defaults(func=command_tokens)

    fonts = sub.add_parser("fonts", help="record the faces Chromium uses for the font fixtures")
    fonts.add_argument("--chrome", type=Path, default=DEFAULT_CHROME)
    fonts.add_argument("--output", type=Path, required=True)
    fonts.set_defaults(func=command_fonts)

    compare = sub.add_parser("compare", help="compare Div fixtures with the reference pages")
    compare.add_argument("--chrome", type=Path, default=DEFAULT_CHROME)
    compare.add_argument("--renderer", type=Path, required=True)
    compare.add_argument("--results-dir", type=Path,
                         default=ROOT / "out/components-reference")
    compare.add_argument("--evidence", type=Path)
    compare.add_argument("--fixture", action="append", default=[])
    compare.add_argument("--profile", action="append", default=[])
    compare.add_argument("--jobs", type=int, default=4)
    compare.add_argument("--popups", action="store_true",
                         help="compare the committed popup pages (reference/popup-pages)")
    compare.add_argument("--pages", type=Path,
                         help="runner-built popup pages (an extracted component-popups "
                              "artifact's pages/ folder) instead of the reference pages")
    compare.add_argument("--repository-commit",
                         help="the checked-out commit, when git cannot read the checkout")
    compare.set_defaults(func=command_compare)

    geometry = sub.add_parser(
        "geometry", help="compare each fixture element's box with Chromium's (a diagnostic)")
    geometry.add_argument("--chrome", type=Path, default=DEFAULT_CHROME)
    geometry.add_argument("--renderer", type=Path, required=True)
    geometry.add_argument("--output", type=Path)
    geometry.add_argument("--fixture", action="append", default=[])
    geometry.add_argument("--profile", action="append", default=[])
    geometry.set_defaults(func=command_geometry)

    trace = sub.add_parser(
        "trace", help="run the behavior traces on Radix in Chromium and on Div, and compare")
    trace.add_argument("--chrome", type=Path, default=DEFAULT_CHROME)
    trace.add_argument("--renderer", type=Path, required=True)
    trace.add_argument("--output", type=Path)
    trace.add_argument("--trace", action="append", default=[])
    trace.add_argument("--popups", action="store_true",
                       help="run popup-traces.json against the committed runner snapshots")
    trace.add_argument("--traces", type=Path,
                       help="another traces file (popup-traces.json); default traces.json")
    trace.add_argument("--chromium-snapshots", type=Path,
                       help="Chromium snapshots recorded for --traces elsewhere (the runner's "
                            "traces-chromium.json) instead of running the pinned Chromium here")
    trace.add_argument("--repository-commit",
                       help="the checked-out commit, when git cannot read the checkout")
    trace.set_defaults(func=command_trace)

    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
