#!/usr/bin/env python3
"""Exercise a development commit using the getting-started guide's app steps.

The separate registry rehearsal runs the prebuilt CLI against packaged crates.
This check can also test unpublished checkout changes.

1. install the development CLI at the selected commit into a fresh folder
2. `div doctor`, which has to find everything a build needs;
3. the guide's `div new my-app`, whose Cargo.toml has to name that commit, and
   whose Skia has to be the finished one where `skia-archives.lock` has one;
4. `div build`, the first build of the app;
5. the app in `dist/` draws its first frame into a PNG, which has to be a
   picture: decodable, and of more than one color.

Nothing of a Div checkout is used but the guide and this file. The app is
built from the repository that the guide names, as a user's is.

`--linux-packages` prints the packages the guide tells Debian and Ubuntu users
to install, for a machine that has none of them.

`--skia source` follows the guide's section about compiling Skia instead, and
`--skia finished` insists on the finished one. By default the lock file
decides, as it does for a user.
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import re
import shlex
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import zlib
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools import native_target  # noqa: E402
from tools.release import demo_arch  # noqa: E402

REPO = Path(__file__).resolve().parents[2]
GUIDE = REPO / "site/src/content/docs/docs/getting-started.md"
LOCK = REPO / "skia-archives.lock"
SOURCE_SECTION = "## Compiling Skia yourself"
EXE = ".exe" if os.name == "nt" else ""
COMMIT = re.compile(r"[0-9a-f]{40}")
CHANNELS = {0: 1, 2: 3, 4: 2, 6: 4}  # PNG color types with 8-bit samples


def shell_commands(guide: str) -> list[list[str]]:
    """The words of every command in the guide's `sh` blocks."""
    commands = []
    for block in re.findall(r"^```sh\n(.*?)^```", guide, re.M | re.S):
        for line in block.replace("\\\n", " ").splitlines():
            words = shlex.split(line, comments=True)
            if words:
                commands.append(words)
    return commands


def the_command(guide: str, *start: str) -> list[str]:
    """The guide's one command that starts with these words."""
    found = [words for words in shell_commands(guide) if words[: len(start)] == list(start)]
    if len(found) != 1:
        raise SystemExit(f"the guide has {len(found)} commands `{' '.join(start)}`, not 1")
    return found[0]


def linux_packages(guide: str, compiles: bool) -> list[str]:
    """What the guide installs, and what it adds for a Skia from source if this machine `compiles` it."""
    first, heading, source = guide.partition(SOURCE_SECTION)
    if not heading:
        raise SystemExit(f"the guide has no section `{SOURCE_SECTION}`")
    packages = []
    for part in (first, source) if compiles else (first,):
        packages += the_command(part, "sudo", "apt", "install")[3:]
    unsafe = [name for name in packages if not re.fullmatch(r"[a-z0-9][a-z0-9.+-]*", name)]
    if unsafe or not packages:
        raise SystemExit(f"not package names: {unsafe or 'none given'}")
    return packages


def finished_skia(lock: str, system: str, arch: str | None = None) -> bool:
    """Whether the lock file has a published Skia for this system."""
    if system.lower() not in native_target.SYSTEMS:
        return False
    triple = native_target.target(system.lower(), arch or native_target.native())
    entries = [entry for entry in json.loads(lock)["archives"] if entry["target"] == triple]
    return any(entry["sha256"] for entry in entries)


def uses_finished_skia(config: str) -> bool:
    """What an app's .cargo/config.toml says about its Skia."""
    source = "FORCE_SKIA_BUILD = '1'" in config
    finished = ("FORCE_SKIA_BINARIES_DOWNLOAD = '1'" in config
                or "SKIA_BINARIES_URL = 'file://../../../../div-skia/" in config)
    if source == finished:
        raise SystemExit("the app's .cargo/config.toml names no single way to its Skia")
    return finished


def install_command(guide: str, commit: str, root: Path) -> list[str]:
    """Check the release syntax before selecting the CI revision for this development run."""
    words = the_command(guide, "cargo", "install")
    if (len(words) != 6 or words[:4] != ["cargo", "install", "--locked", "--version"]
            or not re.fullmatch(r"=\d+\.\d+\.\d+-alpha\.\d+", words[4]) or words[5] != "div-cli"):
        raise SystemExit(f"the guide installs with an unexpected command: {' '.join(words)}")
    return ["cargo", "install", "--locked", "--git", "https://github.com/build-with-div/div",
            "--rev", commit, "--root", str(root), "div-cli"]


def pinned_commits(manifest: str) -> set[str]:
    """What the framework's dependencies in an app's Cargo.toml are pinned to."""
    lines = [line for line in manifest.splitlines() if "github.com/build-with-div/div\"" in line]
    if not lines:
        raise SystemExit("the app's Cargo.toml does not name Div's repository")
    return {found.group(1) if (found := re.search(r'rev = "([^"]*)"', line)) else "no commit" for line in lines}


def program_name(manifest: str) -> str:
    """The name of an app's program: that of its package, which `div new` makes from the folder's name."""
    package = re.search(r'^\[package\]\n(?:(?!\[).*\n)*?name = "([^"]+)"$', manifest, re.MULTILINE)
    if package is None:
        raise SystemExit("the app's Cargo.toml has no package name")
    return package.group(1)


def png_pixels(data: bytes) -> tuple[int, int, int, bytes]:
    """Width, height, bytes per pixel and samples of an 8-bit PNG."""
    if not data.startswith(b"\x89PNG\r\n\x1a\n"):
        raise ValueError("not a PNG")
    header, packed, position, ended = None, b"", 8, False
    while position + 12 <= len(data):
        (length,), kind = struct.unpack(">I", data[position : position + 4]), data[position + 4 : position + 8]
        body = data[position + 8 : position + 8 + length]
        checksum = data[position + 8 + length : position + 12 + length]
        if len(body) != length or checksum != struct.pack(">I", zlib.crc32(kind + body)):
            raise ValueError("a damaged chunk")
        if kind == b"IHDR":
            header = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            packed += body
        elif kind == b"IEND":
            ended = True
        position += 12 + length
    if header is None or not ended:
        raise ValueError("the file is cut off")
    width, height, depth, color, _, _, interlaced = header
    if depth != 8 or color not in CHANNELS or interlaced:
        raise ValueError(f"unexpected PNG format: depth {depth}, color type {color}")
    size = CHANNELS[color]
    stride = width * size
    raw = zlib.decompress(packed)
    if len(raw) != height * (stride + 1):
        raise ValueError("the pixels are cut off")
    above, rows = bytearray(stride), []
    for row in range(height):
        start = row * (stride + 1)
        method, line = raw[start], bytearray(raw[start + 1 : start + 1 + stride])
        for index in range(stride):
            left = line[index - size] if index >= size else 0
            corner = above[index - size] if index >= size else 0
            up = above[index]
            if method == 1:
                guess = left
            elif method == 2:
                guess = up
            elif method == 3:
                guess = (left + up) // 2
            elif method == 4:
                estimate = left + up - corner
                guess = min((abs(estimate - left), 0, left), (abs(estimate - up), 1, up), (abs(estimate - corner), 2, corner))[2]
            elif method == 0:
                break
            else:
                raise ValueError(f"unknown row filter {method}")
            line[index] = (line[index] + guess) & 0xFF
        rows.append(bytes(line))
        above = line
    return width, height, size, b"".join(rows)


def app_folder(program: Path, system: str) -> Path:
    """The folder that `div build` made, with the program or, on macOS, an app that holds it."""
    return program.parents[3] if system == "macos" else program.parent


def check_app(program: Path, system: str, arch: str) -> None:
    """An x64 app may run under emulation even when the install asked for ARM64."""
    if system not in native_target.SYSTEMS:
        return
    folder = app_folder(program, system)
    if not folder.name.endswith(f"-{system}-{arch}"):
        raise SystemExit(f"unexpected output folder for {system} {arch}: {folder.name}")
    try:
        demo_arch.verify({program.name: program.read_bytes()}, system, arch)
    except demo_arch.PackageError as error:
        raise SystemExit(str(error)) from error


def check_picture(data: bytes) -> dict:
    """The size and number of colors of a frame; a blank one is an error."""
    width, height, size, pixels = png_pixels(data)
    colors = {pixels[index : index + size] for index in range(0, len(pixels), size)}
    if len(colors) < 2:
        raise ValueError(f"a blank frame of {width} by {height} pixels")
    return {"width": width, "height": height, "colors": len(colors)}


def run(command: list[str], cwd: Path, env: dict[str, str]) -> float:
    print("+", shlex.join(command), flush=True)
    started = time.monotonic()
    subprocess.run(command, cwd=cwd, env=env, check=True)
    return round(time.monotonic() - started, 1)


def first_line(command: list[str]) -> str:
    try:
        return subprocess.run(command, capture_output=True, text=True, check=True).stdout.splitlines()[0]
    except (OSError, subprocess.CalledProcessError, IndexError):
        return "unknown"


def summary(report: dict) -> str:
    """The times as a table for the run's page."""
    names = {
        "install_seconds": "`cargo install` of the command",
        "new_seconds": "`div new`, which fetches Div",
        "build_seconds": f"`div build`, the first build, with {report['skia']}",
        "total_seconds": "together",
    }
    rows = [f"| {text} | {report[key] / 60:.1f} min |" for key, text in names.items()]
    return "\n".join([f"### {report['platform']}, {report['cpus']} CPUs, {report['rustc']}", "", "| Step | Time |", "| --- | --- |", *rows, ""])


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--linux-packages", action="store_true", help="print the guide's Debian and Ubuntu packages and stop")
    parser.add_argument("--skia", choices=("finished", "source"), help="insist on one way to Skia (default: the lock file's)")
    parser.add_argument("--compiles-skia", action="store_true", help="print `true` or `false`: whether the app here compiles Skia, and stop")
    parser.add_argument("--rev", help="the commit of Div to install, in full")
    parser.add_argument("--work", type=Path, help="an empty or new folder to work in (default: a temporary one)")
    parser.add_argument("--report", type=Path, help="write a JSON report here")
    parser.add_argument("--picture", type=Path, help="copy the app's first frame here")
    args = parser.parse_args()

    guide = GUIDE.read_text(encoding="utf-8")
    finished = args.skia == "finished" or (args.skia is None and finished_skia(LOCK.read_text(encoding="utf-8"), native_target.native_system()))
    if args.linux_packages:
        print(" ".join(linux_packages(guide, not finished)))
        return 0
    if args.compiles_skia:
        print(str(not finished).lower())
        return 0
    if not args.rev or not COMMIT.fullmatch(args.rev):
        parser.error("--rev has to be a commit of 40 hexadecimal digits")

    work = (args.work or Path(tempfile.mkdtemp(prefix="div-install-flow-"))).resolve()
    work.mkdir(parents=True, exist_ok=True)
    if any(work.iterdir()):
        parser.error(f"{work} is not empty")
    root = work / "installed"
    env = dict(os.environ, PATH=os.pathsep.join([str(root / "bin"), os.environ["PATH"]]))
    if args.skia == "source":
        env["FORCE_SKIA_BUILD"] = "1"
    div = str(root / "bin" / f"div{EXE}")

    report = {
        "platform": f"{platform.system()} {platform.release()} {platform.machine()}",
        "cpus": os.cpu_count(),
        "rustc": first_line(["rustc", "--version"]),
        "commit": args.rev,
        "skia": "a finished Skia" if finished else "Skia from source",
        "install_seconds": run(install_command(guide, args.rev, root), work, env),
    }
    the_command(guide, "div", "doctor")
    run([div, "doctor"], work, env)
    new = the_command(guide, "div", "new")
    report["new_seconds"] = run([div, *new[1:]], work, env)
    app = work / new[2]
    manifest = (app / "Cargo.toml").read_text(encoding="utf-8")
    pinned = pinned_commits(manifest)
    if pinned != {args.rev}:
        raise SystemExit(f"the app is pinned to {', '.join(sorted(pinned))}, not to {args.rev}")
    if uses_finished_skia((app / ".cargo/config.toml").read_text(encoding="utf-8")) != finished:
        raise SystemExit(f"the app was to use {report['skia']} and does not; `div new` says why above")
    the_command(guide, "div", "build")
    report["build_seconds"] = run([div, "build"], app, env)
    report["total_seconds"] = round(sum(report[f"{step}_seconds"] for step in ("install", "new", "build")), 1)

    system = native_target.native_system()
    inside = "*.app/Contents/MacOS/" if system == "macos" else ""
    programs = list((app / "dist").glob(f"*/{inside}{program_name(manifest)}{EXE}"))
    if len(programs) != 1:
        raise SystemExit(f"`div build` left {len(programs)} programs in dist, not 1")
    check_app(programs[0], system, native_target.native())
    picture = args.picture.resolve() if args.picture else work / "first-frame.png"
    # A copy elsewhere shows that the folder in dist is complete by itself.
    moved = work / "moved"
    built = app_folder(programs[0], system)
    shutil.copytree(built, moved, symlinks=True)
    subprocess.run([str(moved / programs[0].relative_to(built))], cwd=work, env=dict(env, DIV_RENDER_PNG=str(picture)), check=True, timeout=120)
    try:
        report["picture"] = check_picture(picture.read_bytes())
    except (OSError, ValueError, zlib.error) as error:
        raise SystemExit(f"the app's first frame: {error}") from error

    text = json.dumps(report, indent=2)
    print(text)
    if args.report:
        args.report.write_text(text + "\n", encoding="utf-8")
    if page := os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(page, "a", encoding="utf-8") as out:
            out.write(summary(report))
    return 0


if __name__ == "__main__":
    sys.exit(main())
