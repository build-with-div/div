"""Build a native CLI candidate from the exact crate Cargo packaged.

Run on each native host. The archives are for testing and signing. This
command never uploads artifacts or publishes a package.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.release import demo_arch, demo_notices as notices, package_demos

ROOT = Path(__file__).resolve().parents[2]
TARGETS = {
    "x86_64-pc-windows-msvc": ("windows", "x86_64"),
    "aarch64-pc-windows-msvc": ("windows", "aarch64"),
    "x86_64-unknown-linux-gnu": ("linux", "x86_64"),
    "aarch64-unknown-linux-gnu": ("linux", "aarch64"),
    "aarch64-apple-darwin": ("macos", "aarch64"),
}


def verify_binary(data: bytes, target: str) -> None:
    system, arch = TARGETS[target]
    if system == "macos":
        # Native, little-endian 64-bit Mach-O, CPU_TYPE_ARM64, MH_EXECUTE.
        if len(data) < 32 or struct.unpack_from("<II4xI", data) != (0xFEEDFACF, 0x0100000C, 2):
            raise ValueError("expected an Apple Silicon executable")
    else:
        demo_arch.verify({"div": data}, system, arch)


def cli_notices(package: Path, target: str) -> tuple[str, str]:
    tree = notices.cargo(package, "tree", "--locked", "--offline", "--target", target,
                         "--prefix", "none", "--format", "{p}", "--edges", "normal")
    linked = notices.parse_tree(tree)
    linked = {p for p in linked if p[0] != "div-cli"}
    entries = notices.package_components(package, linked, offline=True)
    decisions = notices.load_decisions()
    comments = notices.load_comment_decisions()
    problems, _ = notices.open_decisions(notices.load_open_rows(), linked, set())
    for entry in entries:
        problems.extend(notices.settle(entry, decisions, ROOT, comments))
    inside, more = notices.contained(entries, decisions, ROOT)
    problems.extend(more)
    if problems:
        raise ValueError("\n".join(problems))
    rust, commit = notices.standard_library(ROOT)
    return notices.render("Div CLI", [*entries, *inside, rust]), commit


def smoke(program: Path, version: str) -> None:
    # Check the extracted download, with no compiler or Cargo on PATH.
    env = {**os.environ, "PATH": ""}
    for option, expected in [("--version", f"div {version}"), ("--help", "Usage: div ")]:
        text = subprocess.check_output([str(program), option], env=env, text=True, timeout=30)
        if not (text.strip() == expected if option == "--version" else text.startswith(expected)):
            raise ValueError(f"unexpected {option} output from {program}: {text!r}")


def make_candidate(output: Path, target: str, work: Path) -> Path:
    version = package_demos.version(ROOT)
    host = next(line.removeprefix("host: ") for line in
                subprocess.check_output(["rustc", "-vV"], text=True).splitlines() if line.startswith("host: "))
    if target != host:
        raise ValueError(f"expected native Rust for {target}, got {host}")
    build = work / "build"
    subprocess.run(["cargo", "package", "--locked", "-p", "div-cli", "--target-dir", build],
                   cwd=ROOT, check=True)
    package = build / "package" / f"div-cli-{version}"
    crate = package.parent / f"{package.name}.crate"
    # A workspace boundary keeps Cargo from walking back into Div's workspace.
    # Use only the lock Cargo generated for the extracted package.
    (package.parent / "Cargo.toml").write_text(
        f'[workspace]\nresolver = "2"\nmembers = ["{package.name}"]\n', encoding="utf-8")
    (package.parent / "Cargo.lock").write_bytes((package / "Cargo.lock").read_bytes())
    manifest = tomllib.loads((package / "Cargo.toml").read_text(encoding="utf-8"))
    if manifest["package"]["version"] != version:
        raise ValueError("workspace version differs from the CLI package")
    lock = tomllib.loads((package / "Cargo.lock").read_text(encoding="utf-8"))
    for dep in lock["package"]:
        if dep["name"] != "div-cli" and not dep.get("source", "").startswith("registry+"):
            raise ValueError(f"unexpected source for {dep['name']}")
    # Verification compiles the host graph only. The offline notice audit
    # also reads optional and other-platform packages via cargo metadata.
    subprocess.run(["cargo", "fetch", "--locked"], cwd=package, check=True)
    subprocess.run(["cargo", "build", "--release", "--locked", "--offline", "--target-dir", build,
                    "--target", target], cwd=package, check=True)
    system, _ = TARGETS[target]
    binary = "div.exe" if system == "windows" else "div"
    data = (build / target / "release" / binary).read_bytes()
    verify_binary(data, target)
    texts, rust = cli_notices(package, target)
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    epoch = int(subprocess.check_output(["git", "show", "-s", "--format=%ct", commit], cwd=ROOT))
    identity = {"version": version, "target": target, "commit": commit, "rustc": rust,
                "crate_sha256": hashlib.sha256(crate.read_bytes()).hexdigest(),
                "binary_sha256": hashlib.sha256(data).hexdigest()}
    files = {binary: data, "LICENSE": (package / "LICENSE").read_bytes(),
             "README.md": (package / "README.md").read_bytes(),
             "THIRD-PARTY-NOTICES.txt": texts.encode(),
             "build.json": (json.dumps(identity, indent=2) + "\n").encode()}
    folder = f"div-{version}-{target}"
    archive = work / (folder + (".tar.gz" if system == "linux" else ".zip"))
    package_demos.write_archive(archive, folder, files, {binary}, epoch)
    check = work / "check"
    if system == "linux":
        with tarfile.open(archive) as source:
            source.extractall(check, filter="data")
    else:
        with zipfile.ZipFile(archive) as source:
            source.extractall(check)
    executable = check / folder / binary
    if executable.read_bytes() != data:
        raise ValueError("download contents differ from build")
    if system == "macos":
        executable.chmod(0o755)
    smoke(executable, version)
    output.mkdir(parents=True, exist_ok=True)
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    result = output / archive.name
    with result.open("xb") as stream:
        stream.write(archive.read_bytes())
    with (output / (archive.name + ".sha256")).open("x", encoding="ascii", newline="\n") as stream:
        stream.write(f"{digest}  {result.name}\n")
    return result


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=TARGETS, required=True)
    parser.add_argument("--out", type=Path, default=ROOT / "out/cli-candidates")
    args = parser.parse_args()
    (ROOT / "out").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="cli-", dir=ROOT / "out") as temp:
        print(make_candidate(args.out.resolve(), args.target, Path(temp)))


if __name__ == "__main__":
    main()
