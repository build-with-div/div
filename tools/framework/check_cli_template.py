#!/usr/bin/env python3
"""Create apps with `div new` and check that they build, render and test.

Each app is generated from this checkout (`--framework-path`), so the check
covers the template, the patch table, the seeded lockfile and the Skia build
profile in `.cargo/config.toml` together. Nothing else sets the Skia
variables: the app must get them from its own configuration.

For each template:

1. Run `div new` with the CLI built from this checkout.
2. `div build` (release) and a plain `cargo build` (dev profile).
3. Run both executables with DIV_RENDER_PNG and require a PNG that is
   byte for byte the same in dev and release, because the template keeps
   Skia's opt-level equal in both profiles. The notices beside the release
   build must list Div, Skia and Rust with their texts. On macOS the release
   build is an app, whose signature must cover all its files.
4. If the template has UI tests: `cargo test` must fail on the missing
   snapshot, `DIV_UPDATE_SNAPSHOTS=1 cargo test` must record it, and a
   plain `cargo test` must then pass against it. The tests must use the
   Skia that `cargo build` compiled, not compile it again.
5. For the `default` template: `div dev` must show a changed CSS file in the
   running app. `check_live_css.py` says what that includes.
6. For the `default` template, which enables the most features: discard
   the seeded lockfile, resolve the dependencies afresh as an app without
   Div's lockfile (or `cargo install`) does, and `cargo check` the app.
   Pins in the framework's manifests must be enough on their own; a
   transitive crate that floats to a release that does not build fails
   here. This costs one more Skia build, so it runs for one template.

Writes a JSON report with the build times.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools import native_target  # noqa: E402
from tools.framework import check_live_css  # noqa: E402

REPO = Path(__file__).resolve().parents[2]
WORKSPACE = REPO
EXE = ".exe" if os.name == "nt" else ""
# Variables the app's .cargo/config.toml must supply on its own.
SKIA_VARS = ("FORCE_SKIA_BUILD", "SKIA_GN_ARGS", "SKIA_NINJA_COMMAND")
METADATA = "[package.metadata.div]\n"
UPDATE_SNAPSHOTS = "DIV_UPDATE_SNAPSHOTS"
# Templates checked again with a freshly resolved lockfile.
FRESH_LOCKFILE_TEMPLATES = ("default",)
# Templates whose CSS file is edited under `div dev`.
LIVE_CSS_TEMPLATES = ("default",)


def run(command: list[str], cwd: Path, env: dict[str, str]) -> float:
    print("+", " ".join(command), flush=True)
    started = time.monotonic()
    subprocess.run(command, cwd=cwd, env=env, check=True)
    return time.monotonic() - started


def host() -> tuple[str, str]:
    """The system and processor as Rust, and so `div build`, names them."""
    return native_target.native_system(), native_target.native()


def release_program(dist: Path, name: str) -> Path:
    """Where `div build` puts the program in its folder."""
    if sys.platform != "darwin":
        return dist / f"{name}{EXE}"
    (bundle,) = dist.glob("*.app")
    subprocess.run(["codesign", "--verify", "--strict", "--deep", str(bundle)], check=True)
    notices = "THIRD-PARTY-NOTICES.txt"
    if (bundle / "Contents/Resources" / notices).read_bytes() != (dist / notices).read_bytes():
        raise SystemExit(f"{bundle.name} does not have the notices beside it")
    return bundle / "Contents/MacOS" / name


def from_source(manifest: str) -> str:
    """An app's Cargo.toml that asks for a Skia from source, as the guide says it. This checks that route;
    tools/release/skia_archives.py tries the one with a finished Skia."""
    if METADATA not in manifest:
        manifest += "\n" + METADATA
    return manifest.replace(METADATA, METADATA + 'skia = "source"\n', 1)


def check_template(template: str, cli: str, work: Path, env: dict[str, str]) -> dict:
    app = work / "demo"
    if app.exists():
        shutil.rmtree(app)
    # Apps share one target directory, so later templates reuse Skia.
    app_target = work / "app-target"
    app_env = dict(env, CARGO_TARGET_DIR=str(app_target))
    run(
        [cli, "new", "demo", "--template", template, "--framework-path", str(REPO), "--path", str(app)],
        work,
        dict(app_env, FORCE_SKIA_BUILD="1"),
    )
    manifest = app / "Cargo.toml"
    manifest.write_text(from_source(manifest.read_text(encoding="utf-8")), encoding="utf-8")

    release_seconds = run([cli, "build"], app, app_env)
    dev_seconds = run(["cargo", "build"], app, app_env)

    system, machine = host()
    dist = app / "dist" / f"demo-0.1.0-{system}-{machine}"
    check_notices(template, dist / "THIRD-PARTY-NOTICES.txt")
    executables = {
        "release": release_program(dist, "demo"),
        "dev": app_target / "debug" / f"demo{EXE}",
    }
    renders = {}
    for profile, executable in executables.items():
        png = work / f"{template}-{profile}.png"
        png.unlink(missing_ok=True)
        subprocess.run([str(executable)], cwd=app, env=dict(env, DIV_RENDER_PNG=str(png)), check=True)
        renders[profile] = png.read_bytes()
        if not renders[profile].startswith(b"\x89PNG\r\n\x1a\n"):
            raise SystemExit(f"{template}: the {profile} render is not a PNG")

    report = {
        "template": template,
        "release_build_seconds": round(release_seconds, 1),
        "dev_build_seconds": round(dev_seconds, 1),
        "render_bytes": len(renders["release"]),
        "dev_and_release_identical": renders["dev"] == renders["release"],
    }
    if (app / "tests" / "ui.rs").exists():
        report.update(check_snapshots(app, app_env))
    if template in LIVE_CSS_TEMPLATES:
        if check_live_css.MARKER in executables["release"].read_bytes():
            raise SystemExit(f"{template}: the release build has the code of `div dev`")
        check_live_css.prepare(app)
        report["live_css"] = check_live_css.check(cli, app, app_env)
    if template in FRESH_LOCKFILE_TEMPLATES:
        report.update(check_fresh_lockfile(app, app_env))
    return report


def check_notices(template: str, path: Path) -> None:
    """The notices name what is in every app, and lack no text."""
    lines = path.read_text(encoding="utf-8").splitlines()
    for name in ("divui ", "div-text ", "skia-safe ", "Skia", "HarfBuzz", "The Rust standard library "):
        if not any(line.startswith(name) for line in lines):
            raise SystemExit(f"{template}: {path.name} does not list {name.strip()}")
    if any(line.startswith("ICU") for line in lines):
        raise SystemExit(f"{template}: {path.name} lists ICU, which Skia is built without")
    if any("licence text was not found" in line for line in lines):
        raise SystemExit(f"{template}: {path.name} lacks a licence text")


def locked_versions(lockfile: str) -> set[tuple[str, str]]:
    """The (name, version) pairs of a Cargo.lock."""
    packages = set()
    name = None
    for line in lockfile.splitlines():
        if line.startswith("name = "):
            name = line.split('"')[1]
        elif line.startswith("version = ") and name is not None:
            packages.add((name, line.split('"')[1]))
            name = None
    return packages


def check_fresh_lockfile(app: Path, env: dict[str, str]) -> dict:
    """Resolve the app's dependencies afresh and check that it builds."""
    lockfile = app / "Cargo.lock"
    seeded = locked_versions(lockfile.read_text(encoding="utf-8"))
    lockfile.unlink()
    started = time.monotonic()
    run(["cargo", "generate-lockfile"], app, env)
    run(["cargo", "check", "--all-targets"], app, env)
    fresh = locked_versions(lockfile.read_text(encoding="utf-8"))
    return {
        "fresh_lockfile_check_seconds": round(time.monotonic() - started, 1),
        # Packages whose resolved version differs from Div's lockfile.
        "fresh_lockfile_changed": sorted(f"{name} {version}" for name, version in fresh - seeded),
    }


def check_snapshots(app: Path, env: dict[str, str]) -> dict:
    """Run the app's tests without, while recording, and against snapshots."""
    env = {key: value for key, value in env.items() if key != UPDATE_SNAPSHOTS}
    # `tests_reuse_skia` reads what Cargo prints, which colours would break up.
    env.update(CARGO_TERM_COLOR="never", CARGO_TERM_QUIET="false")
    print("+ cargo test (no snapshot yet, so it must fail)", flush=True)
    started = time.monotonic()
    first = subprocess.run(["cargo", "test"], cwd=app, env=env, capture_output=True, text=True)
    test_build_seconds = time.monotonic() - started
    output = first.stdout + first.stderr
    refused = first.returncode != 0 and "no accepted snapshot" in output
    if not refused:
        print(output)
    run(["cargo", "test"], app, dict(env, **{UPDATE_SNAPSHOTS: "1"}))
    recorded = sorted(path.name for path in (app / "tests" / "snapshots").glob("*.png"))
    run(["cargo", "test"], app, env)
    return {
        "test_build_seconds": round(test_build_seconds, 1),
        # `cargo build` came first: the tests have to use its Skia.
        "tests_reuse_skia": "Compiling skia-bindings " not in output,
        "missing_snapshot_refused": refused,
        "snapshots_recorded": recorded,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--work", type=Path, help="scratch directory (default: a temporary one)")
    parser.add_argument("--report", type=Path, help="write a JSON report here")
    parser.add_argument(
        "--template",
        action="append",
        help="a template to check; repeat for several (default: minimal, default and shadcn)",
    )
    args = parser.parse_args()

    env = {key: value for key, value in os.environ.items() if key not in SKIA_VARS}
    work = args.work or Path(tempfile.mkdtemp(prefix="div-cli-template-"))
    work.mkdir(parents=True, exist_ok=True)
    cli_target = work / "cli-target"
    run(
        ["cargo", "build", "--locked", "--package", "div-cli", "--target-dir", str(cli_target)],
        WORKSPACE,
        env,
    )
    cli = str(cli_target / "debug" / f"div{EXE}")

    system, machine = host()
    report = {"platform": f"{system}-{machine}", "templates": []}
    for template in args.template or ["minimal", "default", "shadcn"]:
        report["templates"].append(check_template(template, cli, work, env))
    print(json.dumps(report, indent=2))
    if args.report:
        args.report.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")

    failed = False
    for result in report["templates"]:
        if not result["dev_and_release_identical"]:
            print(f"{result['template']}: dev and release renders differ", file=sys.stderr)
            failed = True
        if result.get("missing_snapshot_refused") is False:
            print(f"{result['template']}: a missing snapshot did not fail the tests", file=sys.stderr)
            failed = True
        if result.get("tests_reuse_skia") is False:
            print(f"{result['template']}: `cargo test` compiled Skia again after `cargo build`", file=sys.stderr)
            failed = True
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
